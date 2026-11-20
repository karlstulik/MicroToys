//! Online play: a small UDP protocol with a host that runs the race and clients that follow it.
//!
//! The host plays on the same machine and owns the simulation (collisions, laps, finishing order,
//! the AI rivals). Clients send their controls and receive a snapshot of every car about 30 times
//! a second. Every packet is self-contained (the latest state, not a change), so a lost packet is
//! simply replaced by the next one and no resend logic is needed.
//!
//! This module is plain Rust (no Bevy): `game.rs` decides what the numbers mean for the cars.

use crate::car::Livery;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, UdpSocket};

/// Port a host listens on (it tries the next few if this one is taken).
pub const PORT: u16 = 7777;
/// Bumped whenever the packet layout changes, so different builds refuse to play together.
pub const VERSION: u8 = 2;
/// Most humans in one race (the rest of the four cars are computer drivers).
pub const MAX_PLAYERS: usize = 4;
/// Snapshots and inputs per second.
const SEND_RATE: f32 = 30.0;
/// Seconds of silence after which a connection is dropped.
const TIMEOUT: f32 = 5.0;
/// Seconds a client keeps trying to reach the host before giving up.
const CONNECT_TIMEOUT: f32 = 6.0;
/// A guest whose controls stop arriving this long coasts instead of repeating its last input.
const STALE_INPUT: f32 = 0.5;

const MAGIC: [u8; 2] = *b"MT";

/// A livery on the wire (see `Livery::to_array`).
pub type LiveryBytes = [u8; 6];

/// Livery to wire form.
pub fn livery_bytes(l: &Livery) -> LiveryBytes {
    l.to_array().map(|n| n as u8)
}

/// Livery from wire form (clamped into range).
pub fn livery_from(b: LiveryBytes) -> Livery {
    Livery::from_array(b.map(|n| n as u32))
}

/// What a human is asking the car to do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub throttle: f32,
    /// Already eased, -1..=1.
    pub steer: f32,
    pub nitro: bool,
    /// The brake / reverse button.
    pub down: bool,
}

/// What a car's driver did this frame, as the host saw it. Clients replay it between snapshots.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ctl {
    pub throttle: f32,
    pub steer: f32,
    pub brake: bool,
    pub reverse: bool,
    pub nitro: bool,
}

/// One car's state in a snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarSnap {
    pub pos: [f32; 2],
    pub angle: f32,
    pub speed: f32,
    pub knock: [f32; 2],
    pub spin: f32,
    pub z: f32,
    pub vz: f32,
    pub air: bool,
    pub reversing: bool,
    pub lap: u8,
    pub wp: u16,
    /// Finishing place (1-based), 0 while still racing.
    pub place: u8,
    pub fuel: f32,
    pub ctl: Ctl,
}

/// Where the race is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Countdown,
    Race,
    Results,
}

/// Everything a client needs to follow a race (and to start it if it has not yet).
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub race_id: u16,
    pub seed: u64,
    pub tick: u32,
    /// The car (host numbering) this client drives.
    pub you: u8,
    /// Number of human cars; the first `humans` cars are people, the rest computer drivers.
    pub humans: u8,
    pub liveries: [LiveryBytes; MAX_PLAYERS],
    pub phase: Phase,
    /// Countdown seconds left.
    pub timer: f32,
    /// Car indices in finishing order (meaningful in `Phase::Results`).
    pub order: [u8; MAX_PLAYERS],
    pub cars: Vec<CarSnap>,
}

/// What the lobby shows: who is in, and whether a race is already running.
#[derive(Clone, Debug, PartialEq)]
pub struct LobbyInfo {
    /// This client's row in `players`.
    pub you: u8,
    pub racing: bool,
    pub players: Vec<LiveryBytes>,
}

/// Why a host turned a client away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    Full,
    Version,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Hello(LiveryBytes),
    /// A guest's controls plus its own car's state (the guest is the authority on its own car).
    Input {
        race_id: u16,
        seq: u16,
        input: Input,
        state: CarSnap,
    },
    Bye,
    Reject(Reject),
    Lobby(LobbyInfo),
    Snap(Snapshot),
    Closed,
}

