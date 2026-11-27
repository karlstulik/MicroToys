//! Car sound effects. Everything is synthesised at start-up into in-memory WAV files, so the game
//! needs no audio assets.

use bevy::audio::{AudioSinkPlayback, Volume};
use crate::track::Surface;
use bevy::prelude::*;
use std::f32::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 22_050;

/// One-off sounds the game logic asks for.
#[derive(Clone, Copy)]
pub enum Sfx {
    /// Knock against a barrier; strength roughly 0..=3+. `vol` is the loudness from distance to the
    /// player; `pitch` comes from the car's body (`Car::crash_tone`).
    Crash {
        strength: f32,
        vol: f32,
        pitch: f32,
    },
    /// Car-to-car knock with a plastic scrape; same scales as `Crash`.
    Bump {
        strength: f32,
        vol: f32,
    },
    /// Medium clunk of a car nudging a barrier: harder than a scrape, softer than a `Crash`.
    Knock {
        strength: f32,
        vol: f32,
        pitch: f32,
    },
    /// Light plastic click of two cars just touching.
    Tap {
        vol: f32,
    },
    /// Boost whoosh; `pitch` and `loud` come from the nitro part (`Car::nitro_tone`).
    Nitro {
        vol: f32,
        pitch: f32,
        loud: f32,
    },
    /// Touching down; `pitch` comes from the springs (`Car::landing_tone`).
    Land {
        vol: f32,
        pitch: f32,
    },
    /// Exhaust pop on lift-off (race engine): which of the `BACKFIRES` recordings, and a slight
    /// random pitch so a burble of them never repeats exactly.
    Backfire {
        vol: f32,
        variant: usize,
        pitch: f32,
    },
    /// Quick woosh-plop of a car dropping into a puddle; `pitch` rises with speed.
    SplashIn {
        vol: f32,
        pitch: f32,
    },
    /// Woosh of a car leaving a puddle, spray flying off the tyres.
    SplashOut {
        vol: f32,
        pitch: f32,
    },
    /// Start-light beep: one for each number of the countdown, and a higher, longer one on `go`.
    Beep {
        go: bool,
    },
}

#[derive(Resource)]
pub struct Sounds {
    engines: [Handle<AudioSource>; 4],
    splash: Handle<AudioSource>,
    splash_in: Handle<AudioSource>,
    splash_out: Handle<AudioSource>,
    crash: Handle<AudioSource>,
    bump: Handle<AudioSource>,
    scrape: Handle<AudioSource>,
    wall_scrape: Handle<AudioSource>,
    knock: Handle<AudioSource>,
    tap: Handle<AudioSource>,
    nitro: Handle<AudioSource>,
    land: Handle<AudioSource>,
    beep: Handle<AudioSource>,
    go_beep: Handle<AudioSource>,
    whine: Handle<AudioSource>,
    growl: Handle<AudioSource>,
    tread: Handle<AudioSource>,
    rolls: [Handle<AudioSource>; SURFACES.len()],
    backfires: [Handle<AudioSource>; BACKFIRES],
}

/// Which upgrade an extra engine-side loop belongs to.
#[derive(Clone, Copy, PartialEq)]
pub enum LayerKind {
    /// Turbo: a whistle over the engine that climbs with the revs.
    Whine,
    /// Race engine: a deep growl with exhaust pops.
    Growl,
    /// Off-road tyres: the hum of knobbly tread on the road.
    Tread,
    /// The tyres rolling over this road surface (heard on every car, on the surface it is driving on).
    Roll(Surface),
}

/// Every road surface, in the order of `Sounds::rolls`.
pub const SURFACES: [Surface; 8] = [
    Surface::Asphalt,
    Surface::Dirt,
    Surface::Sand,
    Surface::Mud,
    Surface::Snow,
    Surface::SnowDirt,
    Surface::Slush,
    Surface::Ice,
];

/// A looping sound of car `car` that is only heard when it has the matching part fitted.
#[derive(Component)]
pub struct Layer {
    pub car: usize,
    pub kind: LayerKind,
}

/// The looping scuff heard while a car rubs along a barrier.
#[derive(Component)]
pub struct WallScrape;

/// The looping engine of car `0`.
#[derive(Component)]
pub struct Engine(pub usize);

