use crate::car::{Car, MUD_STAIN};
use crate::gfx::{rng as rand, Color, GMesh};
use crate::track::{draw_poly, draw_poly_shaded, Liquid, Surface, Track};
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
const MAX_DROPS: usize = 300;
const MAX_RIPPLES: usize = 90;
const MAX_SPLATS: usize = 500;
const MAX_WALL_SMEARS: usize = 400;
const MAX_PUFFS: usize = 500;
/// Tyre tracks stay on the road this long (seconds) before fading away.
const MARK_LIFE: f32 = 60.0;
/// Tracks fade out over the last few seconds of their life.
const MARK_FADE: f32 = 6.0;
/// A new track segment is laid once a wheel has moved this far (keeps a minute of tracks cheap).
const MARK_STEP: f32 = 10.0;
const MAX_MARKS: usize = 24000;

/// Dust and tyre tracks.
pub struct Fx {
    puffs: Vec<Puff>,
    marks: VecDeque<Mark>,
    /// Tracks already on the road when the race starts (they never fade or get recycled).
    old: Vec<Mark>,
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
}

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
        Surface::Snow => 5.0,
        Surface::Mud => 4.0,
        Surface::Slush => 3.5,
        Surface::Sand => 3.0,
        Surface::SnowDirt => 2.0,
        Surface::Dirt => 1.0,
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
    pub fn new() -> Self {
        Fx {
            puffs: vec![],
            marks: VecDeque::new(),
            old: vec![],
            ploughs: vec![],
            clock: 0.0,
            drops: vec![],
            ripples: vec![],
            splats: VecDeque::new(),
            sparks: vec![],
            wet: vec![],
            coat: vec![],
            smears: VecDeque::new(),
        }
    }

    /// Lay the tracks of earlier traffic along loose parts of the road before a race starts.
    /// `messy` runs from 0 (a clean road: no tracks at all, then just the odd faint racing line)
    /// to 1 (churned up by hundreds of cars: many drivers' lines crossing and wandering about,
    /// each present for part of the lap). In between, the road is progressively more worn.
    pub fn lay_old_tracks(&mut self, track: &Track, messy: f32) {
        self.old.clear();
        if messy < 0.04 {
            return;
        }
        let samples = track.road_samples();
        let n = samples.len();
        if n < 8 {
            return;
        }
        let lines = (messy * 8.0).round() as u32;
        for k in 0..=lines {
            let racing = k == 0;
            let r = |_: u32| rand::gen_range(0.0, 1.0);
            // This driver's line: where on the road, how it weaves, and how much of the lap it is
            // laid down for (messier roads have longer, denser stretches of every line).
            let (off, wander_amp) = (r(0) * 2.0 - 1.0, 6.0 + 14.0 * r(1));
            let (wave, phase) = (0.06 + 0.12 * r(2), std::f32::consts::TAU * r(3));
            let (fade_f, fade_p) = (0.02 + 0.05 * r(4), std::f32::consts::TAU * r(5));
            let weight = if racing {
                0.35 + 0.5 * messy
            } else {
                0.45 + 0.5 * r(6)
            };
            let sep = 8.0 * (0.9 + 0.25 * r(7));
            let cutoff = 0.8 - 0.65 * messy;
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
                if w < 0.08 || surf.is_paved() {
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
                    if track.in_puddle(a) || track.on_ramp(a, i) {
                        continue;
                    }
                    let soft = softness(surf);
                    let alpha = ((0.22 + 0.35 * w + 0.3 * soft) * (0.5 + 0.6 * w)).min(0.9);
                    let c = heap_colour(surf);
                    self.old.push(Mark {
                        a,
                        b,
                        za: si.h + 0.7,
                        zb: sj.h + 0.7,
                        col: track_colour(surf, alpha),
                        life: 1.0e9,
                        soft,
                        heap: Color::new(c.0, c.1, c.2, 1.0),
                        width: 1.3,
                    });
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.puffs.clear();
        self.marks.clear();
        self.old.clear();
        self.ploughs.clear();
        self.drops.clear();
        self.ripples.clear();
        self.splats.clear();
        self.sparks.clear();
        self.wet.clear();
        self.coat.clear();
        self.smears.clear();
    }

    fn ripple(&mut self, pos: Vec2, z: f32, speed: f32) {
        if self.ripples.len() >= MAX_RIPPLES {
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
        if self.splats.len() >= MAX_SPLATS {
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
            if self.drops.len() >= MAX_DROPS {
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
            });
        }
    }

    /// Fling one particle (water if `clod` is None) with an explicit upward speed.
    fn fling(&mut self, pos: Vec2, z: f32, vel: Vec2, vz: f32, size: f32, clod: Option<Color>) {
        if self.drops.len() >= MAX_DROPS {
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
        });
    }

    fn puff(&mut self, pos: Vec2, z: f32, vel: Vec2, col: Color, size: f32) {
        if self.puffs.len() >= MAX_PUFFS {
            self.puffs.remove(0);
        }
        let total = rand::gen_range(0.5, 1.0);
        self.puffs.push(Puff {
            pos,
            z,
            vel,
            vz: rand::gen_range(12.0, 40.0),
            life: total,
            total,
            size,
            col,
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
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.life);

        // Droplets fly on an arc and, where they land, either ripple the puddle or wet the road.
        let mut landed: Vec<(Vec2, f32, Option<f32>, Option<Color>, bool)> = vec![];
        for d in &mut self.drops {
            d.pos += d.vel * dt;
            d.vel *= 1.0 - 0.8 * dt;
            d.vz -= DROP_G * dt;
            d.z += d.vz * dt;
        }
        self.drops.retain(|d| {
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
                Some(Liquid::Clear) => dirt_gain[i] -= 0.6 * reach * speed.max(0.4),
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

            // Soft ground: the car settles into it, and heaps the material up around itself.
            {
                let mud_patch = track.in_mud(car.pos);
                let (kind, mut depth) = if mud_patch {
                    (Surface::Mud, sink_depth(Surface::Mud))
                } else {
                    (surf, sink_depth(surf))
                };
                if track.in_puddle(car.pos) {
                    depth = depth.max(2.0 * track.puddle_depth(car.pos));
                }
                let speed = (car.speed.abs() / 230.0).min(1.3);
                // (A suspension upgrade helps a little; sinking is deepest when nearly stopped
                // and the tyres churn, but the heap is biggest at speed.)
                let target = if car.air { 0.0 } else { depth };
                car.wallow += (target - car.wallow) * (1.0 - (-6.0 * dt).exp());
                if !car.air && depth > 0.5 {
                    let water = track.in_puddle(car.pos) && !mud_patch;
                    self.ploughs.push(Plough {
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
                Some((Liquid::Mud, 0.45 + 0.55 * liq))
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
                    let a = if coat == Liquid::Clear { 0.4 * wet } else { 0.35 + 0.5 * wet };
                    Some((Color::new(r, g, b, a), if coat == Liquid::Clear { 14.0 } else { 60.0 }))
                } else if car.dirt > 0.15 {
                    let (r, g, b) = car.stain;
                    Some((Color::new(r, g, b, 0.3 + 0.5 * car.dirt), 60.0))
                } else {
                    None
                };
                if let (Some((col, life)), Some(seg)) = (from, car.seg) {
                    let n = 30.0 * (car.speed.abs() / 230.0).min(1.3) * dt;
                    let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
                    for _ in 0..count {
                        let (face, out, z) = track.wall_face(car.pos, seg);
                        let tan = vec2(-out.y, out.x);
                        if self.smears.len() >= MAX_WALL_SMEARS {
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
                let hot = car.upgrades.boost as f32 / 5.0;
                let n = 90.0 * dt;
                let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
                let base = car.pos - fwd * 14.0;
                // car.z is already an absolute height (ground included); don't add the ground again.
                let z0 = car.z.max(track.height_near(car.pos, car.seg))
                    + 4.0
                    + 0.5 * car.upgrades.suspension as f32;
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
            let slide = (car.steer.abs() * car.speed / 200.0).clamp(0.0, 1.0);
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
                            if coat == Liquid::Clear { 30.0 } else { MARK_LIFE },
                            1.3 + 1.4 * wet,
                        )
                    } else if alpha > 0.12 {
                        (track_colour(surf, alpha), MARK_LIFE, 1.3)
                    } else {
                        continue;
                    };
                    if self.marks.len() >= MAX_MARKS {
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
                        Surface::Dirt => (28.0, 0.8, (1.2, 2.4), Some(dust_colour(surf))),
                        Surface::Snow | Surface::SnowDirt => {
                            (45.0, 0.7, (1.0, 2.0), Some(dust_colour(surf)))
                        }
                        Surface::Slush => (50.0, 0.9, (1.4, 2.6), Some(dust_colour(surf))),
                        Surface::Ice => (12.0, 0.5, (0.8, 1.4), Some(dust_colour(surf))),
                        Surface::Asphalt if wet > 0.25 => (45.0 * wet, 0.8, (1.0, 1.8), None),
                        Surface::Asphalt => (0.0, 0.0, (0.0, 0.0), None),
                    }
                };
                let n = per_sec * (0.4 + 0.6 * work) * k * dt;
                let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
                for _ in 0..count {
                    let wi = rand::gen_range(0, 2);
                    let out = if wi == 0 { -side } else { side };
                    let back = -fwd * (car.speed * 0.25 + rand::gen_range(15.0, 55.0)) * kick;
                    let v = back
                        + out * rand::gen_range(0.0, 18.0)
                        + vec2(rand::gen_range(-8.0, 8.0), rand::gen_range(-8.0, 8.0));
                    let vz = rand::gen_range(45.0, 95.0) * kick * (0.7 + 0.5 * k);
                    let w = wheels[wi];
                    let z = water.unwrap_or_else(|| track.height_near(w, car.seg)) + 1.0;
                    self.fling(w, z, v, vz, rand::gen_range(sz.0, sz.1), col);
                    if water.is_some() {
                        if let Some(d) = self.drops.last_mut() {
                            d.stain = true;
                        }
                    }
                }
            }

            // Dust: plenty on loose ground, only when sliding on asphalt.
            let rate = 45.0 * (car.speed / 230.0) * if loose { 0.6 + work } else { work * 0.15 };
            let n = rate * dt;
            let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
            for _ in 0..count {
                let w = wheels[rand::gen_range(0, 2)];
                let v = -fwd * car.speed * 0.12
                    + vec2(rand::gen_range(-18.0, 18.0), rand::gen_range(-18.0, 18.0));
                let c = if loose {
                    dust_colour(surf)
                } else {
                    Color::from_rgba(200, 200, 205, 255)
                };
                self.puff(
                    w,
                    track.height_near(w, car.seg) + 1.0,
                    v,
                    c,
                    rand::gen_range(2.5, 4.5),
                );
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
                // Lumps (drifts) or slop (swells), travelling back along the car.
                let wob = if pl.fluid {
                    0.12 * (self.clock * 5.0 + th * 3.0 + seed).sin()
                } else {
                    0.28 * (self.clock * 9.0 + th * 5.0 + seed * 3.0).sin()
                        + 0.15 * (th * 11.0 + seed).sin()
                };
                h *= 1.0 + wob * (0.4 + 0.6 * k);
                *c = (vec2(ct, st), h.min(11.0));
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
            let foot = 5.0 + 7.0 * pl.soft;
            for i in 0..N {
                let j = (i + 1) % N;
                let (di, hi) = crest[i];
                let (dj, hj) = crest[j];
                let z = pl.z;
                // Outer slope: crest (opaque) down to a feathered foot.
                let (ci, cj) = (ring(i, 1.0), ring(j, 1.0));
                let (fi, fj) = (ring(i, foot), ring(j, foot));
                draw_poly_shaded(
                    out,
                    &[
                        vec3(ci.x, ci.y, z + hi),
                        vec3(cj.x, cj.y, z + hj),
                        vec3(fj.x, fj.y, z + 0.2),
                        vec3(fi.x, fi.y, z + 0.2),
                    ],
                    &[
                        shade(di, 1.05, 0.97),
                        shade(dj, 1.05, 0.97),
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

    /// Tracks are drawn flat on the road before the cars, dust as round puffs after them. Both are
    /// called while the scene's depth buffer is on.
    pub fn draw_marks(&self, out: &mut GMesh) {
        for m in self.old.iter().chain(self.marks.iter()) {
            let d = m.b - m.a;
            let dir = d.normalize_or_zero();
            let nrm = vec2(-dir.y, dir.x);
            let fade = (m.life / MARK_FADE).min(1.0);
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
                continue;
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
            let pts: Vec<(Vec3, Vec3, Color)> = prof
                .iter()
                .map(|&(sx, dz, tint, al, ridge)| {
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
                })
                .collect();
            for k in 0..pts.len() - 1 {
                let (p, q) = (&pts[k], &pts[k + 1]);
                draw_poly_shaded(out, &[p.0, q.0, q.1, p.1], &[p.2, q.2, q.2, p.2]);
            }
        }

        // Wet spots where splashes landed.
        for s in &self.splats {
            let alpha = 0.5 * (s.life / s.total).min(1.0) * (s.life / 1.5).min(1.0);
            let col = Color::new(s.col.r, s.col.g, s.col.b, alpha * s.col.a.max(0.0));
            let ring: Vec<Vec3> = (0..6)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 6.0;
                    vec3(s.pos.x + s.r * a.cos(), s.pos.y + s.r * a.sin(), s.z)
                })
                .collect();
            draw_poly(out, &ring, col);
        }

        // Smears of mud and water on the barrier faces.
        for w in &self.smears {
            let fade = (w.life / 6.0).min(1.0);
            let col = Color::new(w.col.r, w.col.g, w.col.b, w.col.a * fade);
            let (l, h) = (w.len * 0.5, w.height);
            let r = |k: f32| 0.55 + 0.45 * ((w.seed * 12.9898 + k * 78.233).sin() * 43758.5).fract().abs();
            let at = |u: f32, v: f32| {
                vec3(
                    w.pos.x + w.tan.x * u,
                    w.pos.y + w.tan.y * u,
                    w.z + 0.6 + v,
                )
            };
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
            let r = p.size * (1.0 + 1.6 * age);
            let alpha = 0.5 * (1.0 - age) * (1.0 - age);
            let col = Color::new(p.col.r, p.col.g, p.col.b, alpha);
            let ring: Vec<Vec3> = (0..8)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 8.0;
                    vec3(p.pos.x + r * a.cos(), p.pos.y, p.z + r + r * a.sin())
                })
                .collect();
            draw_poly(out, &ring, col);
        }
    }
}