enum Decoded {
    Msg(Msg),
    BadVersion,
    Junk,
}

// ---------------------------------------------------------------------------------------------
// Wire format: 2 magic bytes, version, message type, then little-endian fields.
// ---------------------------------------------------------------------------------------------

struct W(Vec<u8>);

impl W {
    fn new(kind: u8) -> W {
        W(vec![MAGIC[0], MAGIC[1], VERSION, kind])
    }
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn bool(&mut self, v: bool) {
        self.0.push(v as u8);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    /// 0..=1 in one byte.
    fn unit(&mut self, v: f32) {
        self.u8((v.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    /// -1..=1 in one byte.
    fn signed(&mut self, v: f32) {
        self.0
            .push((v.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8);
    }
    fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
}

struct R<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn bool(&mut self) -> Option<bool> {
        Some(self.u8()? != 0)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    /// A finite float (NaN and infinity from a broken or hostile peer are refused).
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().ok()?);
        v.is_finite().then_some(v)
    }
    fn unit(&mut self) -> Option<f32> {
        Some(self.u8()? as f32 / 255.0)
    }
    fn signed(&mut self) -> Option<f32> {
        Some((self.u8()? as i8 as f32 / 127.0).clamp(-1.0, 1.0))
    }
    fn livery(&mut self) -> Option<LiveryBytes> {
        self.take(6)?.try_into().ok()
    }
}

fn put_ctl(w: &mut W, c: &Ctl) {
    w.unit(c.throttle);
    w.signed(c.steer);
    w.u8(c.brake as u8 | (c.reverse as u8) << 1 | (c.nitro as u8) << 2);
}

fn get_ctl(r: &mut R) -> Option<Ctl> {
    let throttle = r.unit()?;
    let steer = r.signed()?;
    let f = r.u8()?;
    Some(Ctl {
        throttle,
        steer,
        brake: f & 1 != 0,
        reverse: f & 2 != 0,
        nitro: f & 4 != 0,
    })
}

fn put_car(w: &mut W, c: &CarSnap) {
    w.f32(c.pos[0]);
    w.f32(c.pos[1]);
    w.f32(c.angle);
    w.f32(c.speed);
    w.f32(c.knock[0]);
    w.f32(c.knock[1]);
    w.f32(c.spin);
    w.f32(c.z);
    w.f32(c.vz);
    w.u8(c.air as u8 | (c.reversing as u8) << 1);
    w.u8(c.lap);
    w.u16(c.wp);
    w.u8(c.place);
    w.f32(c.fuel);
    put_ctl(w, &c.ctl);
}

fn get_car(r: &mut R) -> Option<CarSnap> {
    let pos = [r.f32()?, r.f32()?];
    let angle = r.f32()?;
    let speed = r.f32()?;
    let knock = [r.f32()?, r.f32()?];
    let spin = r.f32()?;
    let z = r.f32()?;
    let vz = r.f32()?;
    let f = r.u8()?;
    let lap = r.u8()?;
    let wp = r.u16()?;
    let place = r.u8()?;
    let fuel = r.f32()?;
    let ctl = get_ctl(r)?;
    Some(CarSnap {
        pos,
        angle,
        speed,
        knock,
        spin,
        z,
        vz,
        air: f & 1 != 0,
        reversing: f & 2 != 0,
        lap,
        wp,
        place,
        fuel,
        ctl,
    })
}

fn encode(m: &Msg) -> Vec<u8> {
    match m {
        Msg::Hello(l) => {
            let mut w = W::new(1);
            w.bytes(l);
            w.0
        }
        Msg::Input {
            race_id,
            seq,
            input,
            state,
        } => {
            let mut w = W::new(2);
            w.u16(*race_id);
            w.u16(*seq);
            w.unit(input.throttle);
            w.signed(input.steer);
            w.u8(input.nitro as u8 | (input.down as u8) << 1);
            put_car(&mut w, state);
            w.0
        }
        Msg::Bye => W::new(3).0,
        Msg::Reject(r) => {
            let mut w = W::new(4);
            w.u8(match r {
                Reject::Full => 1,
                Reject::Version => 2,
            });
            w.0
        }
        Msg::Lobby(info) => {
            let mut w = W::new(5);
            w.u8(info.you);
            w.bool(info.racing);
            w.u8(info.players.len().min(MAX_PLAYERS) as u8);
            for l in info.players.iter().take(MAX_PLAYERS) {
                w.bytes(l);
            }
            w.0
        }
        Msg::Snap(s) => {
            let mut w = W::new(6);
            w.u16(s.race_id);
            w.u64(s.seed);
            w.u32(s.tick);
            w.u8(s.you);
            w.u8(s.humans);
            for l in &s.liveries {
                w.bytes(l);
            }
            w.u8(match s.phase {
                Phase::Countdown => 0,
                Phase::Race => 1,
                Phase::Results => 2,
            });
            w.f32(s.timer);
            w.bytes(&s.order);
            w.u8(s.cars.len().min(MAX_PLAYERS) as u8);
            for c in s.cars.iter().take(MAX_PLAYERS) {
                put_car(&mut w, c);
            }
            w.0
        }
        Msg::Closed => W::new(7).0,
    }
}

fn decode(buf: &[u8]) -> Decoded {
    if buf.len() < 4 || buf[..2] != MAGIC {
        return Decoded::Junk;
    }
    if buf[2] != VERSION {
        return Decoded::BadVersion;
    }
    let mut r = R { b: buf, i: 4 };
    match parse(buf[3], &mut r) {
        Some(m) => Decoded::Msg(m),
        None => Decoded::Junk,
    }
}

fn parse(kind: u8, r: &mut R) -> Option<Msg> {
    Some(match kind {
        1 => Msg::Hello(r.livery()?),
        2 => {
            let race_id = r.u16()?;
            let seq = r.u16()?;
            let throttle = r.unit()?;
            let steer = r.signed()?;
            let f = r.u8()?;
            let state = get_car(r)?;
            Msg::Input {
                race_id,
                seq,
                input: Input {
                    throttle,
                    steer,
                    nitro: f & 1 != 0,
                    down: f & 2 != 0,
                },
                state,
            }
        }
        3 => Msg::Bye,
        4 => Msg::Reject(if r.u8()? == 2 {
            Reject::Version
        } else {
            Reject::Full
        }),
        5 => {
            let you = r.u8()?;
            let racing = r.bool()?;
            let n = r.u8()? as usize;
            if n > MAX_PLAYERS {
                return None;
            }
            let players = (0..n).map(|_| r.livery()).collect::<Option<Vec<_>>>()?;
            Msg::Lobby(LobbyInfo {
                you,
                racing,
                players,
            })
        }
        6 => {
            let race_id = r.u16()?;
            let seed = r.u64()?;
            let tick = r.u32()?;
            let you = r.u8()?;
            let humans = r.u8()?;
            let mut liveries = [[0; 6]; MAX_PLAYERS];
            for l in &mut liveries {
                *l = r.livery()?;
            }
            let phase = match r.u8()? {
                0 => Phase::Countdown,
                1 => Phase::Race,
                2 => Phase::Results,
                _ => return None,
            };
            let timer = r.f32()?;
            let mut order = [0u8; MAX_PLAYERS];
            order.copy_from_slice(r.take(MAX_PLAYERS)?);
            let n = r.u8()? as usize;
            if n > MAX_PLAYERS || humans as usize > MAX_PLAYERS || you as usize >= MAX_PLAYERS {
                return None;
            }
            let mut cars = Vec::with_capacity(n);
            for _ in 0..n {
                cars.push(get_car(r)?);
            }
            Msg::Snap(Snapshot {
                race_id,
                seed,
                tick,
                you,
                humans,
                liveries,
                phase,
                timer,
                order,
                cars,
            })
        }
        7 => Msg::Closed,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------
// Addresses
// ---------------------------------------------------------------------------------------------

/// Parse what a player typed: `192.168.1.5` or `192.168.1.5:7777` (the port defaults to `PORT`).
pub fn parse_addr(text: &str) -> Option<SocketAddr> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(a) = t.parse::<SocketAddr>() {
        return Some(a);
    }
    t.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, PORT))
}

/// This machine's address on the local network, for the host to read out to friends. (Connecting
/// a UDP socket sends nothing; it only makes the system pick the network it would use.)
pub fn local_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

// ---------------------------------------------------------------------------------------------
// Host
// ---------------------------------------------------------------------------------------------

/// A guest connected to the host.
pub struct Peer {
    pub addr: SocketAddr,
    pub livery: LiveryBytes,
    input: Input,
    input_at: f32,
    /// The newest packet number seen, and the car state in it until the game has taken it.
    seq: Option<u16>,
    state: Option<CarSnap>,
    seen: f32,
    /// The car this guest drives in the current race; `None` while it waits for the next one.
    pub car: Option<usize>,
}

/// Something the host noticed that the game must react to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The guest driving this car left or timed out: hand the car to the computer.
    Dropped(usize),
}

pub struct Host {
    sock: UdpSocket,
    pub port: u16,
    /// This machine's address on the local network (what friends on it type to join).
    pub lan: Option<IpAddr>,
    now: f32,
    pub peers: [Option<Peer>; MAX_PLAYERS - 1],
    pub race_id: u16,
    pub seed: u64,
    /// A race has been started (new guests wait for the next one).
    pub racing: bool,
    /// The host's own livery (the game keeps it current).
    pub own: LiveryBytes,
    /// Final liveries of the human cars in the current race, by car index.
    pub liveries: Vec<LiveryBytes>,
    tick: u32,
    snap_acc: f32,
    lobby_acc: f32,
}

impl Host {
    /// Listen on `PORT` (or the next free port after it).
    pub fn bind(own: LiveryBytes) -> std::io::Result<Host> {
        let mut last = None;
        for port in PORT..PORT + 10 {
            match UdpSocket::bind(("0.0.0.0", port)) {
                Ok(sock) => {
                    sock.set_nonblocking(true)?;
                    return Ok(Host {
                        sock,
                        port,
                        lan: local_ip(),
                        now: 0.0,
                        peers: [None, None, None],
                        race_id: 0,
                        seed: 0,
                        racing: false,
                        own,
                        liveries: vec![own],
                        tick: 0,
                        snap_acc: 0.0,
                        lobby_acc: 0.0,
                    });
                }
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| ErrorKind::AddrInUse.into()))
    }

    /// Everyone in the lobby, the host first.
    pub fn players(&self) -> Vec<LiveryBytes> {
        let mut v = vec![self.own];
        v.extend(self.peers.iter().flatten().map(|p| p.livery));
        v
    }

    /// The controls of the guest driving `car`, if there is one.
    pub fn input_for(&self, car: usize) -> Option<Input> {
        let p = self.peers.iter().flatten().find(|p| p.car == Some(car))?;
        Some(if self.now - p.input_at > STALE_INPUT {
            Input::default()
        } else {
            p.input
        })
    }

    /// The newest state of its own car that the guest driving `car` has reported, once.
    pub fn take_state(&mut self, car: usize) -> Option<CarSnap> {
        self.peers
            .iter_mut()
            .flatten()
            .find(|p| p.car == Some(car))?
            .state
            .take()
    }

    fn send(&self, to: SocketAddr, m: &Msg) {
        // A full buffer or an unreachable peer just loses a packet, which the protocol expects.
        let _ = self.sock.send_to(&encode(m), to);
    }

    /// Receive everything waiting, answer joiners, drop silent guests and (in the lobby, or for
    /// guests waiting out a race) announce who is here.
    pub fn poll(&mut self, dt: f32) -> Vec<Event> {
        self.now += dt;
        let mut events = vec![];
        let mut buf = [0u8; 1024];
        for _ in 0..256 {
            let (n, from) = match self.sock.recv_from(&mut buf) {
                Ok(x) => x,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                // Windows reports an earlier send to a closed port as a receive error: ignore.
                Err(_) => continue,
            };
            match decode(&buf[..n]) {
                Decoded::Msg(m) => self.handle(from, m, &mut events),
                Decoded::BadVersion => self.send(from, &Msg::Reject(Reject::Version)),
                Decoded::Junk => {}
            }
        }
        let now = self.now;
        for i in 0..self.peers.len() {
            if self.peers[i]
                .as_ref()
                .is_some_and(|p| now - p.seen > TIMEOUT)
            {
                self.drop_peer(i, &mut events);
            }
        }
        self.lobby_acc += dt;
        if self.lobby_acc >= 0.25 {
            self.lobby_acc = 0.0;
            self.announce();
        }
        events
    }

    fn drop_peer(&mut self, i: usize, events: &mut Vec<Event>) {
        if let Some(p) = self.peers[i].take() {
            if let Some(car) = p.car {
                events.push(Event::Dropped(car));
            }
        }
    }

    fn handle(&mut self, from: SocketAddr, m: Msg, events: &mut Vec<Event>) {
        let known = self
            .peers
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.addr == from));
        match m {
            Msg::Hello(livery) => {
                let i = match known {
                    Some(i) => i,
                    None => match self.peers.iter().position(|p| p.is_none()) {
                        Some(i) => {
                            self.peers[i] = Some(Peer {
                                addr: from,
                                livery,
                                input: Input::default(),
                                input_at: self.now,
                                seq: None,
                                state: None,
                                seen: self.now,
                                car: None,
                            });
                            i
                        }
                        None => return self.send(from, &Msg::Reject(Reject::Full)),
                    },
                };
                if let Some(p) = &mut self.peers[i] {
                    p.seen = self.now;
                    p.livery = livery;
                }
                // Answer at once so the joiner sees the lobby without waiting for the next beat.
                self.announce_to(i);
            }
            Msg::Input {
                race_id,
                seq,
                input,
                state,
            } => {
                if let (Some(i), true) = (known, race_id == self.race_id) {
                    if let Some(p) = &mut self.peers[i] {
                        p.seen = self.now;
                        // Ignore packets that arrive out of order (UDP may reorder them).
                        if p.seq.is_none_or(|last| (seq.wrapping_sub(last) as i16) > 0) {
                            p.seq = Some(seq);
                            p.input = input;
                            p.input_at = self.now;
                            p.state = Some(state);
                        }
                    }
                }
            }
            Msg::Bye => {
                if let Some(i) = known {
                    self.drop_peer(i, events);
                }
            }
            // Messages only a host sends.
            Msg::Reject(_) | Msg::Lobby(_) | Msg::Snap(_) | Msg::Closed => {}
        }
    }