/// The looping splash of car `0`, audible only while it is in a puddle.
#[derive(Component)]
pub struct Puddle(pub usize);

/// The looping scrape heard while cars grind against each other.
#[derive(Component)]
pub struct Scrape;

fn wav(samples: &[f32]) -> AudioSource {
    let mut b = Vec::with_capacity(44 + samples.len() * 2);
    let data_len = (samples.len() * 2) as u32;
    b.extend(b"RIFF");
    b.extend((36 + data_len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(1u16.to_le_bytes()); // mono
    b.extend(RATE.to_le_bytes());
    b.extend((RATE * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    for s in samples {
        b.extend(((s.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
    }
    AudioSource {
        bytes: Arc::from(b),
    }
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Engine character: firing rate (Hz) at normal speed, per-cylinder loudness pattern (repeats),
/// how fast the harmonics die away, extra half-rate rumble, and intake/exhaust noise.
struct Voice {
    fire: f32,
    pattern: &'static [f32],
    rolloff: f32,
    rumble: f32,
    noise: f32,
}

/// Four different engines: a hatchback four-pot, a lumpy V8, a screaming high-revver, a rasping two-stroke.
const VOICES: [Voice; 4] = [
    Voice {
        fire: 48.0,
        pattern: &[1.0, 0.92, 0.97, 0.9],
        rolloff: 1.3,
        rumble: 0.25,
        noise: 0.10,
    },
    Voice {
        fire: 34.0,
        pattern: &[1.0, 0.65, 0.85, 0.55, 0.95, 0.6, 0.8, 0.7],
        rolloff: 1.0,
        rumble: 0.6,
        noise: 0.14,
    },
    Voice {
        fire: 105.0,
        pattern: &[1.0, 1.0, 0.98, 1.0, 1.0, 0.97],
        rolloff: 0.7,
        rumble: 0.0,
        noise: 0.08,
    },
    Voice {
        fire: 72.0,
        pattern: &[1.0, 0.8],
        rolloff: 0.55,
        rumble: 0.1,
        noise: 0.28,
    },
];

/// A looping engine note built from firing pulses. Whole firing cycles fit the loop, so it repeats cleanly.
fn engine(v: &Voice, seed: u32) -> AudioSource {
    let secs = 0.6;
    let plen = v.pattern.len();
    let groups = ((v.fire * secs) / plen as f32).round().max(1.0) as usize;
    let cycles = groups * plen;
    let n = (cycles as f32 / v.fire * RATE as f32) as usize;
    let mut rng = Noise(seed);
    let mut lp = 0.0;
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let c = i as f32 / n as f32 * cycles as f32;
            let (idx, ph) = (c as usize % plen, c.fract());
            let amp = v.pattern[idx];
            let mut pulse = 0.0;
            for k in 1..=14 {
                let k = k as f32;
                pulse += (TAU * k * ph + 0.6 * k.sqrt()).sin() / k.powf(v.rolloff);
            }
            let sub = (TAU * c / plen as f32).sin() + 0.5 * (TAU * c / plen as f32 * 2.0).sin();
            lp += (rng.next() - lp) * 0.3;
            let rasp = lp * v.noise * 6.0 * (1.0 - ph).powi(2);
            (pulse * 0.28 * amp + sub * v.rumble * 0.3 + rasp) * 0.5
        })
        .collect();
    // Cross-fade the seam so the random noise does not click when the loop restarts.
    let f = 200.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail = s[n - f + i];
        s[i] = s[i] * t + tail * (1.0 - t);
    }
    s.truncate(n - f);
    wav(&s)
}

/// Water for driving through a puddle: a soft low-passed wash with little rising bubble blips.
fn splash() -> AudioSource {
    let mut rng = Noise(0xC0FF_EE11);
    let n = RATE as usize;
    // Bubbles: (start sample, base frequency, length in samples), scattered through the loop.
    let bubbles: Vec<(usize, f32, usize)> = (0..22)
        .map(|_| {
            let at = ((rng.next() * 0.5 + 0.5) * n as f32) as usize;
            let f = 500.0 + (rng.next() * 0.5 + 0.5) * 1100.0;
            (at, f, 900 + ((rng.next() * 0.5 + 0.5) * 1200.0) as usize)
        })
        .collect();
    let (mut a, mut b) = (0.0, 0.0);
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let x = rng.next();
            // Two low-pass stages leave a soft, rushing wash with the harsh hiss removed.
            a += (x - a) * 0.12;
            b += (a - b) * 0.2;
            let swell = 0.65 + 0.35 * (TAU * 3.0 * t).sin() * (TAU * 5.0 * t).cos();
            let mut out = b * 2.2 * swell;
            for &(at, f, len) in &bubbles {
                let k = (i + n - at) % n;
                if k < len {
                    let u = k as f32 / len as f32;
                    // The pitch climbs as the bubble rises, which is what makes it sound wet.
                    let ph = TAU * f * (u * len as f32 / RATE as f32) * (1.0 + 0.9 * u);
                    out += ph.sin() * (u * 12.0).min(1.0) * (1.0 - u).powi(2) * 0.16;
                }
            }
            out
        })
        .collect();
    let f = 300.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail = s[n - f + i];
        s[i] = s[i] * t + tail * (1.0 - t);
    }
    s.truncate(n - f);
    wav(&s)
}

/// Entering a puddle: a short, soft wet woosh with a small bubbly blip at the end.
fn splash_in() -> AudioSource {
    let mut rng = Noise(0x5107_1A4B);
    let n = (RATE as f32 * 0.3) as usize;
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // Three low-pass stages: a soft rush with no thump or hiss.
            a += (rng.next() - a) * 0.12;
            b += (a - b) * 0.2;
            c += (b - c) * 0.3;
            // Swells up over ~50 ms, then dies away: a woosh, not a hit.
            let rush = c * 4.0 * (t / 0.05).min(1.0).powi(2) * (-t * 11.0).exp();
            // A small high blip, faded in so it never clicks.
            let t2 = (t - 0.06).max(0.0);
            let plop = (TAU * (500.0 + 1800.0 * t2) * t2).sin()
                * (t2 / 0.01).min(1.0)
                * (-t2 * 28.0).exp()
                * 0.18;
            rush + plop
        })
        .collect();
    wav(&s)
}

