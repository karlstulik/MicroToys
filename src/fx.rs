use crate::car::{Car, MUD_STAIN};
use crate::gfx::{rng as rand, Color, GMesh};
use crate::track::{draw_poly, draw_poly_shaded, shoal, Liquid, PuddleView, Surface, Track};
use bevy::math::{vec2, vec3, Vec2, Vec3};
use std::collections::VecDeque;

/// A puff of dust drifting up from a wheel.
struct Puff {
    pos: Vec2,
    z: f32,
    vel: Vec2,
    vz: f32,
    life: f32,
    total: f32,
    size: f32,
    col: Color,
    /// How much the cloud swells as it ages (1 = doubles in size) and its peak opacity.
    grow: f32,
    alpha: f32,
}

/// A short piece of tyre track left on the road.
struct Mark {
    a: Vec2,
    b: Vec2,
    za: f32,
    zb: f32,
    col: Color,
    /// Seconds before it has faded away (wet tracks dry out; ordinary tracks last).
    life: f32,
    /// How soft the ground is (0 = hard tar, 1 = deep mud): softer ground gets a wider, denser
    /// rut with a feathered edge and a shadow.
    soft: f32,
    /// Colour of the material heaped up along the edges of the rut.
    heap: Color,
    /// Half-width of a hard-ground track (a smear of liquid off the tyres is wider).
    width: f32,
    /// How much of the track is left (1 = intact): cars driving over a track from before the race
    /// wear it away.
    wear: f32,
}

/// Soft material heaped up around a car that is ploughing through it (snow, sand, mud...).
struct Plough {
    pos: Vec2,
    angle: f32,
    /// Ground height under the car.
    z: f32,
    /// How deep the car has sunk (pixels).
    sink: f32,
    /// 0..1.3: how fast the car is ploughing.
    speed: f32,
    soft: f32,
    col: Color,
    /// Fluids (mud, slush, water) slop into a smooth wave instead of a lumpy drift.
    fluid: bool,
    /// 0..1: how deep in liquid mud the car is. Above about a third the mud rises right round
    /// it and, at the deepest spots, all but covers it.
    bury: f32,
}

/// A droplet thrown up from a puddle: flies on an arc, then lands as a ripple or a wet spot.
struct Drop {
    pos: Vec2,
    z: f32,
    vel: Vec2,
    vz: f32,
    size: f32,
    /// Water (rings and wet spots on landing) or a clod of mud/sand/dirt (lands as a small puff).
    clod: Option<Color>,
    /// Flung out of a muddy or murky pool: leaves a stain where it lands.
    stain: bool,
    /// Seconds since it was thrown (a clod cannot hit the car that threw it straight away).
    age: f32,
}

/// A ring spreading across the water.
struct Ripple {
    pos: Vec2,
    z: f32,
    age: f32,
    life: f32,
    speed: f32,
}

/// A dark wet spot where a splash landed on the road; it dries slowly.
struct Splat {
    pos: Vec2,
    z: f32,
    r: f32,
    life: f32,
    total: f32,
    col: Color,
}

/// A smear of mud or water on the face of a barrier where a coated car scraped along it.
struct WallSmear {
    /// Base of the smear on the barrier face, at road level.
    pos: Vec2,
    /// Unit vector along the barrier.
    tan: Vec2,
    z: f32,
    len: f32,
    height: f32,
    col: Color,
    life: f32,
    /// Random ragged-edge seed.
    seed: f32,
}

/// A strip of bare road where a wheel has pushed shallow liquid, snow or sand aside. The cover
/// flows back in over `total` seconds (quickly for fluid stuff, slowly for loose sand and snow).
struct Wake {
    a: Vec2,
    b: Vec2,
    za: f32,
    zb: f32,
    /// Half-width of the cleared strip.
    half: f32,
    /// Colour of the road showing through.
    col: Color,
    life: f32,
    total: f32,
}

/// A hot spark thrown back from a nitro flame.
struct Spark {
    pos: Vec2,
    z: f32,
    vel: Vec2,
    vz: f32,
    life: f32,
    col: Color,
}

const DROP_G: f32 = 340.0;
const MAX_DROPS: usize = 500;
const MAX_RIPPLES: usize = 90;
const MAX_SPLATS: usize = 500;
const MAX_WALL_SMEARS: usize = 400;
const MAX_WAKES: usize = 700;
const MAX_PUFFS: usize = 800;
/// Ordinary tyre tracks never time out: they are dropped by distance (see `Fx::mark_cap`).
const MARK_LIFE: f32 = 1.0e9;
/// Wet tracks fade out over the last few seconds of their life; the oldest tracks of the
/// distance limit fade over this share of it.
const MARK_FADE: f32 = 6.0;
/// Tracks fade gradually along the whole remembered stretch: only the newest share of it is fully
/// opaque, then each older segment gets a little fainter until it is dropped.
const MARK_FADE_SHARE: f32 = 0.85;
/// A new track segment is laid once a wheel has moved this far (keeps a minute of tracks cheap).
const MARK_STEP: f32 = 10.0;
const MAX_MARKS: usize = 24000;

/// How far (pixels of driving, per car) tyre tracks are remembered unless the graphics options say otherwise.
pub const DEFAULT_MARK_DIST: f32 = 12000.0;

/// Dust and tyre tracks.
pub struct Fx {
    /// Distance each car's tyre tracks stay on the road, in pixels (Options > Graphics).
    pub mark_dist: f32,
    /// How much spray, dust, splats and smears to keep (Options > Graphics > Effects): 1 all of
    /// it, down to a tenth. Scales the particle limits below, so fewer things are updated and drawn.
    pub detail: f32,
    /// Number of cars last updated (the track limit is shared between them).
    cars_seen: usize,
    puffs: Vec<Puff>,
    marks: VecDeque<Mark>,
    /// Tracks already on the road when the race starts (they never fade or get recycled).
    old: Vec<Mark>,
    /// Counts the times `old` was replaced, and the times cars wore it, so the scene redraws
    /// its mesh only then (see `old_revision`).
    old_laid: u32,
    old_worn: u32,
    /// Material piled around each car on soft ground, rebuilt every update.
    ploughs: Vec<Plough>,
    /// Running time, to animate the lumps.
    clock: f32,
    drops: Vec<Drop>,
    ripples: Vec<Ripple>,
    splats: VecDeque<Splat>,
    sparks: Vec<Spark>,
    /// How wet each car's tyres are (1 straight out of a puddle, drying to 0).
    wet: Vec<f32>,
    /// What liquid each car's tyres last picked up (what the wet tracks are made of).
    coat: Vec<Liquid>,
    /// Smears left on the barriers.
    smears: VecDeque<WallSmear>,
    /// The track's puddles, and how churned up (muddied) each one is right now (0 clear .. 1).
    /// Cars stir them up; they settle again within a few seconds.
    pools: Vec<PuddleView>,
    murk: Vec<f32>,
    /// 0..1: how muddy the ground around each puddle is (clear water there turns muddy fast).
    muddy: Vec<f32>,
    /// Strips of road laid bare where wheels shoved shallow cover aside.
    wakes: VecDeque<Wake>,
}

/// What lies on the road at a point: how deep it is (0 a film .. 1 deep), how fluid it is (1
/// flows straight back, 0 stays put) and the colour of the road showing beneath it.
struct Cover {
    depth: f32,
    fluid: f32,
    under: (f32, f32, f32),
}

/// The loose cover at `p`: a puddle, a patch of mud, or snow/sand lying over the road (which is
/// thicker in some places than others). None on bare dirt and tarmac.
fn cover_at(track: &Track, p: Vec2, surf: Surface) -> Option<Cover> {
    if let Some(l) = track.puddle_liquid(p) {
        let (fluid, under) = match l {
            Liquid::Clear => (0.9, 0.55),
            Liquid::Dirty => (0.7, 0.5),
            _ => (0.4, 0.45),
        };
        let c = heap_colour(surf);
        return Some(Cover {
            depth: track.puddle_depth(p),
            fluid,
            under: (c.0 * under, c.1 * under, c.2 * under),
        });
    }
    if track.in_mud(p) {
        return Some(Cover {
            depth: 1.0 - 0.85 * track.mud_firm(p),
            fluid: track.mud_liquidity(p),
            under: (0.36, 0.26, 0.17),
        });
    }
    // Snow and sand lie thick in places and thin in others (smooth noise over the map).
    let n = 0.5 + 0.5 * (p.x * 0.045 + 1.3).sin() * (p.y * 0.052).cos();
    let (base, fluid, under) = match surf {
        Surface::Snow => (0.95, 0.15, (0.40, 0.36, 0.32)),
        Surface::SnowDirt => (0.6, 0.2, (0.45, 0.33, 0.2)),
        Surface::Slush => (0.75, 0.7, (0.3, 0.25, 0.22)),
        Surface::Sand => (0.8, 0.1, (0.47, 0.37, 0.26)),
        _ => return None,
    };
    Some(Cover {
        depth: base * (0.3 + 0.7 * n),
        fluid,
        under,
    })
}

/// Seconds a fully churned-up puddle takes to clear again.
const MURK_SETTLE: f32 = 5.0;
/// The most a passing car can muddy a puddle (just a bit).
const MURK_MAX: f32 = 0.7;

/// Colour of grime from murky water on a car.
const DIRTY_STAIN: (f32, f32, f32) = (0.42, 0.33, 0.2);

/// Colour of the stain (and tyre smear) a liquid leaves: (r, g, b).
fn liquid_colour(l: Liquid) -> (f32, f32, f32) {
    match l {
        Liquid::Clear => (0.06, 0.1, 0.16), // dark damp patch
        Liquid::Dirty => (0.42, 0.32, 0.19),
        Liquid::Mud => (0.24, 0.16, 0.08),
        Liquid::Ice => (0.6, 0.75, 0.85),
    }
}

/// How long a liquid stays on tyres before it has dried or worn off (seconds).
fn drip_time(l: Liquid) -> f32 {
    match l {
        Liquid::Clear => 3.0,
        Liquid::Dirty => 5.5,
        Liquid::Mud => 8.0,
        Liquid::Ice => 1.0,
    }
}