    fn lobby_info(&self, i: usize) -> LobbyInfo {
        let you = self.peers[..i].iter().flatten().count() as u8 + 1;
        LobbyInfo {
            you,
            racing: self.racing,
            players: self.players(),
        }
    }

    fn announce_to(&self, i: usize) {
        if let Some(p) = &self.peers[i] {
            self.send(p.addr, &Msg::Lobby(self.lobby_info(i)));
        }
    }

    /// Lobby news for every guest who is not in the race (in the lobby, or joined too late).
    fn announce(&self) {
        for i in 0..self.peers.len() {
            if self.peers[i].as_ref().is_some_and(|p| p.car.is_none()) {
                self.announce_to(i);
            }
        }
    }

    /// Start a race with `seed`: every guest present gets the next car, the liveries are made
    /// distinct, and the cars' liveries (by car index) are returned.
    pub fn begin_race(&mut self, seed: u64) -> Vec<LiveryBytes> {
        self.race_id = self.race_id.wrapping_add(1);
        self.seed = seed;
        self.racing = true;
        self.tick = 0;
        self.snap_acc = 0.0;
        let mut list = vec![self.own];
        let mut car = 1;
        for p in self.peers.iter_mut().flatten() {
            p.car = Some(car);
            p.input = Input::default();
            p.input_at = self.now;
            p.seq = None;
            p.state = None;
            list.push(p.livery);
            car += 1;
        }
        make_distinct(&mut list);
        self.liveries = list.clone();
        list
    }