/// Leaving a puddle: a gentle woosh of spray that swells and fades.
fn splash_out() -> AudioSource {
    let mut rng = Noise(0x0A7B_3C9D);
    let n = (RATE as f32 * 0.5) as usize;
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let u = i as f32 / n as f32;
            a += (rng.next() - a) * 0.1;
            b += (a - b) * 0.18;
            c += (b - c) * 0.3;
            let env = (u / 0.35).min(1.0).powi(2) * (1.0 - u).powi(2);
            c * 4.0 * env
        })
        .collect();
    wav(&s)
}

/// Crunchy plastic thump: noise plus a falling low tone.
fn crash() -> AudioSource {
    let mut rng = Noise(0x1234_5678);
    let n = (RATE as f32 * 0.3) as usize;
    let mut lp = 0.0;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            lp += (rng.next() - lp) * 0.35;
            let thump = (TAU * (110.0 - 220.0 * t).max(40.0) * t).sin();
            (lp * 0.7 + thump * 0.8) * (-t * 14.0).exp()
        })
        .collect();
    wav(&s)
}

/// Car-to-car knock: a short, deeper thump (the scrape is a separate loop).
fn bump() -> AudioSource {
    let mut rng = Noise(0x2468_ACE1);
    let n = (RATE as f32 * 0.25) as usize;
    let mut lp = 0.0;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            lp += (rng.next() - lp) * 0.3;
            let knock = (TAU * (75.0 - 150.0 * t).max(32.0) * t).sin();
            (lp * 0.5 + knock * 0.9) * (-t * 16.0).exp()
        })
        .collect();
    wav(&s)
}

/// Looping rough plastic scrape: band-passed noise chopped by a gritty stutter.
/// The stutter frequencies are whole cycles per loop so it repeats cleanly.
fn scrape() -> AudioSource {
    let mut rng = Noise(0x0BAD_F00D);
    let n = RATE as usize / 2;
    let (mut a, mut b) = (0.0, 0.0);
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let x = rng.next();
            a += (x - a) * 0.6;
            b += (a - b) * 0.15;
            let grit = 0.55 + 0.45 * (TAU * 22.0 * t).sin() * (TAU * 8.0 * t).cos();
            (a - b) * grit * 1.4
        })
        .collect();
    let f = 300.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail = s[n - f + i];
        s[i] = s[i] * t + tail * (1.0 - t);
    }
    s.truncate(n - f);
    wav(&s)
}

