use crate::car::Car;
use crate::gfx::{rng as rand, Color, GMesh};
use crate::track::{draw_poly, draw_poly_shaded, Surface, Track};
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
    drops: Vec<Drop>,
    ripples: Vec<Ripple>,
    splats: VecDeque<Splat>,
    sparks: Vec<Spark>,
    /// How wet each car's tyres are (1 straight out of a puddle, drying to 0).
    wet: Vec<f32>,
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
            drops: vec![],
            ripples: vec![],
            splats: VecDeque::new(),
            sparks: vec![],
            wet: vec![],
        }
    }

    pub fn clear(&mut self) {
        self.puffs.clear();
        self.marks.clear();
        self.drops.clear();
        self.ripples.clear();
        self.splats.clear();
        self.sparks.clear();
        self.wet.clear();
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

    fn splat(&mut self, pos: Vec2, z: f32, r: f32) {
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
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.life);

        // Droplets fly on an arc and, where they land, either ripple the puddle or wet the road.
        let mut landed: Vec<(Vec2, f32, Option<f32>, Option<Color>)> = vec![];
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
                landed.push((d.pos, ground, track.puddle_z(d.pos), d.clod));
                false
            } else {
                true
            }
        });
        for (pos, z, in_water, clod) in landed {
            if let Some(col) = clod {
                if in_water.is_none() {
                    self.puff(pos, z + 0.5, vec2(0.0, 0.0), col, rand::gen_range(1.2, 2.2));
                }
            } else if in_water.is_some() {
                if rand::gen_range(0.0, 1.0) < 0.5 {
                    self.ripple(pos, z, rand::gen_range(14.0, 24.0));
                }
            } else if track.on_track(pos) && track.wetness(pos) > 0.05 {
                self.splat(pos, z + 0.5, rand::gen_range(1.4, 3.0));
            }
        }

        if self.wet.len() < cars.len() {
            self.wet.resize(cars.len(), 0.0);
        }
        // Dirt: mud and dirt cake onto a car gradually, puddles wash some off, and a car close
        // behind another one on loose mud or dirt catches what it flings back.
        let mut dirt_gain = vec![0.0f32; cars.len()];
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
            if track.in_puddle(car.pos) {
                dirt_gain[i] -= 0.45 * speed.max(0.4);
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
        for (car, g) in cars.iter_mut().zip(dirt_gain) {
            car.dirt = (car.dirt + g * dt).clamp(0.0, 1.0);
        }

        for (ci, car) in cars.iter_mut().enumerate() {
            let fwd = vec2(car.angle.cos(), car.angle.sin());
            let side = vec2(-fwd.y, fwd.x);
            let surf = track.surface_at(car.pos);
            let loose = !surf.is_paved();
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
                    self.wet[ci] = 1.0;
                } else {
                    self.burst(car.pos, track.height_near(car.pos, car.seg), 90.0, dust_colour(surf));
                }
            }
            // Tyres get wet in water and stay damp on wet ground, then dry out.
            if water.is_some() {
                self.wet[ci] = 1.0;
            } else {
                self.wet[ci] = (self.wet[ci] - dt / 3.0).max(track.wetness(car.pos) * 0.6);
            }
            let wet = self.wet[ci];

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
                    // Wet tyres leave dark damp tracks that dry slowly; otherwise the usual marks.
                    let (col, life) = if wet > 0.05 {
                        (
                            Color::from_rgba(
                                14,
                                22,
                                36,
                                (255.0 * (0.25 + 0.4 * wet).max(alpha.min(0.6))) as u8,
                            ),
                            MARK_LIFE,
                        )
                    } else if alpha > 0.12 {
                        (track_colour(surf, alpha), MARK_LIFE)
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
                let k = car.speed / 230.0;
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
                    (60.0, 1.0, (1.2, 2.2), None)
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
                self.puff(w, track.height_near(w, car.seg) + 1.0, v, c, rand::gen_range(2.5, 4.5));
            }
        }
    }

    /// Tracks are drawn flat on the road before the cars, dust as round puffs after them. Both are
    /// called while the scene's depth buffer is on.
    pub fn draw_marks(&self, out: &mut GMesh) {
        for m in &self.marks {
            let d = m.b - m.a;
            let dir = d.normalize_or_zero();
            let nrm = vec2(-dir.y, dir.x);
            let fade = (m.life / MARK_FADE).min(1.0);
            let col = Color::new(m.col.r, m.col.g, m.col.b, m.col.a * fade);
            if m.soft < 0.05 {
                // Hard ground: a thin, crisp line.
                let n = nrm * 1.3;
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
            // Soft ground: the rut widens with softness. A wide, faint, dark shadow underneath,
            // then a feathered band (clear at the edges, dense in the middle), then a narrow
            // darker core where the tyre pressed deepest.
            let half = 1.3 + 3.2 * m.soft;
            let mut quad = |w: f32, mid: f32, edge: f32, tint: f32, lift: f32| {
                let c = |a: f32| {
                    Color::new(col.r * tint, col.g * tint, col.b * tint, (col.a * a).clamp(0.0, 1.0))
                };
                let at = |p: Vec2, z: f32, s: f32| vec3(p.x + nrm.x * w * s, p.y + nrm.y * w * s, z + lift);
                // Three strips: left feather, middle, right feather.
                for (s0, s1, a0, a1) in [(-1.0, -0.45, edge, mid), (-0.45, 0.45, mid, mid), (0.45, 1.0, mid, edge)] {
                    draw_poly_shaded(
                        out,
                        &[at(m.a, m.za, s0), at(m.a, m.za, s1), at(m.b, m.zb, s1), at(m.b, m.zb, s0)],
                        &[c(a0), c(a1), c(a1), c(a0)],
                    );
                }
            };
            quad(half * 1.5, 0.35 * m.soft, 0.0, 0.45, 0.0);
            quad(half, 1.0, 0.0, 1.0, 0.05);
            quad(half * 0.4, 0.5, 0.15, 0.6, 0.1);
        }

        // Wet spots where splashes landed.
        for s in &self.splats {
            let alpha = 0.5 * (s.life / s.total).min(1.0) * (s.life / 1.5).min(1.0);
            let col = Color::new(0.06, 0.09, 0.14, alpha);
            let ring: Vec<Vec3> = (0..6)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 6.0;
                    vec3(s.pos.x + s.r * a.cos(), s.pos.y + s.r * a.sin(), s.z)
                })
                .collect();
            draw_poly(out, &ring, col);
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