    /// True when a snapshot is due (30 a second).
    pub fn snap_due(&mut self, dt: f32) -> bool {
        self.snap_acc += dt;
        if self.snap_acc >= 1.0 / SEND_RATE {
            self.snap_acc %= 1.0 / SEND_RATE;
            true
        } else {
            false
        }
    }

    /// Send every guest in the race the state of the race (each with its own car number).
    pub fn send_snaps(
        &mut self,
        phase: Phase,
        timer: f32,
        order: [u8; MAX_PLAYERS],
        cars: &[CarSnap],
    ) {
        self.tick = self.tick.wrapping_add(1);
        let mut liveries = [[0; 6]; MAX_PLAYERS];
        for (slot, l) in liveries.iter_mut().zip(&self.liveries) {
            *slot = *l;
        }
        for p in self.peers.iter().flatten() {
            let Some(car) = p.car else { continue };
            let snap = Snapshot {
                race_id: self.race_id,
                seed: self.seed,
                tick: self.tick,
                you: car as u8,
                humans: self.liveries.len() as u8,
                liveries,
                phase,
                timer,
                order,
                cars: cars.to_vec(),
            };
            self.send(p.addr, &Msg::Snap(snap));
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        for p in self.peers.iter().flatten() {
            self.send(p.addr, &Msg::Closed);
        }
    }
}

/// Give every livery its own design and paint, bumping later players off ones already taken.
pub fn make_distinct(list: &mut [LiveryBytes]) {
    let (kinds, paints) = (Livery::COUNTS[0] as u8, Livery::COUNTS[1] as u8);
    for i in 1..list.len() {
        // (There are more designs and paints than players, so these loops always end.)
        while list[..i].iter().any(|l| l[0] == list[i][0]) {
            list[i][0] = (list[i][0] + 1) % kinds;
        }
        while list[..i].iter().any(|l| l[1] == list[i][1]) {
            list[i][1] = (list[i][1] + 1) % paints;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// Hello sent, no answer yet.
    Connecting,
    Joined,
    /// Could not join or lost the host; the text says why.
    Failed(String),
}

pub struct Client {
    sock: UdpSocket,
    pub host: SocketAddr,
    now: f32,
    heard: f32,
    hello_acc: f32,
    input_acc: f32,
    pub link: Link,
    pub lobby: Option<LobbyInfo>,
    snap: Option<Snapshot>,
    last: Option<(u16, u32)>,
    /// This player's livery (sent to the host with every hello).
    pub livery: LiveryBytes,
    /// The controls to send while `sending` is on.
    pub input: Input,
    /// The state of this player's own car, sent along with the controls.
    pub state: CarSnap,
    seq: u16,
    pub sending: bool,
    /// The race the host is running (inputs are tagged with it).
    race_id: u16,
}

impl Client {
    pub fn connect(host: SocketAddr, livery: LiveryBytes) -> std::io::Result<Client> {
        let bind = if host.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let sock = UdpSocket::bind(bind)?;
        sock.connect(host)?;
        sock.set_nonblocking(true)?;
        let c = Client {
            sock,
            host,
            now: 0.0,
            heard: 0.0,
            hello_acc: 0.0,
            input_acc: 0.0,
            link: Link::Connecting,
            lobby: None,
            snap: None,
            last: None,
            livery,
            input: Input::default(),
            state: CarSnap::default(),
            seq: 0,
            sending: false,
            race_id: 0,
        };
        c.hello();
        Ok(c)
    }

    fn send(&self, m: &Msg) {
        let _ = self.sock.send(&encode(m));
    }

    fn hello(&self) {
        self.send(&Msg::Hello(self.livery));
    }

    /// The newest snapshot not yet taken.
    pub fn take_snap(&mut self) -> Option<Snapshot> {
        self.snap.take()
    }

    pub fn poll(&mut self, dt: f32) {
        self.now += dt;
        let mut buf = [0u8; 1024];
        for _ in 0..256 {
            let n = match self.sock.recv(&mut buf) {
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => continue,
            };
            match decode(&buf[..n]) {
                Decoded::Msg(m) => self.handle(m),
                Decoded::BadVersion => {
                    self.link = Link::Failed("The host has a different version of the game".into());
                }
                Decoded::Junk => {}
            }
        }
        if self.link == Link::Connecting && self.now > CONNECT_TIMEOUT {
            self.link = Link::Failed(format!("No answer from {}", self.host));
        } else if self.link == Link::Joined && self.now - self.heard > TIMEOUT {
            self.link = Link::Failed("Lost the connection to the host".into());
        }
        if matches!(self.link, Link::Failed(_)) {
            return;
        }
        self.hello_acc += dt;
        if self.hello_acc >= 0.5 {
            self.hello_acc = 0.0;
            self.hello();
        }
        self.input_acc += dt;
        if self.input_acc >= 1.0 / SEND_RATE {
            self.input_acc %= 1.0 / SEND_RATE;
            if self.sending {
                self.seq = self.seq.wrapping_add(1);
                self.send(&Msg::Input {
                    race_id: self.race_id,
                    seq: self.seq,
                    input: self.input,
                    state: self.state,
                });
            }
        }
    }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Lobby(info) => {
                self.heard = self.now;
                self.link = Link::Joined;
                self.lobby = Some(info);
            }
            Msg::Snap(s) => {
                self.heard = self.now;
                self.link = Link::Joined;
                // Drop snapshots that arrive late (UDP may reorder them).
                let newer = match self.last {
                    Some((id, tick)) => id != s.race_id || s.tick > tick,
                    None => true,
                };
                if newer {
                    self.last = Some((s.race_id, s.tick));
                    self.race_id = s.race_id;
                    self.snap = Some(s);
                }
            }
            Msg::Reject(Reject::Full) => self.link = Link::Failed("The game is full".into()),
            Msg::Reject(Reject::Version) => {
                self.link = Link::Failed("The host has a different version of the game".into());
            }
            Msg::Closed => self.link = Link::Failed("The host closed the game".into()),
            Msg::Hello(_) | Msg::Input { .. } | Msg::Bye => {}
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.send(&Msg::Bye);
    }
}

/// An online session, either hosting or joined.
pub enum Net {
    Host(Host),
    Client(Client),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> Snapshot {
        let car = |k: f32| CarSnap {
            pos: [10.5 + k, -3.25],
            angle: 1.5,
            speed: 120.0,
            knock: [1.0, -2.0],
            spin: 0.5,
            z: 4.0,
            vz: -1.0,
            air: true,
            reversing: false,
            lap: 2,
            wp: 17,
            place: 0,
            fuel: 2.5,
            ctl: Ctl {
                throttle: 1.0,
                steer: -1.0,
                brake: false,
                reverse: false,
                nitro: true,
            },
        };
        Snapshot {
            race_id: 9,
            seed: 0xDEAD_BEEF_1234,
            tick: 77,
            you: 2,
            humans: 3,
            liveries: [
                [0, 1, 2, 3, 4, 5],
                [1, 2, 3, 4, 5, 6],
                [2, 3, 4, 5, 6, 7],
                [0; 6],
            ],
            phase: Phase::Race,
            timer: 1.5,
            order: [2, 0, 1, 3],
            cars: (0..4).map(|k| car(k as f32)).collect(),
        }
    }

    fn roundtrip(m: Msg) -> Msg {
        match decode(&encode(&m)) {
            Decoded::Msg(m) => m,
            _ => panic!("did not decode"),
        }
    }

    #[test]
    fn snapshot_round_trips() {
        let s = snapshot();
        assert_eq!(roundtrip(Msg::Snap(s.clone())), Msg::Snap(s));
    }

    #[test]
    fn snapshot_fits_in_one_small_packet() {
        assert!(encode(&Msg::Snap(snapshot())).len() < 400);
    }

    #[test]
    fn small_messages_round_trip() {
        let hello = Msg::Hello([1, 2, 3, 4, 5, 6]);
        assert_eq!(roundtrip(hello.clone()), hello);
        let lobby = Msg::Lobby(LobbyInfo {
            you: 1,
            racing: true,
            players: vec![[0; 6], [1; 6]],
        });
        assert_eq!(roundtrip(lobby.clone()), lobby);
        assert_eq!(roundtrip(Msg::Bye), Msg::Bye);
        assert_eq!(roundtrip(Msg::Closed), Msg::Closed);
        assert_eq!(
            roundtrip(Msg::Reject(Reject::Full)),
            Msg::Reject(Reject::Full)
        );
    }

    #[test]
    fn input_survives_quantising() {
        let input = Input {
            throttle: 1.0,
            steer: -0.5,
            nitro: true,
            down: false,
        };
        let state = CarSnap::default();
        let Msg::Input {
            race_id,
            input: got,
            ..
        } = roundtrip(Msg::Input {
            race_id: 3,
            seq: 1,
            input,
            state,
        })
        else {
            panic!("wrong message");
        };
        assert_eq!(race_id, 3);
        assert_eq!(got.throttle, 1.0);
        assert!((got.steer + 0.5).abs() < 0.01);
        assert!(got.nitro && !got.down);
    }

    #[test]
    fn junk_and_other_versions_are_refused() {
        assert!(matches!(decode(b"hello"), Decoded::Junk));
        assert!(matches!(decode(&[]), Decoded::Junk));
        let mut other = encode(&Msg::Bye);
        other[2] = VERSION + 1;
        assert!(matches!(decode(&other), Decoded::BadVersion));
        // A snapshot cut short must not decode.
        let full = encode(&Msg::Snap(snapshot()));
        assert!(matches!(decode(&full[..full.len() - 3]), Decoded::Junk));
    }

    #[test]
    fn non_finite_numbers_are_refused() {
        let mut bytes = encode(&Msg::Snap(snapshot()));
        // The timer follows the fixed header: magic 2 + version 1 + type 1 + race 2 + seed 8 +
        // tick 4 + you 1 + humans 1 + liveries 24 + phase 1 = 45.
        bytes[45..49].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(matches!(decode(&bytes), Decoded::Junk));
    }

    #[test]
    fn liveries_are_made_distinct() {
        let mut list = vec![[0, 0, 0, 0, 0, 0]; 4];
        make_distinct(&mut list);
        for i in 0..4 {
            for j in 0..i {
                assert_ne!(list[i][0], list[j][0], "same design");
                assert_ne!(list[i][1], list[j][1], "same paint");
            }
        }
    }

    #[test]
    fn addresses_parse() {
        assert_eq!(
            parse_addr("10.0.0.2"),
            Some(SocketAddr::new("10.0.0.2".parse().unwrap(), PORT))
        );
        assert_eq!(parse_addr(" 10.0.0.2:9000 ").map(|a| a.port()), Some(9000));
        assert_eq!(parse_addr(""), None);
        assert_eq!(parse_addr("not an address"), None);
    }

    /// A real host and client on the loopback interface: join, race, send controls, see a snapshot.
    #[test]
    fn host_and_client_talk_over_loopback() {
        let mut host = Host::bind([0; 6]).expect("bind");
        let addr = SocketAddr::new("127.0.0.1".parse().unwrap(), host.port);
        let mut client = Client::connect(addr, [1; 6]).expect("connect");
        let step = |host: &mut Host, client: &mut Client| {
            for _ in 0..40 {
                host.poll(0.02);
                client.poll(0.02);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        step(&mut host, &mut client);
        assert_eq!(client.link, Link::Joined);
        assert_eq!(client.lobby.as_ref().map(|l| l.players.len()), Some(2));
        assert_eq!(host.players().len(), 2);

        let liveries = host.begin_race(42);
        assert_eq!(liveries.len(), 2);
        client.sending = true;
        client.race_id = host.race_id;
        client.input = Input {
            throttle: 1.0,
            steer: 1.0,
            nitro: false,
            down: false,
        };
        let cars = vec![CarSnap::default(); 4];
        for _ in 0..40 {
            host.send_snaps(Phase::Race, 0.0, [0, 1, 2, 3], &cars);
            host.poll(0.02);
            client.poll(0.02);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let snap = client.take_snap().expect("a snapshot arrived");
        assert_eq!(
            (snap.race_id, snap.seed, snap.you, snap.humans),
            (host.race_id, 42, 1, 2)
        );
        assert_eq!(host.input_for(1).map(|i| i.throttle), Some(1.0));

        drop(client); // says goodbye
        let mut dropped = vec![];
        for _ in 0..20 {
            dropped.extend(host.poll(0.02));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(dropped, vec![Event::Dropped(1)]);
    }
}