/// Looping scuff of a body dragging along a barrier: lower, duller and more rumbling than the
/// car-to-car scrape. Stutter frequencies are whole cycles per loop so it repeats cleanly.
fn wall_scrape() -> AudioSource {
    let mut rng = Noise(0x5CAF_F01D);
    let n = RATE as usize * 2 / 3;
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let x = rng.next();
            a += (x - a) * 0.25;
            b += (a - b) * 0.08;
            c += (b - c) * 0.3;
            let drag =
                0.5 + 0.5 * (TAU * 6.0 * t).sin().abs() * (0.6 + 0.4 * (TAU * 15.0 * t).sin());
            (b * 2.2 + (a - b) * 0.5 + c * 1.5) * drag
        })
        .collect();
    let f = 300.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail = s[n - f + i];
        s[i] = s[i] * t + tail * (1.0 - t);
    }
    s.truncate(n - f);
    wav(&s)
}

/// Hollow clunk against a barrier: a short mid-pitched "tok" with a ringing body, no crunch.
fn knock() -> AudioSource {
    let n = (RATE as f32 * 0.16) as usize;
    let mut rng = Noise(0x7A11_C0DE);
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let tok = (TAU * 190.0 * t).sin() + 0.5 * (TAU * 310.0 * t).sin();
            let click = rng.next() * (-t * 300.0).exp();
            (tok * 0.55 + click * 0.5) * (-t * 28.0).exp()
        })
        .collect();
    wav(&s)
}

/// A tiny high plastic click for cars brushing together.
fn tap() -> AudioSource {
    let n = (RATE as f32 * 0.08) as usize;
    let mut rng = Noise(0x1CED_BEEF);
    let (mut a, mut b) = (0.0, 0.0);
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let x = rng.next();
            a += (x - a) * 0.7;
            b += (a - b) * 0.2;
            let ping = (TAU * 780.0 * t).sin() * 0.4;
            ((a - b) * 0.9 + ping) * (-t * 60.0).exp()
        })
        .collect();
    wav(&s)
}

/// Boost: a deep, low-passed whoosh over a sub-bass rumble that sags in pitch as it fades.
fn nitro() -> AudioSource {
    let mut rng = Noise(0x9E37_79B9);
    let n = (RATE as f32 * 0.9) as usize;
    let (mut a, mut b) = (0.0, 0.0);
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let secs = i as f32 / RATE as f32;
            let x = rng.next();
            a += (x - a) * 0.1;
            b += (a - b) * 0.25;
            let env = (t * 12.0).min(1.0) * (1.0 - t).powf(0.7);
            let rumble = (TAU * (60.0 - 25.0 * t) * secs).sin();
            (b * 3.0 + rumble * 0.6) * env * 0.9
        })
        .collect();
    wav(&s)
}

/// Cross-fade the end of a loop into its start so noise in it does not click at the seam.
fn seamless(mut s: Vec<f32>) -> AudioSource {
    let n = s.len();
    let f = 200.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail = s[n - f + i];
        s[i] = s[i] * t + tail * (1.0 - t);
    }
    s.truncate(n - f);
    wav(&s)
}

/// Turbo whistle: a thin, slightly breathy whine (whole cycles in the loop, so it repeats cleanly).
fn whine() -> AudioSource {
    let mut rng = Noise(0x7A5B_0C11);
    let n = RATE as usize / 2; // 0.5 s: 2600 Hz and 5200 Hz both fit whole cycles
    let mut hp = 0.0;
    let mut prev = 0.0;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // High and thin, so it sits above the engine rather than in it.
            let tone = (TAU * 2600.0 * t).sin() + 0.2 * (TAU * 5200.0 * t).sin();
            // A breathy rush of air through the compressor: white noise, a little brightened.
            let x = rng.next();
            hp = 0.8 * (hp + x - prev);
            prev = x;
            (tone * 0.3 + x * 0.2 + hp * 0.2) * 0.5
        })
        .collect();
    seamless(s)
}