fn dust_colour(s: Surface) -> Color {
    match s {
        Surface::Dirt => Color::from_rgba(196, 164, 118, 255),
        Surface::Sand => Color::from_rgba(228, 208, 152, 255),
        Surface::Mud => Color::from_rgba(112, 86, 60, 255),
        Surface::Asphalt => Color::from_rgba(178, 178, 184, 255),
        Surface::Snow | Surface::SnowDirt => Color::from_rgba(240, 244, 250, 255),
        Surface::Slush => Color::from_rgba(190, 184, 180, 255),
        Surface::Ice => Color::from_rgba(214, 232, 248, 255),
    }
}

/// 0..1: how dry (dusty) the ground is at `p`: dry sand and dirt throw big clouds, damp ground
/// and wet mud only heavy specks.
fn dryness(track: &Track, p: Vec2, surf: Surface) -> f32 {
    let mut d = match surf {
        Surface::Sand => 1.0,
        Surface::Dirt => 0.8,
        Surface::Snow => 0.55,
        Surface::SnowDirt => 0.5,
        Surface::Asphalt => 0.4,
        Surface::Ice => 0.2,
        Surface::Slush => 0.05,
        Surface::Mud => 0.05,
    };
    // Mud patches that are only a baked crust kick up dust; wet mud does not.
    if track.in_mud(p) {
        d = track.mud_firm(p) * 0.7;
    }
    if track.in_puddle(p) {
        d = 0.0;
    }
    d * (1.0 - 0.85 * track.wetness(p))
}

/// Cheap hash of a float to 0..1 (for the jagged outlines of flying clods).
fn h01(x: f32) -> f32 {
    (x.sin() * 43758.547).fract().abs()
}

/// How deeply tyres sink into a surface (0 = hard tar, 1 = deep mud).
fn softness(s: Surface) -> f32 {
    match s {
        Surface::Asphalt => 0.0,
        Surface::Ice => 0.05,
        Surface::Dirt => 0.35,
        Surface::SnowDirt => 0.5,
        Surface::Snow => 0.65,
        Surface::Sand => 0.75,
        Surface::Slush => 0.85,
        Surface::Mud => 1.0,
    }
}

/// How far a car settles into a surface (pixels).
fn sink_depth(s: Surface) -> f32 {
    match s {
        Surface::Snow => 3.5,
        Surface::Mud => 2.8,
        Surface::Slush => 2.5,
        Surface::Sand => 0.8,
        Surface::SnowDirt => 1.4,
        Surface::Dirt => 0.0,
        Surface::Asphalt | Surface::Ice => 0.0,
    }
}

/// Colour of the material that is heaped up beside a rut or ahead of a car.
fn heap_colour(s: Surface) -> (f32, f32, f32) {
    let c = match s {
        Surface::Dirt => (150, 114, 80),
        Surface::Sand => (226, 202, 144),
        Surface::Mud => (92, 66, 44),
        Surface::Snow | Surface::SnowDirt => (238, 243, 250),
        Surface::Slush => (176, 170, 166),
        Surface::Ice => (200, 224, 244),
        Surface::Asphalt => (60, 60, 64),
    };
    (c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0)
}

/// Direction the light comes from, on the ground plane (matches the car shading in `car.rs`).
const SUN_XY: Vec2 = Vec2::new(-0.63, -0.78);

