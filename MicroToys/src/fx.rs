use crate::car::Car;
use crate::gfx::{rng as rand, Color, GMesh};
use crate::track::{draw_poly, Surface, Track};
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
}

const MAX_PUFFS: usize = 500;
const MAX_MARKS: usize = 1600;

/// Dust and tyre tracks.
pub struct Fx {
    puffs: Vec<Puff>,
    marks: VecDeque<Mark>,
}

fn dust_colour(s: Surface) -> Color {
    match s {
        Surface::Dirt => Color::from_rgba(196, 164, 118, 255),
        Surface::Sand => Color::from_rgba(228, 208, 152, 255),
        Surface::Mud => Color::from_rgba(112, 86, 60, 255),
        Surface::Asphalt => Color::from_rgba(178, 178, 184, 255),
    }
}

fn track_colour(s: Surface, alpha: f32) -> Color {
    let (r, g, b) = match s {
        Surface::Dirt => (88, 58, 32),
        Surface::Sand => (150, 120, 72),
        Surface::Mud => (40, 27, 18),
        Surface::Asphalt => (20, 20, 24),
    };
    Color::from_rgba(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

impl Fx {
    pub fn new() -> Self {
        Fx { puffs: vec![], marks: VecDeque::new() }
    }

    pub fn clear(&mut self) {
        self.puffs.clear();
        self.marks.clear();
    }

    fn puff(&mut self, pos: Vec2, z: f32, vel: Vec2, col: Color, size: f32) {
        if self.puffs.len() >= MAX_PUFFS {
            self.puffs.remove(0);
        }
        let total = rand::gen_range(0.5, 1.0);
        self.puffs.push(Puff { pos, z, vel, vz: rand::gen_range(12.0, 40.0), life: total, total, size, col });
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

        for car in cars.iter_mut() {
            let fwd = vec2(car.angle.cos(), car.angle.sin());
            let side = vec2(-fwd.y, fwd.x);
            let surf = track.surface_at(car.pos);
            let loose = surf != Surface::Asphalt;
            let wheels = [car.pos - fwd * 9.0 - side * 8.4, car.pos - fwd * 9.0 + side * 8.4];

            if car.landed {
                car.landed = false;
                self.burst(car.pos, track.height_at(car.pos), 90.0, dust_colour(surf));
            }
            if car.air || car.speed < 25.0 {
                car.trail = None;
                continue;
            }

            // How hard the tyres are working: sliding round corners, or pulling away.
            let slide = (car.steer.abs() * car.speed / 200.0).clamp(0.0, 1.0);
            let boost = if car.nitro_timer > 0.0 { 0.5 } else { 0.0 };
            let off_road = if track.on_track(car.pos) { 0.0 } else { 0.4 };
            let work = (slide + boost + off_road).min(1.0);

            // Tyre tracks.
            if let Some(prev) = car.trail {
                let alpha = if loose { 0.22 + 0.4 * work } else { 0.6 * work };
                if alpha > 0.12 {
                    for k in 0..2 {
                        let (a, b) = (prev[k], wheels[k]);
                        if a.distance(b) > 0.5 && a.distance(b) < 30.0 {
                            if self.marks.len() >= MAX_MARKS {
                                self.marks.pop_front();
                            }
                            self.marks.push_back(Mark { a, b, za: track.height_at(a) + 0.7, zb: track.height_at(b) + 0.7, col: track_colour(surf, alpha) });
                        }
                    }
                }
            }
            car.trail = Some(wheels);

            // Dust: plenty on loose ground, only when sliding on asphalt.
            let rate = 45.0 * (car.speed / 230.0) * if loose { 0.6 + work } else { work * 0.8 };
            let n = rate * dt;
            let count = n.floor() as usize + (rand::gen_range(0.0, 1.0) < n.fract()) as usize;
            for _ in 0..count {
                let w = wheels[rand::gen_range(0, 2)];
                let v = -fwd * car.speed * 0.12 + vec2(rand::gen_range(-18.0, 18.0), rand::gen_range(-18.0, 18.0));
                let c = if loose { dust_colour(surf) } else { Color::from_rgba(200, 200, 205, 255) };
                self.puff(w, track.height_at(w) + 1.0, v, c, rand::gen_range(2.5, 4.5));
            }
        }
    }

    /// Tracks are drawn flat on the road before the cars, dust as round puffs after them. Both are
    /// called while the scene's depth buffer is on.
    pub fn draw_marks(&self, out: &mut GMesh) {
        for m in &self.marks {
            let d = m.b - m.a;
            let n = vec2(-d.y, d.x).normalize_or_zero() * 1.3;
            draw_poly(out, &[vec3(m.a.x - n.x, m.a.y - n.y, m.za), vec3(m.a.x + n.x, m.a.y + n.y, m.za), vec3(m.b.x + n.x, m.b.y + n.y, m.zb), vec3(m.b.x - n.x, m.b.y - n.y, m.zb)], m.col);
        }
    }

    pub fn draw_dust(&self, out: &mut GMesh) {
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