/// Race engine: a deep, raspy growl. (Its exhaust pops are separate one-shots, see `backfire`.)
fn growl() -> AudioSource {
    let mut rng = Noise(0x0B0B_CAFE);
    let fire = 26.0;
    let cycles = 16;
    let n = (cycles as f32 / fire * RATE as f32) as usize;
    let mut lp = 0.0;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let c = i as f32 / n as f32 * cycles as f32;
            let ph = c.fract();
            let mut pulse = 0.0;
            for k in 1..=18 {
                let k = k as f32;
                pulse += (TAU * k * ph + 0.9 * k.sqrt()).sin() / k.powf(0.8);
            }
            lp += (rng.next() - lp) * 0.45;
            let rasp = lp * 0.9 * (1.0 - ph).powi(3);
            (pulse * 0.22 + rasp) * 0.45
        })
        .collect();
    seamless(s)
}

/// How many different backfires there are (picked at random so they never sound canned).
pub const BACKFIRES: usize = 5;

/// One exhaust backfire: unburnt fuel lighting off in the pipe. Each bang is a near-instant
/// crack (broadband, sub-millisecond attack), the pipe's short metallic ring, a low thump of the
/// pressure wave that sags in pitch, and a soft puff of gas after it. Some variants are a quick
/// double or triple "pap-pap" burble, as on a real overrun.
fn backfire(variant: usize) -> AudioSource {
    let mut rng = Noise(0xBAC_F12E ^ (variant as u32).wrapping_mul(0x9E37_79B9).wrapping_add(7));
    // (start time s, strength) of each bang in this variant.
    let bangs: &[(f32, f32)] = match variant % BACKFIRES {
        0 => &[(0.0, 1.0)],
        1 => &[(0.0, 0.8), (0.055, 1.0)],
        2 => &[(0.0, 1.0), (0.07, 0.55), (0.115, 0.75)],
        3 => &[(0.0, 0.6)],
        _ => &[(0.0, 0.9), (0.09, 0.5)],
    };
    // Each variant's pipe rings and thumps at its own pitch.
    let ring = 380.0 + 70.0 * (variant % BACKFIRES) as f32;
    let thump = 95.0 + 12.0 * (variant % 3) as f32;
    let len = bangs.last().map_or(0.0, |b| b.0) + 0.16;
    let n = (RATE as f32 * len) as usize;
    let mut out = vec![0.0f32; n];
    for &(at, k) in bangs {
        let start = (at * RATE as f32) as usize;
        let (mut lp, mut prev, mut hp) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0..n.saturating_sub(start) {
            let t = i as f32 / RATE as f32;
            let x = rng.next();
            // Crack: bright noise, gone in a few milliseconds.
            hp = 0.6 * (hp + x - prev);
            prev = x;
            let crack = hp * (-t * 900.0).exp() * 1.6 + x * (-t * 400.0).exp() * 0.5;
            // The pipe rings briefly, slightly out of tune with itself.
            let pipe = ((TAU * ring * t).sin() + 0.5 * (TAU * ring * 2.13 * t).sin())
                * (-t * 70.0).exp()
                * 0.35;
            // Low thump of the pressure wave, falling in pitch.
            let f = thump * (1.0 - 0.35 * (t * 25.0).min(1.0));
            let body = (TAU * f * t).sin() * (-t * 32.0).exp() * 0.9;
            // A puff of hot gas: dark, soft noise trailing after.
            lp += (x - lp) * 0.08;
            let puff = lp * (t * 300.0).min(1.0) * (-t * 22.0).exp() * 1.4;
            out[start + i] += (crack + pipe + body + puff) * k * 0.55;
        }
    }
    // Fade the last few milliseconds so the tail never clicks off.
    let fade = (RATE as usize / 200).min(n);
    for i in 0..fade {
        out[n - 1 - i] *= i as f32 / fade as f32;
    }
    wav(&out)
}