fn track_colour(s: Surface, alpha: f32) -> Color {
    let (r, g, b) = match s {
        Surface::Dirt => (88, 58, 32),
        Surface::Sand => (150, 120, 72),
        Surface::Mud => (40, 27, 18),
        Surface::Asphalt => (20, 20, 24),
        Surface::Snow | Surface::SnowDirt => (150, 165, 190),
        Surface::Slush => (90, 82, 76),
        Surface::Ice => (120, 150, 180),
    };
    Color::from_rgba(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

impl Fx {
    /// How many track segments to keep for `cars` cars (see `mark_dist`).
    fn mark_cap(&self, cars: usize) -> usize {
        ((self.mark_dist / MARK_STEP * 2.0) as usize * cars.max(1)).min(MAX_MARKS)
    }

    /// A particle limit scaled by the effects level (never below 1).
    fn cap(&self, max: usize) -> usize {
        ((max as f32 * self.detail) as usize).max(1)
    }

    pub fn new() -> Self {
        Fx {
            mark_dist: DEFAULT_MARK_DIST,
            detail: 1.0,
            cars_seen: 4,
            puffs: vec![],
            marks: VecDeque::new(),
            old: vec![],
            old_laid: 0,
            old_worn: 0,
            ploughs: vec![],
            clock: 0.0,
            drops: vec![],
            ripples: vec![],
            splats: VecDeque::new(),
            sparks: vec![],
            wet: vec![],
            coat: vec![],
            smears: VecDeque::new(),
            pools: vec![],
            murk: vec![],
            muddy: vec![],
            wakes: VecDeque::new(),
        }
    }

    /// Lay the tracks of earlier traffic along loose parts of the road before a race starts.
    /// `laps` is how many laps were driven: 0 is a clean road (no tracks at all), 1 is one lap's
    /// racing line, and each lap after adds another driver's line (crossing and wandering about,
    /// each present for part of the lap). More laps wear the road further, up to the maximum.
    pub fn lay_old_tracks(&mut self, track: &Track, laps: usize) {
        self.old.clear();
        self.old_laid = self.old_laid.wrapping_add(1);
        if laps == 0 {
            return;
        }
        let messy = (laps.min(crate::track::spec::MAX_TYRE_LAPS) as f32)
            / crate::track::spec::MAX_TYRE_LAPS as f32;
        let samples = track.road_samples();
        let n = samples.len();
        if n < 8 {
            return;
        }
        let lines = laps
            .min(crate::track::spec::MAX_TYRE_LAPS)
            .saturating_sub(1) as u32;
        let pc = |v: f32| v / 100.0;
        for k in 0..=lines {
            let racing = k == 0;
            if racing && !crate::tuning::on(crate::tuning::gen_rule_track_racing()) {
                continue;
            }
            let r = |_: u32| rand::gen_range(0.0, 1.0);
            // This driver's line: where on the road, how it weaves, and how much of the lap it is
            // laid down for (messier roads have longer, denser stretches of every line).
            let (off, wander_amp) = (
                r(0) * 2.0 - 1.0,
                crate::tuning::gen_track_wander_min() + (crate::tuning::gen_track_wander_max() - crate::tuning::gen_track_wander_min()) * r(1),
            );
            let (wave, phase) = (0.06 + 0.12 * r(2), std::f32::consts::TAU * r(3));
            let (fade_f, fade_p) = (0.02 + 0.05 * r(4), std::f32::consts::TAU * r(5));
            let weight = if racing {
                pc(crate::tuning::gen_track_racing_base()) + pc(crate::tuning::gen_track_racing_busy()) * messy
            } else {
                pc(crate::tuning::gen_track_other_min())
                    + pc(crate::tuning::gen_track_other_max() - crate::tuning::gen_track_other_min()) * r(6)
            };
            let sep = crate::tuning::gen_track_sep() * (0.9 + 0.25 * r(7));
            let cutoff = pc(crate::tuning::gen_track_cut_base()) - pc(crate::tuning::gen_track_cut_busy()) * messy;
            for i in 0..n {
                let j = (i + 1) % n;
                let present = |s: usize| -> f32 {
                    if racing {
                        1.0
                    } else {
                        let fade = 0.5 + 0.5 * (s as f32 * fade_f + fade_p).sin();
                        ((fade - cutoff) / 0.3).clamp(0.0, 1.0)
                    }
                };
                let w = weight * present(i);
                let surf = samples[i].surface;
                if w < 0.08 || (surf.is_paved() && !crate::tuning::on(crate::tuning::gen_rule_track_tarmac())) {
                    continue;
                }
                let line = |s: usize| {
                    let sm = &samples[s % n];
                    let base = if racing {
                        sm.line
                    } else {
                        off * 0.7 * sm.hw
                            + (s as f32 * wave + phase).sin() * wander_amp
                            + 0.3 * sm.line
                    };
                    (sm, base)
                };
                let ((si, bi), (sj, bj)) = (line(i), line(j));
                for sign in [-1.0f32, 1.0] {
                    let a = si.pos + si.nrm * (bi + sign * sep);
                    let b = sj.pos + sj.nrm * (bj + sign * sep);
                    if (track.in_puddle(a) && !crate::tuning::on(crate::tuning::gen_rule_track_puddles()))
                        || (track.on_ramp(a, i) && !crate::tuning::on(crate::tuning::gen_rule_track_ramps()))
                    {
                        continue;
                    }
                    let soft = softness(surf);
                    let alpha = ((0.22 + 0.35 * w + 0.3 * soft) * (0.5 + 0.6 * w) * pc(crate::tuning::gen_track_opacity())).min(0.9);
                    let c = heap_colour(surf);
                    self.old.push(Mark {
                        a,
                        b,
                        // Follow lumps and mud bowls on the road, not just the flat ribbon.
                        za: track.height_on(a, i) + 0.7,
                        zb: track.height_on(b, j) + 0.7,
                        col: track_colour(surf, alpha),
                        life: 1.0e9,
                        soft,
                        heap: Color::new(c.0, c.1, c.2, 1.0),
                        width: crate::tuning::gen_track_width(),
                        wear: 1.0,
                    });
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.puffs.clear();
        self.marks.clear();
        self.old.clear();
        self.old_laid = self.old_laid.wrapping_add(1);
        self.ploughs.clear();
        self.drops.clear();
        self.ripples.clear();
        self.splats.clear();
        self.sparks.clear();
        self.wet.clear();
        self.coat.clear();
        self.smears.clear();
        self.pools.clear();
        self.murk.clear();
        self.muddy.clear();
        self.wakes.clear();
    }

    fn ripple(&mut self, pos: Vec2, z: f32, speed: f32) {
        if self.ripples.len() >= self.cap(MAX_RIPPLES) {
            self.ripples.remove(0);
        }
        self.ripples.push(Ripple {
            pos,
            z,
            age: 0.0,
            life: rand::gen_range(0.7, 1.1),
            speed,
        });
    }

    fn splat(&mut self, pos: Vec2, z: f32, r: f32, col: Color) {
        if self.splats.len() >= self.cap(MAX_SPLATS) {
            self.splats.pop_front();
        }
        let total = rand::gen_range(5.0, 9.0);
        self.splats.push_back(Splat {
            pos,
            z,
            r,
            life: total,
            total,
            col,
        });
    }

    /// Throw `count` droplets out low across the water from `pos`, mainly along `base`.
    fn spray(&mut self, pos: Vec2, z: f32, base: Vec2, count: usize, power: f32) {
        for _ in 0..count {
            if self.drops.len() >= self.cap(MAX_DROPS) {
                self.drops.remove(0);
            }
            let a = rand::gen_range(0.0, std::f32::consts::TAU);
            let vel = base + vec2(a.cos(), a.sin()) * rand::gen_range(3.0, 12.0) * power;
            self.drops.push(Drop {
                pos,
                z,
                vel,
                vz: rand::gen_range(8.0, 20.0) * power,
                size: rand::gen_range(1.1, 2.0),
                clod: None,
                stain: false,
                age: 0.0,
            });
        }
    }

    /// Fling one particle (water if `clod` is None) with an explicit upward speed.
    fn fling(&mut self, pos: Vec2, z: f32, vel: Vec2, vz: f32, size: f32, clod: Option<Color>) {
        if self.drops.len() >= self.cap(MAX_DROPS) {
            self.drops.remove(0);
        }
        self.drops.push(Drop {
            pos,
            z,
            vel,
            vz,
            size,
            clod,
            stain: false,
            age: 0.0,
        });
    }

    fn puff(&mut self, pos: Vec2, z: f32, vel: Vec2, col: Color, size: f32) {
        let total = rand::gen_range(0.5, 1.0);
        let vz = rand::gen_range(12.0, 40.0);
        self.cloud(pos, z, vel, vz, col, size, total, 1.6, 0.5);
    }

    /// A cloud of dust: it rises at `vz`, swells by `grow` and lives `total` seconds, at most
    /// `alpha` opaque.
    #[allow(clippy::too_many_arguments)]
    fn cloud(
        &mut self,
        pos: Vec2,
        z: f32,
        vel: Vec2,
        vz: f32,
        col: Color,
        size: f32,
        total: f32,
        grow: f32,
        alpha: f32,
    ) {
        if self.puffs.len() >= self.cap(MAX_PUFFS) {
            self.puffs.remove(0);
        }
        self.puffs.push(Puff {
            pos,
            z,
            vel,
            vz,
            life: total,
            total,
            size,
            col,
            grow,
            alpha,
        });
    }

    /// A burst of dust where cars bump or land.
    pub fn burst(&mut self, pos: Vec2, z: f32, strength: f32, col: Color) {
        let count = (strength / 8.0).clamp(4.0, 16.0) as usize;
        for _ in 0..count {
            let a = rand::gen_range(0.0, std::f32::consts::TAU);
            let v = vec2(a.cos(), a.sin()) * rand::gen_range(20.0, 60.0);
            self.puff(pos, z, v, col, rand::gen_range(3.0, 6.0));
        }
    }

    /// Advance the dust, and let every car leave tracks and kick up dust from its rear wheels.
    pub fn update(&mut self, dt: f32, cars: &mut [Car], track: &Track) {
        self.clock += dt;
        self.ploughs.clear();
        // Tracks are remembered by distance: each car's last `mark_dist` pixels of driving
        // (two wheels, one segment per MARK_STEP), shared out of one queue; the oldest go first.
        self.cars_seen = cars.len();
        // Tracks from before the race wear away under the cars: a few passes rub one out.
        if !self.old.is_empty() {
            const WEAR_REACH: f32 = 26.0;
            const WEAR_DIST: f32 = 160.0; // pixels driven nearby to wear a segment out
            for c in cars.iter() {
                let rub = c.speed.abs() * dt / WEAR_DIST;
                if rub <= 0.0 {
                    continue;
                }
                for m in self.old.iter_mut() {
                    let mid = (m.a + m.b) * 0.5;
                    if (mid - c.pos).length_squared() < WEAR_REACH * WEAR_REACH {
                        m.wear -= rub;
                        self.old_worn = self.old_worn.wrapping_add(1);
                    }
                }
            }
            self.old.retain(|m| m.wear > 0.0);
        }
        let mark_cap = self.mark_cap(cars.len());
        while self.marks.len() > mark_cap {
            self.marks.pop_front();
        }
        for p in &mut self.puffs {
            p.life -= dt;
            p.pos += p.vel * dt;
            p.vel *= 1.0 - 2.0 * dt;
            p.z += p.vz * dt;
            p.vz *= 1.0 - 1.5 * dt;
        }
        self.puffs.retain(|p| p.life > 0.0);

        for p in &mut self.sparks {
            p.life -= dt;
            p.pos += p.vel * dt;
            p.z += p.vz * dt;
            p.vz -= 120.0 * dt;
        }
        self.sparks.retain(|p| p.life > 0.0);

        // Wet tracks and splats dry out.
        for m in self.marks.iter_mut() {
            m.life -= dt;
        }
        self.marks.retain(|m| m.life > 0.0);
        for s in self.splats.iter_mut() {
            s.life -= dt;
        }
        self.splats.retain(|s| s.life > 0.0);
        for w in self.smears.iter_mut() {
            w.life -= dt;
        }
        self.smears.retain(|w| w.life > 0.0);
        for w in self.wakes.iter_mut() {
            w.life -= dt;
        }
        self.wakes.retain(|w| w.life > 0.0);
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.life);

        // Droplets fly on an arc and, where they land, either ripple the puddle or wet the road.
        let mut landed: Vec<(Vec2, f32, Option<f32>, Option<Color>, bool)> = vec![];
        for d in &mut self.drops {
            d.age += dt;
            d.pos += d.vel * dt;
            d.vel *= 1.0 - 0.8 * dt;
            d.vz -= DROP_G * dt;
            d.z += d.vz * dt;
        }
        // Flung mud and murk also splatters whatever it hits on the way: cars (the thrower
        // included, once it is clear of the wheels) and the barriers.
        let mut car_hits: Vec<(usize, Color)> = vec![];
        let mut wall_hits: Vec<(Vec2, Vec2, f32, Color)> = vec![];
        self.drops.retain(|d| {
            if d.stain {
                if let Some(col) = d.clod {
                    if let Some(ci) = cars.iter().position(|c| {
                        !c.air
                            && c.pos.distance(d.pos) < 10.0
                            && (d.z - c.z).abs() < 9.0
                            && d.age > 0.12
                    }) {
                        car_hits.push((ci, col));
                        return false;
                    }
                    if let Some((face, out, rz)) = track.wall_at(d.pos) {
                        if d.z < rz + 9.0 {
                            let z = d.z.clamp(rz + 0.5, rz + 4.5) - 0.6;
                            wall_hits.push((face, out, z, col));
                            return false;
                        }
                    }
                }
            }
            let ground = track
                .puddle_z(d.pos)
                .unwrap_or_else(|| track.height_at(d.pos));
            if d.z <= ground + 0.5 && d.vz < 0.0 {
                landed.push((d.pos, ground, track.puddle_z(d.pos), d.clod, d.stain));
                false
            } else {
                true
            }
        });
        for (ci, col) in car_hits {
            let car = &mut cars[ci];
            car.dirt = (car.dirt + 0.012).min(1.0);
            car.stain = (col.r * 1.15, col.g * 1.15, col.b * 1.15);
            let z = car.z + 3.0;
            self.puff(car.pos, z, vec2(0.0, 0.0), col, rand::gen_range(1.5, 2.6));
        }
        for (face, out, z, col) in wall_hits {
            let tan = vec2(-out.y, out.x);
            if self.smears.len() >= self.cap(MAX_WALL_SMEARS) {
                self.smears.pop_front();
            }
            self.smears.push_back(WallSmear {
                pos: face + tan * rand::gen_range(-2.0, 2.0),
                tan,
                z,
                len: rand::gen_range(2.5, 6.5),
                height: rand::gen_range(1.2, 3.2),
                col: Color::new(col.r * 0.8, col.g * 0.8, col.b * 0.8, 0.75),
                life: 60.0,
                seed: rand::gen_range(0.0, 1.0),
            });
        }
        for (pos, z, in_water, clod, stain) in landed {
            if let Some(col) = clod {
                if in_water.is_none() {
                    self.puff(pos, z + 0.5, vec2(0.0, 0.0), col, rand::gen_range(1.2, 2.2));
                    // A clod of mud or murk flung out of a pool leaves a stain on the road.
                    if stain {
                        let c = Color::new(col.r * 0.8, col.g * 0.8, col.b * 0.8, 1.0);
                        self.splat(pos, z + 0.5, rand::gen_range(1.4, 3.4), c);
                    }
                }
            } else if in_water.is_some() {
                if rand::gen_range(0.0, 1.0) < 0.5 {
                    self.ripple(pos, z, rand::gen_range(14.0, 24.0));
                }
            } else if track.on_track(pos) && track.wetness(pos) > 0.05 {
                self.splat(
                    pos,
                    z + 0.5,
                    rand::gen_range(1.4, 3.0),
                    Color::new(0.06, 0.09, 0.14, 1.0),
                );
            }
        }

        // Puddles: cars stir up the mud, and the water settles clear again.
        let views = track.puddle_views();
        if self.pools.len() != views.len()
            || self.pools.first().map(|p| p.c) != views.first().map(|p| p.c)
        {
            self.murk = vec![0.0; views.len()];
            // A puddle in a muddy section (mud road, or beside a mud patch) churns up much
            // browner, and stays that way longer.
            self.muddy = views
                .iter()
                .map(|v| {
                    let ground: f32 = match track.surface_at(v.c) {
                        Surface::Mud => 1.0,
                        Surface::Slush => 0.6,
                        Surface::Dirt | Surface::SnowDirt => 0.25,
                        _ => 0.0,
                    };
                    ground.max(track.mud_near(v.c))
                })
                .collect();
            self.pools = views;
        }
        for (m, &env) in self.murk.iter_mut().zip(&self.muddy) {
            *m = (*m - dt / (MURK_SETTLE * (1.0 + 1.5 * env))).max(0.0);
        }
        for car in cars.iter() {
            if car.air || car.speed.abs() < 20.0 {
                continue;
            }
            if let Some(pi) = track.puddle_index(car.pos) {
                let churn =
                    (car.speed.abs() / 230.0).min(1.3) * (0.4 + 0.6 * track.puddle_depth(car.pos));
                // (rises faster than it settles, so a pass leaves it visibly muddy for a while)
                let env = self.muddy[pi];
                // Mud on the car washes into the water too.
                let carried = 1.0 + 1.5 * car.dirt;
                let cap = MURK_MAX + (1.0 - MURK_MAX) * env;
                self.murk[pi] = (self.murk[pi]
                    + (1.0 / MURK_SETTLE + 1.2) * (1.0 + 2.5 * env) * carried * churn * dt)
                    .min(cap);
            }
        }

        if self.wet.len() < cars.len() {
            self.wet.resize(cars.len(), 0.0);
            self.coat.resize(cars.len(), Liquid::Clear);
        }
        // Dirt: mud and dirt cake onto a car gradually, puddles wash some off, and a car close
        // behind another one on loose mud or dirt catches what it flings back.
        let mut dirt_gain = vec![0.0f32; cars.len()];
        let mut stain_to: Vec<Option<(f32, f32, f32)>> = vec![None; cars.len()];
        for (i, car) in cars.iter().enumerate() {
            if car.air {
                continue;
            }
            let surf = track.surface_at(car.pos);
            let speed = (car.speed.abs() / 230.0).min(1.3);
            dirt_gain[i] += match surf {
                Surface::Mud => 0.22,
                Surface::Dirt => 0.06,
                _ => 0.0,
            } * speed;
            // Clear water washes the car; murky water and liquid mud stain it. A shallow film
            // (or the thin rim of a pool) does little, a deep pool a lot.
            let depth = track.puddle_depth(car.pos);
            let reach = 0.25 + 0.75 * depth;
            match track.puddle_liquid(car.pos) {
                Some(Liquid::Clear) => {
                    // (a puddle that has just been churned up washes less)
                    let murk = track.puddle_index(car.pos).map_or(0.0, |k| self.murk[k]);
                    dirt_gain[i] -=
                        0.6 * reach * speed.max(0.4) * (1.0 - murk / MURK_MAX).max(0.0_f32);
                    // Once it has turned properly muddy it stains the car instead.
                    if murk > 0.6 {
                        dirt_gain[i] += 0.5 * reach * speed.max(0.4) * (murk - 0.6);
                        stain_to[i] = Some(DIRTY_STAIN);
                    }
                }
                Some(Liquid::Dirty) => {
                    // Muddy water only dirties a car up to a point.
                    if car.dirt < 0.6 {
                        dirt_gain[i] += 0.3 * reach * speed.max(0.4);
                        stain_to[i] = Some(DIRTY_STAIN);
                    }
                }
                Some(Liquid::Mud) => {
                    dirt_gain[i] += 0.55 * reach * speed.max(0.4);
                    stain_to[i] = Some(MUD_STAIN);
                }
                _ => {}
            }
            // Soupy mud patches slop over the car far more than stodgy ones.
            if track.in_mud(car.pos) {
                dirt_gain[i] += 0.3 * track.mud_liquidity(car.pos) * speed;
                stain_to[i] = Some(MUD_STAIN);
            }
            // Spray from a car ahead.
            for (j, lead) in cars.iter().enumerate() {
                if i == j || lead.air || lead.speed < 60.0 || track.in_puddle(lead.pos) {
                    continue;
                }
                let flung = match track.surface_at(lead.pos) {
                    Surface::Mud => 0.28,
                    Surface::Dirt => 0.08,
                    _ => continue,
                };
                let lf = vec2(lead.angle.cos(), lead.angle.sin());
                let rel = car.pos - lead.pos;
                let behind = -rel.dot(lf);
                let across = rel.dot(vec2(-lf.y, lf.x)).abs();
                if (8.0..70.0).contains(&behind) && across < 16.0 {
                    dirt_gain[i] += flung * (1.0 - behind / 70.0) * (lead.speed / 230.0).min(1.3);
                }
            }
        }
        for ((car, g), st) in cars.iter_mut().zip(dirt_gain).zip(stain_to) {
            car.dirt = (car.dirt + g * dt).clamp(0.0, 1.0);
            if let Some(st) = st {
                car.stain = st;
            }
        }

        for (ci, car) in cars.iter_mut().enumerate() {
            let fwd = vec2(car.angle.cos(), car.angle.sin());
            let side = vec2(-fwd.y, fwd.x);
            let surf = track.surface_at(car.pos);
            let loose = !surf.is_paved();
            let in_mud = track.in_mud(car.pos);
            let mud_pool = track.puddle_liquid(car.pos) == Some(Liquid::Mud);

            // Soft ground: the car settles into it, and heaps the material up around itself.
            {
                let mud_patch = track.in_mud(car.pos);
                let (kind, mut depth) = if mud_patch {
                    // (hard-baked or very shallow mud hardly lets the car sink)
                    (
                        Surface::Mud,
                        sink_depth(Surface::Mud)
                            * (1.0 - 0.9 * track.mud_firm(car.pos))
                            * (1.0 + 0.6 * track.mud_liquidity(car.pos)),
                    )
                } else {
                    (surf, sink_depth(surf))
                };
                // On a dirt lump the ground is firm: hardly any sinking (mud bowls are the opposite).
                let on_hump = (track.lump_height(car.pos) / 6.0).clamp(0.0, 1.0);
                depth *= 1.0 - 0.9 * on_hump;
                if track.in_puddle(car.pos) {
                    // Wading: the car settles until its wheels are under the liquid's surface.
                    let lift = track
                        .puddle_liquid(car.pos)
                        .map_or(0.0, |l| l.lift() * track.puddle_depth(car.pos));
                    depth = depth
                        .max(2.0 * track.puddle_depth(car.pos))
                        .max(0.85 * lift);
                }
                let speed = (car.speed.abs() / 230.0).min(1.3);
                // (A suspension upgrade helps a little; sinking is deepest when nearly stopped
                // and the tyres churn, but the heap is biggest at speed.)
                let target = if car.air { 0.0 } else { depth };
                car.wallow += (target - car.wallow) * (1.0 - (-6.0 * dt).exp());
                if !car.air && depth > 0.5 {
                    let water = track.in_puddle(car.pos) && !mud_patch;
                    // How deep in mud: the middle of a soupy patch (surging up and down as it
                    // slops about, so the car is only buried at some points) or a mud pool.
                    let surge = 0.55
                        + 0.45 * (self.clock * 1.1 + car.pos.x * 0.045 + car.pos.y * 0.06).sin();
                    let bury = if mud_patch {
                        ((1.0 - track.mud_firm(car.pos))
                            * (0.25 + 0.75 * track.mud_liquidity(car.pos))
                            * (0.5 + 0.8 * surge)
                            * (1.0 - on_hump))
                            .clamp(0.0, 1.0)
                    } else if track.puddle_liquid(car.pos) == Some(Liquid::Mud) {
                        (track.puddle_depth(car.pos) * (0.6 + 0.6 * surge)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    self.ploughs.push(Plough {
                        bury,
                        pos: car.pos,
                        angle: car.angle,
                        z: track.height_near(car.pos, car.seg),
                        sink: car.wallow,
                        speed,
                        soft: softness(kind),
                        col: {
                            let c = heap_colour(kind);
                            Color::new(c.0, c.1, c.2, 1.0)
                        },
                        fluid: water
                            || matches!(kind, Surface::Mud | Surface::Slush)
                            || track.mud_liquidity(car.pos) > 0.5,
                    });
                }
            }
            let wheels = [
                car.pos - fwd * 9.0 - side * 8.4,
                car.pos - fwd * 9.0 + side * 8.4,
            ];
            // Stuff is flung from the back of the car, behind the rear wheels.
            let rear = [
                car.pos - fwd * 15.0 - side * 7.0,
                car.pos - fwd * 15.0 + side * 7.0,
            ];

            let water = track.puddle_z(car.pos);
            if car.landed {
                car.landed = false;
                if let Some(z) = water {
                    // Landing in a puddle: a big splash and rings spreading out.
                    for _ in 0..14 {
                        let a = rand::gen_range(0.0, std::f32::consts::TAU);
                        self.spray(
                            car.pos,
                            z + 0.5,
                            vec2(a.cos(), a.sin()) * rand::gen_range(35.0, 60.0),
                            1,
                            1.3,
                        );
                    }
                    for _ in 0..3 {
                        self.ripple(
                            car.pos + vec2(rand::gen_range(-6.0, 6.0), rand::gen_range(-6.0, 6.0)),
                            z,
                            rand::gen_range(30.0, 50.0),
                        );
                    }
                    self.wet[ci] = 0.3 + 0.7 * track.puddle_depth(car.pos);
                } else {
                    self.burst(
                        car.pos,
                        track.height_near(car.pos, car.seg),
                        90.0,
                        dust_colour(surf),
                    );
                }
            }
            // Tyres pick up whatever they drive through (mud, murky or clear water) and carry it
            // out onto the road, where it smears and slowly wears off. A shallow film coats them
            // lightly, a deep pool or soupy mud soaks them.
            let liq = track.mud_liquidity(car.pos);
            let picked = if let Some(l) = track.puddle_liquid(car.pos) {
                Some((l, 0.3 + 0.7 * track.puddle_depth(car.pos)))
            } else if track.in_mud(car.pos) {
                Some((
                    Liquid::Mud,
                    (0.45 + 0.55 * liq) * (1.0 - 0.7 * track.mud_firm(car.pos)),
                ))
            } else {
                None
            };
            if let Some((l, amount)) = picked {
                if self.coat[ci] != l || amount > self.wet[ci] {
                    self.coat[ci] = l;
                }
                self.wet[ci] = self.wet[ci].max(amount);
            } else {
                let dry = drip_time(self.coat[ci]);
                self.wet[ci] = (self.wet[ci] - dt / dry).max(track.wetness(car.pos) * 0.6);
            }
            let wet = self.wet[ci];
            let coat = self.coat[ci];

            // Scraping a barrier with liquid-coated tyres, or a mud-caked body, smears the barrier.
            if car.wall_hit > 0.5 && !car.air {
                let from = if wet > 0.1 && coat != Liquid::Ice {
                    let (r, g, b) = liquid_colour(coat);
                    let a = if coat == Liquid::Clear {
                        0.4 * wet
                    } else {
                        0.35 + 0.5 * wet
                    };
                    Some((
                        Color::new(r, g, b, a),
                        if coat == Liquid::Clear { 14.0 } else { 60.0 },
                    ))
                } else if car.dirt > 0.15 {
                    let (r, g, b) = car.stain;
                    Some((Color::new(r, g, b, 0.3 + 0.5 * car.dirt), 60.0))
                } else {
                    None
                };
                if let (Some((col, life)), Some(seg)) = (from, car.seg) {
                    let n = 30.0 * (car.speed.abs() / 230.0).min(1.3) * dt;
                    let count =
                        n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
                    for _ in 0..count {
                        let (face, out, z) = track.wall_face(car.pos, seg);
                        let tan = vec2(-out.y, out.x);
                        if self.smears.len() >= self.cap(MAX_WALL_SMEARS) {
                            self.smears.pop_front();
                        }
                        self.smears.push_back(WallSmear {
                            pos: face + tan * rand::gen_range(-7.0, 7.0),
                            tan,
                            z,
                            len: rand::gen_range(4.0, 11.0),
                            height: rand::gen_range(1.8, 5.2),
                            col,
                            life,
                            seed: rand::gen_range(0.0, 1.0),
                        });
                    }
                }
            }

            // Nitro: fire and sparks streaming back from the exhaust (blue-white with Boost upgrades).
            if car.boosting {
                let hot = car.mods.boost / 5.0;
                let n = 90.0 * dt;
                let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
                let base = car.pos - fwd * 14.0;
                // car.z is already an absolute height (ground included); don't add the ground again.
                let z0 = car.z.max(track.height_near(car.pos, car.seg))
                    + 4.0
                    + car.look.ride_height();
                for _ in 0..count {
                    let v = -fwd * (car.speed * 0.4 + rand::gen_range(80.0, 170.0))
                        + side * rand::gen_range(-30.0, 30.0);
                    let g = rand::gen_range(0.45, 1.0);
                    let col = Color::new(
                        1.0 - 0.6 * hot * g,
                        g * (0.8 + 0.2 * hot),
                        0.15 + 0.85 * hot + 0.4 * g * (1.0 - hot),
                        1.0,
                    );
                    if self.sparks.len() < 400 {
                        self.sparks.push(Spark {
                            pos: base,
                            z: z0 + rand::gen_range(-2.0, 2.0),
                            vel: v,
                            vz: rand::gen_range(-10.0, 30.0),
                            life: rand::gen_range(0.15, 0.4),
                            col,
                        });
                    }
                }
                // A puff of heat haze/smoke behind the flame.
                if rand::gen_range(0.0, 1.0) < 0.5 {
                    self.puff(
                        base - fwd * 8.0,
                        z0,
                        -fwd * car.speed * 0.2,
                        Color::new(1.0, 0.7 - 0.3 * hot, 0.3 + 0.7 * hot, 1.0),
                        rand::gen_range(2.5, 4.0),
                    );
                }
            }
            if car.air || car.speed < 25.0 {
                car.trail = None;
                continue;
            }

            // How hard the tyres are working: sliding round corners, or pulling away.
            let slide = (car.steer.abs() * car.speed / 200.0).clamp(0.0, 1.0).max(car.drift);
            let boost = if car.boosting { 0.5 } else { 0.0 };
            let off_road = if track.on_track(car.pos) { 0.0 } else { 0.4 };
            let work = (slide + boost + off_road).min(1.0);

            // Tyre tracks.
            // (The anchor only moves once the wheels have gone MARK_STEP, so segments stay long.)
            let mut moved = true;
            if let Some(prev) = car.trail.filter(|p| p[0].distance(wheels[0]) >= MARK_STEP) {
                let soft = softness(surf);
                // Soft ground takes a denser print even when the tyres aren't working hard.
                let alpha = if loose {
                    (0.22 + 0.4 * work + 0.3 * soft).min(0.95)
                } else {
                    0.6 * work
                };
                for k in 0..2 {
                    let (a, b) = (prev[k], wheels[k]);
                    // Shallow cover is shoved aside under the wheel, baring the road beneath.
                    // How much goes depends on how deep it is; how fast it flows back on how
                    // fluid it is.
                    if a.distance(b) >= 0.5 && a.distance(b) <= 30.0 {
                        if let Some(cv) = cover_at(track, b, surf) {
                            let clear = ((0.85 - cv.depth) / 0.5).clamp(0.0, 1.0);
                            if clear > 0.05 {
                                let total = 0.5 + 2.5 * (1.0 - cv.fluid);
                                if self.wakes.len() >= self.cap(MAX_WAKES) {
                                    self.wakes.pop_front();
                                }
                                self.wakes.push_back(Wake {
                                    a,
                                    b,
                                    // (over the water's surface in a puddle, so the path shows)
                                    za: track.puddle_z(a).map_or_else(
                                        || track.height_near(a, car.seg) + 0.45,
                                        |z| z + 0.4,
                                    ),
                                    zb: track.puddle_z(b).map_or_else(
                                        || track.height_near(b, car.seg) + 0.45,
                                        |z| z + 0.4,
                                    ),
                                    half: 1.6 + 2.2 * clear * (0.6 + 0.4 * cv.fluid),
                                    col: Color::new(
                                        cv.under.0,
                                        cv.under.1,
                                        cv.under.2,
                                        0.9 * clear,
                                    ),
                                    life: total,
                                    total,
                                });
                                // The cover thrown out sideways from the wheel, further the
                                // faster it flows.
                                if surf != Surface::Dirt && rand::gen_range(0.0, 1.0) < clear {
                                    let out = if k == 0 { -side } else { side };
                                    let c = dust_colour(surf);
                                    let v = out * rand::gen_range(20.0, 40.0 + 60.0 * cv.fluid);
                                    self.puff(
                                        b,
                                        track.height_near(b, car.seg) + 1.0,
                                        v,
                                        c,
                                        rand::gen_range(1.4, 2.6),
                                    );
                                }
                            }
                        }
                    }
                    if a.distance(b) < 0.5 || a.distance(b) > 30.0 || track.in_puddle(b) {
                        continue; // (water hides marks; the wake ripples show there instead)
                    }
                    // Tyres coated in liquid smear it across the road (mud brown, murky tan, or a
                    // dark damp stain for clear water), fading as the coat wears off; otherwise
                    // the usual marks.
                    let (col, life, width) = if wet > 0.05 && coat != Liquid::Ice {
                        let (r, g, b) = liquid_colour(coat);
                        let a = match coat {
                            Liquid::Clear => 0.25 + 0.4 * wet,
                            _ => 0.2 + 0.7 * wet,
                        };
                        (
                            Color::new(r, g, b, a.max(alpha.min(0.6)).min(0.95)),
                            if coat == Liquid::Clear {
                                30.0
                            } else {
                                MARK_LIFE
                            },
                            1.3 + 1.4 * wet,
                        )
                    } else if alpha > 0.12 {
                        (track_colour(surf, alpha), MARK_LIFE, 1.3)
                    } else {
                        continue;
                    };
                    if mark_cap == 0 {
                        continue; // tracks switched off in the graphics options
                    }
                    while self.marks.len() >= mark_cap {
                        self.marks.pop_front();
                    }
                    self.marks.push_back(Mark {
                        a,
                        b,
                        za: track.height_near(a, car.seg) + 0.7,
                        zb: track.height_near(b, car.seg) + 0.7,
                        col,
                        life,
                        soft: if wet > 0.05 { 0.0 } else { soft },
                        heap: {
                            let c = heap_colour(surf);
                            Color::new(c.0, c.1, c.2, 1.0)
                        },
                        width,
                        wear: 1.0,
                    });
                }
            } else if car.trail.is_some() {
                moved = false;
            }
            if moved {
                car.trail = Some(wheels);
            }

            // Driving through a puddle: a little water pushed out sideways from the wheels, and a
            // wake of ripples.
            if let Some(z) = water {
                // Shallow water throws up far less than a deep pool.
                let k = car.speed / 230.0 * (0.2 + 0.8 * track.puddle_depth(car.pos));
                let rate = |per_sec: f32| {
                    let n = per_sec * k * dt;
                    n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize
                };
                for _ in 0..rate(28.0) {
                    let wi = rand::gen_range(0, 2);
                    let out = if wi == 0 { -side } else { side };
                    let v = out * rand::gen_range(25.0, 45.0) * (0.6 + 0.4 * k)
                        + fwd * car.speed * 0.15;
                    self.spray(wheels[wi], z + 0.5, v, 1, 1.0);
                }
                for _ in 0..rate(16.0) {
                    let w = wheels[rand::gen_range(0, 2)];
                    self.ripple(w, z, rand::gen_range(18.0, 30.0));
                }
            }

            // Rooster tail: mud, sand or water flung up and back from the rear wheels.
            {
                let k = (car.speed / 230.0).min(1.3);
                // (particles/sec, kick, size range, colour); None colour means water.
                let (per_sec, kick, sz, col) = if water.is_some() {
                    // Muddy pools throw up brown clods rather than clear drops.
                    let tint = match track.puddle_liquid(car.pos) {
                        Some(Liquid::Dirty) => Some(Color::from_rgba(140, 108, 70, 255)),
                        Some(Liquid::Mud) => Some(Color::from_rgba(80, 56, 34, 255)),
                        _ => None,
                    };
                    let depth = track.puddle_depth(car.pos);
                    (60.0 * (0.2 + 0.8 * depth), 1.0, (1.2, 2.2), tint)
                } else {
                    match surf {
                        Surface::Mud => (55.0, 1.0, (1.8, 3.4), Some(dust_colour(surf))),
                        Surface::Sand => (70.0, 0.8, (0.9, 1.7), Some(dust_colour(surf))),
                        // Dirt roads throw a proper rooster tail of clods and dust.
                        Surface::Dirt => (120.0, 1.15, (1.4, 2.8), Some(dust_colour(surf))),
                        Surface::Snow | Surface::SnowDirt => {
                            (45.0, 0.7, (1.0, 2.0), Some(dust_colour(surf)))
                        }
                        Surface::Slush => (50.0, 0.9, (1.4, 2.6), Some(dust_colour(surf))),
                        Surface::Ice => (12.0, 0.5, (0.8, 1.4), Some(dust_colour(surf))),
                        Surface::Asphalt if wet > 0.25 => (45.0 * wet, 0.8, (1.0, 1.8), None),
                        Surface::Asphalt => (0.0, 0.0, (0.0, 0.0), None),
                    }
                };
                let clod_k = if water.is_none() && loose {
                    1.0 - 0.6 * dryness(track, car.pos, surf)
                } else {
                    1.0
                };
                let n = per_sec * clod_k * (0.4 + 0.6 * work) * k * dt;
                let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
                for _ in 0..count {
                    let wi = rand::gen_range(0, 2);
                    let out = if wi == 0 { -side } else { side };
                    let back = -fwd * (car.speed * 0.25 + rand::gen_range(15.0, 55.0)) * kick;
                    let v = back
                        + out * rand::gen_range(0.0, 18.0)
                        + vec2(rand::gen_range(-8.0, 8.0), rand::gen_range(-8.0, 8.0));
                    let vz = rand::gen_range(45.0, 95.0) * kick * (0.7 + 0.5 * k);
                    let w = rear[wi];
                    let z = water.unwrap_or_else(|| track.height_near(w, car.seg)) + 1.0;
                    self.fling(w, z, v, vz, rand::gen_range(sz.0, sz.1), col);
                    if water.is_some() || surf == Surface::Mud || in_mud {
                        if let Some(d) = self.drops.last_mut() {
                            d.stain = true;
                        }
                    }
                }
            }

            // Driving fast through mud: heavy clods are hurled out in every direction (sideways,
            // forwards and back), arcing high enough to splatter other cars, this one, the
            // barriers and the road beyond.
            if (in_mud || surf == Surface::Mud || mud_pool) && !car.air && car.speed > 90.0 {
                let liq = if in_mud {
                    track.mud_liquidity(car.pos)
                } else {
                    0.5
                };
                let k = (car.speed / 230.0).min(1.4);
                let firm = if in_mud { track.mud_firm(car.pos) } else { 0.0 };
                // The more power the wheels put down, the more they dig in and fling.
                let power = car.power();
                let n = (30.0 + 50.0 * liq) * (1.0 - 0.85 * firm) * (0.5 + power) * k * k * dt;
                let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
                let mud = dust_colour(Surface::Mud);
                for _ in 0..count {
                    let wi = rand::gen_range(0, 2);
                    let sgn = if wi == 0 { -1.0 } else { 1.0 };
                    // Mostly flung backwards, harder and further the more powerful the car, with
                    // a spread out to the sides and only the odd clod squirting forwards.
                    let back = if rand::gen_range(0.0, 1.0) < 0.85 {
                        rand::gen_range(0.4, 1.0)
                    } else {
                        -rand::gen_range(0.0, 0.3)
                    };
                    let v = -fwd * back * (60.0 + 210.0 * power) * (0.5 + 0.5 * k)
                        + side * sgn * rand::gen_range(8.0, 70.0) * (0.5 + 0.5 * k)
                        + vec2(rand::gen_range(-8.0, 8.0), rand::gen_range(-8.0, 8.0));
                    let vz = rand::gen_range(70.0, 150.0) * (0.6 + 0.4 * k) * (0.7 + 0.5 * power);
                    let shade = rand::gen_range(0.75, 1.1);
                    let col = Color::new(mud.r * shade, mud.g * shade, mud.b * shade, 1.0);
                    let w = rear[wi];
                    let z = track.height_near(w, car.seg) + 1.5;
                    self.fling(w, z, v, vz, rand::gen_range(1.6, 3.8), Some(col));
                    if let Some(d) = self.drops.last_mut() {
                        d.stain = true;
                    }
                }
            }

            // Dust: plenty on loose ground, only when sliding on asphalt.
            // How much and what kind depends on how dry it is: dry ground rolls up big, slow,
            // lingering clouds with streaming plumes; damp ground only short, heavy specks.
            let dry = dryness(track, car.pos, surf);
            // (a drift on tarmac lays down a proper cloud of tyre smoke)
            let rate = 45.0
                * (car.speed / 230.0)
                * if loose {
                    0.6 + work
                } else {
                    work * 0.15 + 0.6 * car.drift
                };
            let rate = rate * (0.35 + 1.1 * dry);
            let n = rate * dt;
            let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
            for _ in 0..count {
                let o = car.pos - fwd * 14.0 + side * rand::gen_range(-8.0, 8.0);
                let base = if loose {
                    dust_colour(surf)
                } else {
                    Color::from_rgba(200, 200, 205, 255)
                };
                let shade = rand::gen_range(0.88, 1.08);
                let c = Color::new(base.r * shade, base.g * shade, base.b * shade, 1.0);
                let z = track.height_near(o, car.seg) + 1.0;
                let back = -fwd * car.speed * 0.12;
                let roll = rand::gen_range(0.0, 1.0);
                if loose && roll < 0.45 * dry {
                    // A billowing cloud: big, slow, rising and spreading, hanging in the air.
                    let spread = 14.0 + 26.0 * dry;
                    let v = back * 0.8
                        + vec2(
                            rand::gen_range(-spread, spread),
                            rand::gen_range(-spread, spread),
                        );
                    self.cloud(
                        o,
                        z,
                        v,
                        rand::gen_range(18.0, 55.0),
                        c,
                        rand::gen_range(4.5, 8.5) * (0.6 + 0.6 * dry),
                        rand::gen_range(1.2, 2.4) * (0.6 + 0.6 * dry),
                        2.2 + 1.8 * dry,
                        0.14 + 0.22 * dry,
                    );
                } else if loose && roll < 0.45 * dry + 0.25 {
                    // A plume streaming out behind the car.
                    let v = -fwd * (car.speed * 0.3 + rand::gen_range(20.0, 60.0))
                        + vec2(rand::gen_range(-12.0, 12.0), rand::gen_range(-12.0, 12.0));
                    self.cloud(
                        o,
                        z,
                        v,
                        rand::gen_range(10.0, 30.0),
                        c,
                        rand::gen_range(2.5, 4.5),
                        rand::gen_range(0.7, 1.3),
                        1.8,
                        0.3 + 0.1 * dry,
                    );
                } else {
                    // Small, short-lived specks.
                    let v = back + vec2(rand::gen_range(-18.0, 18.0), rand::gen_range(-18.0, 18.0));
                    self.cloud(
                        o,
                        z,
                        v,
                        rand::gen_range(8.0, 25.0),
                        c,
                        rand::gen_range(1.2, 2.6),
                        rand::gen_range(0.35, 0.7),
                        0.9,
                        0.55 * (0.6 + 0.4 * dry),
                    );
                }
            }
        }
    }

    /// The material shoved up around every car on soft ground, drawn after the cars: a bow wave
    /// ahead of the nose and drifts piled along both flanks, tall enough in deep snow to bury the
    /// wheels and most of the body. Fluids (mud, slush, water) are smooth swells that slop about;
    /// snow and sand pile up in lumpy drifts. Each heap is a ring around the car (crest, outer
    /// foot feathered to nothing, inner lip) lit from the sun like the cars.
    pub fn draw_ploughs(&self, out: &mut GMesh) {
        const N: usize = 28;
        for pl in &self.ploughs {
            let fwd = vec2(pl.angle.cos(), pl.angle.sin());
            let side = vec2(-fwd.y, fwd.x);
            let k = pl.speed.min(1.2);
            let seed = pl.pos.x * 0.013 + pl.pos.y * 0.017;
            // Ring points: (outline direction, crest height).
            let mut crest = [(Vec2::ZERO, 0.0f32); N];
            for (i, c) in crest.iter_mut().enumerate() {
                let th = i as f32 / N as f32 * std::f32::consts::TAU;
                let (ct, st) = (th.cos(), th.sin());
                let front = ct.max(0.0);
                let flank = st.abs();
                // Height: a steady drift along the flanks, a big bow wave ahead of the nose, and
                // a low tail behind.
                let base = pl.sink + 1.5 + 3.5 * pl.soft;
                let mut h = base * (0.55 + 0.45 * flank)
                    + front * front * (1.0 + 5.0 * k) * (0.5 + pl.soft);
                // Deep in liquid mud it rises all the way round the car, a swollen collar that
                // is highest along the flanks and bow, and still well up behind.
                let deep = pl.bury * pl.bury;
                h += pl.bury * (3.0 + 5.0 * flank + 3.0 * front * (0.6 + k))
                    + deep * (3.0 + 4.0 * k);
                // Lumps (drifts) or slop (swells), travelling back along the car.
                let wob = if pl.fluid {
                    0.12 * (self.clock * 5.0 + th * 3.0 + seed).sin()
                } else {
                    0.28 * (self.clock * 9.0 + th * 5.0 + seed * 3.0).sin()
                        + 0.15 * (th * 11.0 + seed).sin()
                };
                h *= 1.0 + wob * (0.4 + 0.6 * k);
                *c = (vec2(ct, st), h.min(11.0 + 8.0 * pl.bury));
            }
            let ring = |i: usize, grow: f32| -> Vec2 {
                let (d, _) = crest[i % N];
                // Superellipse hugging the car's outline (half length 14, half width 8).
                let l = 14.0 * d.x.signum() * d.x.abs().powf(0.6) + d.x * grow;
                let w = 8.0 * d.y.signum() * d.y.abs().powf(0.6) + d.y * grow;
                pl.pos + fwd * l + side * w
            };
            let shade = |d: Vec2, tint: f32, a: f32| {
                let lit = (fwd * d.x + side * d.y).normalize_or_zero().dot(SUN_XY);
                let t = tint + 0.3 * lit;
                Color::new(
                    (pl.col.r * t).min(1.0),
                    (pl.col.g * t).min(1.0),
                    (pl.col.b * t).min(1.0),
                    a,
                )
            };
            let foot = 5.0 + 7.0 * pl.soft + 4.0 * pl.bury;
            // Soupy mud has a glossy sheen on its crest.
            let gloss = if pl.fluid { 0.12 } else { 0.0 };
            // Almost buried: the mud closes over the car, a cap inside the collar that gets
            // more solid the deeper it is.
            if pl.bury > 0.4 {
                let a = ((pl.bury - 0.4) / 0.6).clamp(0.0, 1.0) * 0.93;
                let cap: Vec<Vec3> = (0..N)
                    .map(|i| {
                        let p = ring(i, -1.5);
                        vec3(p.x, p.y, pl.z + crest[i].1 * 0.78)
                    })
                    .collect();
                let cols: Vec<Color> = (0..N).map(|i| shade(crest[i].0, 0.95, a)).collect();
                draw_poly_shaded(out, &cap, &cols);
            }
            for i in 0..N {
                let j = (i + 1) % N;
                let (di, hi) = crest[i];
                let (dj, hj) = crest[j];
                let z = pl.z;
                // Outer slope: crest (opaque) down to a feathered foot, through a shoulder
                // part-way down so the heap bulges and falls away in a curve.
                let (ci, cj) = (ring(i, 1.0), ring(j, 1.0));
                let (si, sj) = (ring(i, 1.0 + foot * 0.35), ring(j, 1.0 + foot * 0.35));
                let (fi, fj) = (ring(i, foot), ring(j, foot));
                draw_poly_shaded(
                    out,
                    &[
                        vec3(ci.x, ci.y, z + hi),
                        vec3(cj.x, cj.y, z + hj),
                        vec3(sj.x, sj.y, z + hj * 0.55),
                        vec3(si.x, si.y, z + hi * 0.55),
                    ],
                    &[
                        shade(di, 1.05 + gloss, 0.97),
                        shade(dj, 1.05 + gloss, 0.97),
                        shade(dj, 0.98, 0.95),
                        shade(di, 0.98, 0.95),
                    ],
                );
                draw_poly_shaded(
                    out,
                    &[
                        vec3(si.x, si.y, z + hi * 0.55),
                        vec3(sj.x, sj.y, z + hj * 0.55),
                        vec3(fj.x, fj.y, z + 0.2),
                        vec3(fi.x, fi.y, z + 0.2),
                    ],
                    &[
                        shade(di, 0.98, 0.95),
                        shade(dj, 0.98, 0.95),
                        shade(dj, 0.9, 0.0),
                        shade(di, 0.9, 0.0),
                    ],
                );
                // Top lip, rolling slightly inwards over the car's edge.
                let (ii, ij) = (ring(i, -1.5), ring(j, -1.5));
                draw_poly_shaded(
                    out,
                    &[
                        vec3(ii.x, ii.y, z + hi * 0.8),
                        vec3(ij.x, ij.y, z + hj * 0.8),
                        vec3(cj.x, cj.y, z + hj),
                        vec3(ci.x, ci.y, z + hi),
                    ],
                    &[
                        shade(di, 1.1, 0.97),
                        shade(dj, 1.1, 0.97),
                        shade(dj, 1.05, 0.97),
                        shade(di, 1.05, 0.97),
                    ],
                );
            }
        }
    }

    /// Changes whenever the pre-race tracks do: (times replaced, times worn).
    pub fn old_revision(&self) -> (u32, u32) {
        (self.old_laid, self.old_worn)
    }

    /// The tracks from before the race. There are thousands and they change little, so they are
    /// drawn into a mesh of their own, only when `old_revision` changes.
    pub fn draw_old_marks(&self, out: &mut GMesh) {
        for m in &self.old {
            draw_mark(out, m, m.wear.clamp(0.0, 1.0));
        }
    }

    /// Tracks are drawn flat on the road before the cars, dust as round puffs after them. Both are
    /// called while the scene's depth buffer is on.
    pub fn draw_marks(&self, out: &mut GMesh) {
        // Bare road where cover was pushed aside: a feathered strip that fills back in.
        for w in &self.wakes {
            let dir = (w.b - w.a).normalize_or_zero();
            let nrm = vec2(-dir.y, dir.x);
            let f = w.life / w.total;
            let a = w.col.a * f.min(1.0).sqrt();
            let prof = [(-1.7, 0.0), (-1.0, 1.0), (1.0, 1.0), (1.7, 0.0)];
            let pts: Vec<(Vec3, Vec3, Color)> = prof
                .iter()
                .map(|&(sx, al)| {
                    let o = nrm * (w.half * sx);
                    (
                        vec3(w.a.x + o.x, w.a.y + o.y, w.za),
                        vec3(w.b.x + o.x, w.b.y + o.y, w.zb),
                        Color::new(w.col.r, w.col.g, w.col.b, a * al),
                    )
                })
                .collect();
            for k in 0..pts.len() - 1 {
                let (p, q) = (&pts[k], &pts[k + 1]);
                draw_poly_shaded(out, &[p.0, q.0, q.1, p.1], &[p.2, q.2, q.2, p.2]);
            }
        }
        // The oldest recent tracks fade out before they are dropped by the distance limit.
        let cap = self.mark_cap(self.cars_seen) as f32;
        let fade_n = (cap * MARK_FADE_SHARE).max(1.0);
        let len = self.marks.len();
        let recent = self.marks.iter().enumerate().map(|(i, m)| {
            // Segments laid since this one: it is dropped once `cap` newer ones exist.
            let newer = (len - 1 - i) as f32;
            let t = ((cap - newer) / fade_n).clamp(0.0, 1.0);
            (m, t * t * (3.0 - 2.0 * t)) // smoothstep: eases out instead of a sudden cut-off
        });
        for (m, edge) in recent {
            draw_mark(out, m, edge);
        }

        // Puddles stirred up by passing cars: a brown cloud over the water that fades as it settles.
        for (v, &m) in self.pools.iter().zip(&self.murk) {
            if m < 0.02 {
                continue;
            }
            let side = vec2(-v.dir.y, v.dir.x);
            let a = m * (0.45 + 0.4 * v.depth);
            let (r, g, b) = (0.42, 0.31, 0.18);
            for (k, (scale, al)) in [(0.9f32, 0.35f32), (0.68, 0.4), (0.44, 0.45)]
                .iter()
                .enumerate()
            {
                let ring: Vec<Vec3> = (0..14)
                    .map(|j| {
                        let t = j as f32 * std::f32::consts::TAU / 14.0;
                        let p = v.c
                            + v.dir * (t.cos() * v.rx * scale)
                            + side * (t.sin() * v.ry * scale);
                        vec3(
                            p.x,
                            p.y,
                            v.z + v.lift * shoal(scale * scale) + 0.35 + 0.03 * k as f32,
                        )
                    })
                    .collect();
                draw_poly(out, &ring, Color::new(r, g, b, a * al));
            }
        }

        // Wet spots where splashes landed.
        for s in &self.splats {
            let alpha = 0.5 * (s.life / s.total).min(1.0) * (s.life / 1.5).min(1.0);
            let col = Color::new(s.col.r, s.col.g, s.col.b, alpha * s.col.a.max(0.0));
            // A ragged blot with a couple of flecks thrown off it.
            let seed = s.pos.x * 0.37 + s.pos.y * 0.91;
            let ring: Vec<Vec3> = (0..7)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 7.0;
                    let r = s.r * (0.6 + 0.8 * h01(seed + k as f32 * 2.3));
                    vec3(s.pos.x + r * a.cos(), s.pos.y + r * a.sin(), s.z)
                })
                .collect();
            draw_poly(out, &ring, col);
            for j in 0..2 {
                let a = h01(seed + 11.0 * j as f32) * std::f32::consts::TAU;
                let off = s.r * (1.4 + 0.8 * h01(seed + 5.0 + j as f32));
                let (cx, cy) = (s.pos.x + off * a.cos(), s.pos.y + off * a.sin());
                let fr = s.r * 0.28;
                let fleck: Vec<Vec3> = (0..5)
                    .map(|k| {
                        let t = k as f32 * std::f32::consts::TAU / 5.0;
                        vec3(cx + fr * t.cos(), cy + fr * t.sin(), s.z)
                    })
                    .collect();
                draw_poly(out, &fleck, col);
            }
        }

        // Smears of mud and water on the barrier faces.
        for w in &self.smears {
            let fade = (w.life / 6.0).min(1.0);
            let col = Color::new(w.col.r, w.col.g, w.col.b, w.col.a * fade);
            let (l, h) = (w.len * 0.5, w.height);
            let r = |k: f32| {
                0.55 + 0.45
                    * ((w.seed * 12.9898 + k * 78.233).sin() * 43758.5)
                        .fract()
                        .abs()
            };
            let at =
                |u: f32, v: f32| vec3(w.pos.x + w.tan.x * u, w.pos.y + w.tan.y * u, w.z + 0.6 + v);
            draw_poly(
                out,
                &[
                    at(-l, 0.0),
                    at(-l * 0.75, h * r(1.0)),
                    at(-l * 0.2, h * r(2.0)),
                    at(l * 0.35, h * r(3.0)),
                    at(l * 0.85, h * r(4.0) * 0.8),
                    at(l, 0.0),
                ],
                col,
            );
        }

        // Ripples spreading over the water: a bright crest with a darker trough just inside it,
        // slowing as it spreads and fading out smoothly.
        const SEG: usize = 18;
        for r in &self.ripples {
            let t = r.age / r.life;
            let rad = 1.5 + r.speed * r.life * (1.0 - (1.0 - t) * (1.0 - t)) * 0.6;
            let fade = (1.0 - t) * (1.0 - t) * (t * 8.0).min(1.0);
            let w = 0.9 + 0.8 * t;
            let bands = [
                (
                    rad - w * 2.2,
                    rad - w,
                    Color::new(0.05, 0.16, 0.3, 0.28 * fade),
                ),
                (rad - w, rad, Color::new(0.88, 0.96, 1.0, 0.6 * fade)),
            ];
            for (inner, outer, col) in bands {
                let inner = inner.max(0.0);
                if outer <= inner {
                    continue;
                }
                for k in 0..SEG {
                    let (a0, a1) = (
                        k as f32 * std::f32::consts::TAU / SEG as f32,
                        (k + 1) as f32 * std::f32::consts::TAU / SEG as f32,
                    );
                    let pt = |a: f32, rd: f32| {
                        vec3(r.pos.x + rd * a.cos(), r.pos.y + rd * a.sin(), r.z + 0.6)
                    };
                    draw_poly(
                        out,
                        &[pt(a0, inner), pt(a0, outer), pt(a1, outer), pt(a1, inner)],
                        col,
                    );
                }
            }
        }
    }

    pub fn draw_dust(&self, out: &mut GMesh) {
        // Flying droplets: short tapering streaks along their path, with a bright bead at the
        // front, so the spray reads as flicked-out water rather than dots.
        for d in &self.drops {
            let head = vec3(d.pos.x, d.pos.y, d.z);
            let tail = vec3(
                d.pos.x - d.vel.x * 0.05,
                d.pos.y - d.vel.y * 0.05,
                d.z - d.vz * 0.05,
            );
            let dir = vec2(head.x - tail.x, head.y - tail.y - (head.z - tail.z));
            let across = vec2(-dir.y, dir.x).normalize_or_zero() * d.size * 0.5;
            let side = vec3(across.x, across.y, 0.0);
            let (streak, bead) = match d.clod {
                Some(c) => (
                    Color::new(c.r, c.g, c.b, 0.55),
                    Color::new(c.r * 0.9, c.g * 0.9, c.b * 0.9, 0.95),
                ),
                None => (
                    Color::new(0.75, 0.88, 1.0, 0.45),
                    Color::new(0.92, 0.97, 1.0, 0.85),
                ),
            };
            draw_poly(out, &[tail, head - side, head + side], streak);
            if let Some(c) = d.clod {
                // A chunk of the stuff itself: a jagged, tumbling polygon, a darker underside
                // with a lighter facet on top.
                let seed = d.size * 977.0 + d.vz * 0.013;
                let spin = d.age * (6.0 + 8.0 * h01(seed));
                let r = d.size * (0.8 + 0.5 * h01(seed + 1.0));
                let pts: Vec<Vec3> = (0..6)
                    .map(|k| {
                        let a = spin + k as f32 * std::f32::consts::TAU / 6.0;
                        let rr = r * (0.55 + 0.9 * h01(seed + k as f32 * 3.1));
                        vec3(head.x + rr * a.cos(), head.y, head.z + rr * a.sin() * 0.8)
                    })
                    .collect();
                draw_poly(out, &pts, Color::new(c.r * 0.7, c.g * 0.7, c.b * 0.7, 1.0));
                let top: Vec<Vec3> = pts
                    .iter()
                    .map(|p| {
                        vec3(
                            head.x + (p.x - head.x) * 0.55,
                            head.y,
                            head.z + (p.z - head.z) * 0.55 + r * 0.15,
                        )
                    })
                    .collect();
                let lit = |v: f32| (v * 1.2).min(1.0);
                draw_poly(out, &top, Color::new(lit(c.r), lit(c.g), lit(c.b), 1.0));
                continue;
            }
            let ring: Vec<Vec3> = (0..6)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 6.0;
                    let r = d.size * 0.6;
                    vec3(head.x + r * a.cos(), head.y, head.z + r * a.sin())
                })
                .collect();
            draw_poly(out, &ring, bead);
        }
        for p in &self.sparks {
            let head = vec3(p.pos.x, p.pos.y, p.z);
            let tail = vec3(
                p.pos.x - p.vel.x * 0.06,
                p.pos.y - p.vel.y * 0.06,
                p.z - p.vz * 0.06,
            );
            let dir = vec2(head.x - tail.x, head.y - tail.y - (head.z - tail.z));
            let across = vec2(-dir.y, dir.x).normalize_or_zero() * 0.9;
            let w = vec3(across.x, across.y, 0.0);
            let a = (p.life / 0.2).min(1.0);
            draw_poly(
                out,
                &[tail, head - w, head + w],
                Color::new(p.col.r, p.col.g, p.col.b, a),
            );
        }
        for p in &self.puffs {
            let age = 1.0 - p.life / p.total;
            let r = p.size * (1.0 + p.grow * age);
            let alpha = p.alpha * (1.0 - age) * (1.0 - age);
            // A little 3D bubble: lit from the sun's side and above, shaded darker round the far
            // rim, with a soft highlight, so each puff reads as a ball rather than a flat disc.
            let centre = vec3(p.pos.x, p.pos.y, p.z + r);
            let lit = |k: f32, a: f32| {
                Color::new(
                    (p.col.r * k).min(1.0),
                    (p.col.g * k).min(1.0),
                    (p.col.b * k).min(1.0),
                    a,
                )
            };
            const N: usize = 12;
            let mut pts: Vec<Vec3> = vec![vec3(centre.x + SUN_XY.x * r * 0.25, centre.y, centre.z + r * 0.3)];
            let mut cols: Vec<Color> = vec![lit(1.12, alpha)];
            for k in 0..=N {
                let a = k as f32 * std::f32::consts::TAU / N as f32;
                let (ca, sa) = (a.cos(), a.sin());
                pts.push(vec3(centre.x + r * ca, centre.y, centre.z + r * sa));
                // Facing the light (up and towards the sun) is bright; the underside is dark.
                let facing = (-ca * SUN_XY.x.signum() * 0.4 + sa * 0.9).clamp(-1.0, 1.0);
                cols.push(lit(0.82 + 0.2 * facing, alpha * 0.85));
            }
            draw_poly_shaded(out, &pts, &cols);
            let h = r * 0.38;
            let hc = vec3(centre.x + SUN_XY.x * r * 0.35, centre.y, centre.z + r * 0.38);
            let hi: Vec<Vec3> = (0..8)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 8.0;
                    vec3(hc.x + h * a.cos(), hc.y, hc.z + h * a.sin())
                })
                .collect();
            draw_poly(out, &hi, lit(1.35, alpha * 0.45));
        }
    }
}