/// Knobbly off-road tread: a buzzing, rumbling hum of blocks slapping the road.
fn tread() -> AudioSource {
    let mut rng = Noise(0x1EAF_7EAD);
    let n = RATE as usize / 2; // 0.5 s: 40 Hz block rate fits 20 whole cycles
    let (mut a, mut b) = (0.0, 0.0);
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let x = rng.next();
            a += (x - a) * 0.25;
            b += (a - b) * 0.25;
            let blocks = 0.5 + 0.5 * (TAU * 40.0 * t).sin();
            (b * 3.0 * blocks * blocks + 0.25 * (TAU * 80.0 * t).sin()) * 0.6
        })
        .collect();
    seamless(s)
}

/// Tyre noise on one road surface, as a 0.5 s loop. `lo` is the brightness of the noise (low is a
/// dull roar, high is hiss), `hi` how much deep rumble is cut away (0 keeps it), `crackle` the
/// chance per sample of a stone or crystal crunching, `wob_hz` / `wob` the speed and depth of the
/// surface's unevenness and `tone` an optional (whole-cycle) squeal in Hz. The loop is levelled to
/// the same loudness for every surface, then scaled by `gain`.
#[allow(clippy::too_many_arguments)]
fn roll(
    seed: u32,
    lo: f32,
    hi: f32,
    crackle: f32,
    wob_hz: f32,
    wob: f32,
    tone: f32,
    gain: f32,
) -> AudioSource {
    let mut rng = Noise(seed);
    let n = RATE as usize / 2;
    let (mut a, mut a2, mut b, mut c, mut c2) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // Two passes of low-pass filtering: a soft roar instead of white-noise hiss.
            a += (rng.next() - a) * lo;
            a2 += (a - a2) * lo;
            b += (a2 - b) * hi;
            if rng.next().abs() > 1.0 - crackle * 2.0 {
                c = rng.next() * 3.0;
            }
            c *= 0.93;
            c2 += (c - c2) * 0.3; // rounded, so a crunch is a soft pop and not a click
            let wobble = 1.0 - wob + wob * (0.5 + 0.5 * (TAU * wob_hz * t).sin());
            let squeal = if tone > 0.0 { (TAU * tone * t).sin() } else { 0.0 };
            (a2 - b) * wobble * 4.0 + c2 * 0.35 + squeal * 0.02
        })
        .collect();
    let rms = (s.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt().max(1e-4);
    for x in &mut s {
        *x *= 0.2 * gain / rms;
    }
    seamless(s)
}

/// The rolling noise of each surface in `SURFACES` order: a smooth road roar on asphalt, gravelly
/// crunch on dirt, soft shush on sand, low squelch in mud, crunch on snow, sloshing slush and a
/// faint thin whisper on ice.
fn rolls() -> [AudioSource; SURFACES.len()] {
    [
        roll(0xA5F1_0001, 0.12, 0.02, 0.0, 30.0, 0.15, 0.0, 0.8),
        roll(0xD127_0002, 0.2, 0.02, 0.0012, 6.0, 0.3, 0.0, 1.0),
        roll(0x5A9D_0003, 0.08, 0.01, 0.0002, 4.0, 0.4, 0.0, 0.8),
        roll(0x3D00_0004, 0.03, 0.0, 0.0004, 8.0, 0.6, 0.0, 1.2),
        roll(0x5907_0005, 0.12, 0.02, 0.001, 10.0, 0.5, 0.0, 0.9),
        roll(0x5D12_0006, 0.15, 0.02, 0.0012, 8.0, 0.4, 0.0, 1.0),
        roll(0x5100_0007, 0.06, 0.01, 0.0006, 12.0, 0.7, 0.0, 1.1),
        roll(0x1CE0_0008, 0.25, 0.06, 0.0001, 0.0, 0.0, 2400.0, 0.5),
    ]
}

/// An electronic start beep: a steady tone of `freq` Hz lasting `secs`, kept warm with only a
/// little second harmonic to cut through the engines. Soft fades at both ends round off its edges.
fn beep(freq: f32, secs: f32) -> AudioSource {
    let n = (RATE as f32 * secs) as usize;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let tone = (TAU * freq * t).sin() + 0.12 * (TAU * 2.0 * freq * t).sin();
            let env = (t / 0.015).min(1.0) * ((secs - t) / 0.07).clamp(0.0, 1.0);
            tone * env * 0.7
        })
        .collect();
    wav(&s)
}