/// One segment of tyre track, `edge` 0..1 being how much of it is left.
fn draw_mark(out: &mut GMesh, m: &Mark, edge: f32) {
    if edge < 0.02 {
        return; // invisible: skip the geometry
    }
    let d = m.b - m.a;
    let dir = d.normalize_or_zero();
    let nrm = vec2(-dir.y, dir.x);
    let fade = (m.life / MARK_FADE).min(1.0) * edge;
    let col = Color::new(m.col.r, m.col.g, m.col.b, m.col.a * fade);
    if m.soft < 0.05 {
        // Hard ground: a thin, crisp line.
        let n = nrm * m.width;
        draw_poly(
            out,
            &[
                vec3(m.a.x - n.x, m.a.y - n.y, m.za),
                vec3(m.a.x + n.x, m.a.y + n.y, m.za),
                vec3(m.b.x + n.x, m.b.y + n.y, m.zb),
                vec3(m.b.x - n.x, m.b.y - n.y, m.zb),
            ],
            col,
        );
        return;
    }
    // Soft ground: the tyre presses a trench and shoves the material up into a ridge along
    // each side. One cross-section across the track, (across, height, tint, alpha, ridge
    // material?): feathered clear at the outer feet, a lit and a shadowed wall either side
    // of a dark floor, so the rut reads as moulded ground, wider and denser the softer it is.
    let half = 1.3 + 3.2 * m.soft;
    let lit = nrm.dot(SUN_XY);
    let b = 1.8 * m.soft;
    let ridge_a = 0.55 + 0.35 * m.soft;
    let prof: [(f32, f32, f32, f32, bool); 8] = [
        (-2.0, 0.0, 1.0 - 0.3 * lit, 0.0, true),
        (-1.45, b, 1.05, ridge_a, true),
        (-1.0, 0.0, 0.85 + 0.4 * lit, 0.9, true),
        (-0.55, -0.0, 0.7, 1.0, false),
        (0.55, 0.0, 0.7, 1.0, false),
        (1.0, 0.0, 0.85 - 0.4 * lit, 0.9, true),
        (1.45, b, 1.05, ridge_a, true),
        (2.0, 0.0, 1.0 + 0.3 * lit, 0.0, true),
    ];
    // (An array, not a `Vec`: thousands of segments are drawn, with no room for allocations.)
    let pts: [(Vec3, Vec3, Color); 8] = prof.map(|(sx, dz, tint, al, ridge)| {
        let base = if ridge { m.heap } else { col };
        let c = Color::new(
            (base.r * tint).min(1.0),
            (base.g * tint).min(1.0),
            (base.b * tint).min(1.0),
            (col.a * al.max(0.0)).clamp(0.0, 1.0),
        );
        let o = nrm * (half * sx);
        (
            vec3(m.a.x + o.x, m.a.y + o.y, m.za + dz + 0.05),
            vec3(m.b.x + o.x, m.b.y + o.y, m.zb + dz + 0.05),
            c,
        )
    });
    for k in 0..pts.len() - 1 {
        let (p, q) = (&pts[k], &pts[k + 1]);
        draw_poly_shaded(out, &[p.0, q.0, q.1, p.1], &[p.2, q.2, q.2, p.2]);
    }
}