/// A soft low thud for touching down after a jump.
fn land() -> AudioSource {
    let n = (RATE as f32 * 0.22) as usize;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            (TAU * (70.0 - 120.0 * t).max(35.0) * t).sin() * (-t * 18.0).exp() * 0.9
        })
        .collect();
    wav(&s)
}

pub fn setup(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>, cars: usize) {
    let sounds = Sounds {
        splash: sources.add(splash()),
        splash_in: sources.add(splash_in()),
        splash_out: sources.add(splash_out()),
        engines: std::array::from_fn(|i| {
            sources.add(engine(&VOICES[i], 0x51ED_270B ^ (i as u32 * 7919 + 1)))
        }),
        crash: sources.add(crash()),
        bump: sources.add(bump()),
        scrape: sources.add(scrape()),
        wall_scrape: sources.add(wall_scrape()),
        knock: sources.add(knock()),
        tap: sources.add(tap()),
        nitro: sources.add(nitro()),
        land: sources.add(land()),
        beep: sources.add(beep(440.0, 0.2)),
        go_beep: sources.add(beep(880.0, 0.7)),
        whine: sources.add(whine()),
        growl: sources.add(growl()),
        tread: sources.add(tread()),
        rolls: rolls().map(|r| sources.add(r)),
        backfires: std::array::from_fn(|i| sources.add(backfire(i))),
    };
    commands.spawn((
        Scrape,
        AudioPlayer::new(sounds.scrape.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    commands.spawn((
        WallScrape,
        AudioPlayer::new(sounds.wall_scrape.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    for i in 0..cars {
        commands.spawn((
            Engine(i),
            AudioPlayer::new(sounds.engines[i % 4].clone()),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        ));
        commands.spawn((
            Puddle(i),
            AudioPlayer::new(sounds.splash.clone()),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        ));
        for (kind, src) in [
            (LayerKind::Whine, &sounds.whine),
            (LayerKind::Growl, &sounds.growl),
            (LayerKind::Tread, &sounds.tread),
        ] {
            commands.spawn((
                Layer { car: i, kind },
                AudioPlayer::new(src.clone()),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ));
        }
        for (surface, src) in SURFACES.iter().zip(&sounds.rolls) {
            commands.spawn((
                Layer {
                    car: i,
                    kind: LayerKind::Roll(*surface),
                },
                AudioPlayer::new(src.clone()),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ));
        }
    }
    commands.insert_resource(sounds);
}

/// Play the one-shots queued by the game.
pub fn play(commands: &mut Commands, sounds: &Sounds, events: Vec<Sfx>, master: f32) {
    for e in events {
        let (src, vol, speed) = match e {
            Sfx::Crash {
                strength,
                vol,
                pitch,
            } => (
                &sounds.crash,
                (0.05 + 0.06 * strength).min(0.2) * vol,
                (0.9 + 0.1 * strength.min(2.0)) * pitch,
            ),
            Sfx::Bump { strength, vol } => (
                &sounds.bump,
                (0.05 + 0.06 * strength).min(0.2) * vol,
                0.9 + 0.1 * strength.min(2.0),
            ),
            Sfx::Knock {
                strength,
                vol,
                pitch,
            } => (
                &sounds.knock,
                (0.12 + 0.05 * strength).min(0.25) * vol,
                (0.9 + 0.1 * strength.min(2.0)) * pitch,
            ),
            Sfx::Tap { vol } => (&sounds.tap, 0.12 * vol, 1.0),
            // Squared so a boost across the track is nearly inaudible.
            Sfx::Nitro { vol, pitch, loud } => (&sounds.nitro, 0.12 * vol * vol * loud, pitch),
            Sfx::Land { vol, pitch } => (&sounds.land, 0.7 * vol, pitch),
            // Squared like the nitro, so only nearby pops are heard.
            Sfx::Backfire {
                vol,
                variant,
                pitch,
            } => (&sounds.backfires[variant % BACKFIRES], 0.18 * vol * vol, pitch),
            Sfx::SplashIn { vol, pitch } => (&sounds.splash_in, 0.2 * vol, pitch),
            Sfx::SplashOut { vol, pitch } => (&sounds.splash_out, 0.1 * vol, pitch),
            Sfx::Beep { go } => {
                let src = if go { &sounds.go_beep } else { &sounds.beep };
                (src, 0.06, 1.0)
            }
        };
        let vol = vol * master;
        if vol > 0.01 {
            commands.spawn((
                AudioPlayer::new(src.clone()),
                PlaybackSettings::DESPAWN
                    .with_volume(Volume::Linear(vol))
                    .with_speed(speed),
            ));
        }
    }
}

/// Engine pitch and loudness follow each car's speed (nitro only adds the hiss, not engine pitch).
pub fn set_engine(sink: &mut AudioSink, speed_frac: f32, loudness: f32, load: f32) {
    // Five gears: the revs climb within a gear and drop at each change, so the note rises and
    // falls like a real engine instead of one steady glide.
    const GEARS: f32 = 5.0;
    let f = speed_frac.clamp(0.0, 1.5);
    let g = (f * GEARS).min(GEARS - 0.001);
    let revs = 0.4 + 0.6 * g.fract();
    let pitch = if f < 0.05 {
        0.75 + 1.5 * f
    } else {
        // Blend the gear's revs with the plain speed curve so top speed still sounds highest.
        0.55 + 0.55 * f.min(1.0) + 0.7 * revs + 0.3 * (f - 1.0).max(0.0)
    };
    // The note slides to each new pitch, so a gear change is a quick dip rather than a jump.
    let target = pitch.max(0.3);
    sink.set_speed(sink.speed() + (target - sink.speed()) * 0.3);
    // Easing off the throttle quietens the engine; hard on it opens it up.
    sink.set_volume(Volume::Linear(loudness * (0.65 + 0.35 * load.clamp(0.0, 1.0))));
}

/// An upgrade's loop: pitch climbs with the car's speed like the engine. `loudness` is the
/// engine's (0 when the car lacks the part); each layer sits at its own level under it.
pub fn set_layer(sink: &mut AudioSink, kind: LayerKind, speed_frac: f32, turn: f32, loudness: f32) {
    let f = speed_frac.clamp(0.0, 1.5);
    let (pitch, level) = match kind {
        // Kept well under the engine: a hint of the part, not a second engine. The whistle
        // rises with the revs (and is only fed while accelerating, see `Car::spool`).
        LayerKind::Whine => (0.7 + 0.8 * f, 0.07 * (0.3 + 0.7 * f.min(1.0))),
        LayerKind::Growl => (0.8 + 1.2 * f, 0.35 * (0.5 + 0.5 * f.min(1.0))),
        LayerKind::Tread => (0.5 + 1.0 * f, 0.25 * f.min(1.0)),
        // Louder and higher the faster the tyres turn.
        // Cornering (`turn`, 0..1) makes the tyres sing higher and louder as they scrub sideways.
        LayerKind::Roll(_) => (
            0.55 + 0.9 * f + 0.35 * turn,
            0.22 * f.min(1.0).powi(2) * (1.0 + 0.6 * turn),
        ),
    };
    let pitch = pitch.max(0.3);
    // Tyre pitch glides to its target, so a tap of the steering bends the note instead of jumping.
    let pitch = match kind {
        LayerKind::Roll(_) => sink.speed() + (pitch - sink.speed()) * 0.15,
        _ => pitch,
    };
    sink.set_speed(pitch);
    sink.set_volume(Volume::Linear(loudness * level));
}

pub fn set_splash(sink: &mut AudioSink, speed_frac: f32, loudness: f32) {
    sink.set_speed(0.8 + 0.5 * speed_frac.clamp(0.0, 1.5));
    sink.set_volume(Volume::Linear(loudness));
}

/// Scrape loudness follows how recently and hard cars have been rubbing; pitch rises with it.
pub fn set_scrape(sink: &mut AudioSink, level: f32, loudness: f32) {
    sink.set_speed(0.85 + 0.3 * level.clamp(0.0, 1.0));
    sink.set_volume(Volume::Linear(loudness));
}

/// Wall-scuff loudness follows how fast the car rubs along the barrier; pitch rises with speed.
pub fn set_wall_scrape(sink: &mut AudioSink, level: f32, loudness: f32) {
    sink.set_speed(0.8 + 0.4 * level.clamp(0.0, 1.0));
    sink.set_volume(Volume::Linear(loudness));
}

use bevy::audio::AudioSink;
