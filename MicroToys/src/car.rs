use crate::track::{draw_poly, Track, GRAVITY};
use macroquad::prelude::*;

pub const LAPS: u32 = 4;
pub const WAYPOINT_RADIUS: f32 = 45.0;

/// Upgrade levels bought in the shop (0..=MAX_LEVEL).
#[derive(Clone, Copy, Default)]
pub struct Upgrades {
    pub accel: u32,
    pub top_speed: u32,
    pub tires: u32,
    pub nitro: u32,
}

pub const MAX_LEVEL: u32 = 5;

pub struct Car {
    pub pos: Vec2,
    pub angle: f32,
    pub speed: f32,
    pub color: Color,
    pub is_player: bool,
    pub upgrades: Upgrades,
    /// Next waypoint index to reach. Reaching waypoint 0 completes a lap.
    pub next_wp: usize,
    pub lap: u32,
    pub place: Option<usize>, // 1-based finishing position
    pub nitro_charges: u32,
    pub nitro_timer: f32,
    /// Height of the car's wheels, its vertical speed, and whether it is off the ground.
    pub z: f32,
    pub vz: f32,
    pub air: bool,
}

/// Downward pull on a car in the air (px/s^2).
const AIR_G: f32 = 260.0;

impl Car {
    pub fn new(pos: Vec2, angle: f32, color: Color, is_player: bool, upgrades: Upgrades) -> Self {
        Car {
            pos,
            angle,
            speed: 0.0,
            color,
            is_player,
            upgrades,
            next_wp: 1,
            lap: 0,
            place: None,
            nitro_charges: 3 + upgrades.nitro,
            nitro_timer: 0.0,
            z: 0.0,
            vz: 0.0,
            air: false,
        }
    }

    fn accel(&self) -> f32 {
        140.0 * (1.0 + 0.12 * self.upgrades.accel as f32)
    }
    fn top_speed(&self) -> f32 {
        230.0 * (1.0 + 0.06 * self.upgrades.top_speed as f32)
    }
    fn turn_rate(&self) -> f32 {
        2.6 * (1.0 + 0.10 * self.upgrades.tires as f32)
    }

    pub fn use_nitro(&mut self) {
        if self.nitro_charges > 0 && self.nitro_timer <= 0.0 {
            self.nitro_charges -= 1;
            self.nitro_timer = 1.5;
        }
    }

    /// throttle in 0..=1, steer in -1..=1 (positive turns clockwise on screen).
    pub fn update(&mut self, dt: f32, throttle: f32, steer: f32, track: &Track) {
        let boosting = self.nitro_timer > 0.0;
        self.nitro_timer = (self.nitro_timer - dt).max(0.0);

        let mut top = self.top_speed();
        let mut acc = self.accel();
        if boosting {
            top *= 1.4;
            acc *= 2.5;
        }
        let (surf_top, surf_acc, surf_grip) = track.surface_at(self.pos).handling();
        top *= surf_top;
        acc *= surf_acc;
        if !track.on_track(self.pos) {
            top *= 0.45; // verge drag
        }

        let ground_before = track.height_at(self.pos);
        if !self.air {
            if self.speed > top {
                self.speed -= 300.0 * dt;
            } else {
                self.speed += acc * throttle * dt;
            }
            self.speed -= 60.0 * dt * (1.0 - throttle); // coast friction
            self.speed = self.speed.max(0.0);

            // Hills: climbing slows the car, rolling downhill speeds it up.
            let heading = vec2(self.angle.cos(), self.angle.sin());
            let slope = track.slope_at(self.pos, heading).clamp(-0.5, 0.5);
            self.speed = (self.speed - slope * GRAVITY * dt).max(0.0);
        }

        // No steering or grip while in the air.
        let grip = if self.air { 0.0 } else { (self.speed / 80.0).clamp(0.0, 1.0) * surf_grip };
        self.angle += steer * self.turn_rate() * grip * dt;
        self.pos += vec2(self.angle.cos(), self.angle.sin()) * self.speed * dt;

        // Barriers: can't leave the lane. Hitting one costs speed and turns the car to slide
        // along it rather than stopping it dead.
        let (p, wall) = track.constrain(self.pos, track.half_width - 2.0);
        self.pos = p;
        if let Some(along) = wall {
            self.speed *= 1.0 - 1.5 * dt;
            let heading = vec2(self.angle.cos(), self.angle.sin());
            let along = if along.dot(heading) < 0.0 { -along } else { along };
            let mut diff = along.y.atan2(along.x) - self.angle;
            while diff > std::f32::consts::PI {
                diff -= std::f32::consts::TAU;
            }
            while diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            self.angle += diff * (6.0 * dt).min(1.0);
        }

        // Fly or stick to the road: if the road falls away faster than gravity pulls the car down
        // (off the end of a ramp) it leaves the ground; otherwise it follows the road.
        let ground = track.height_at(self.pos);
        let z_new = self.z + self.vz * dt - 0.5 * AIR_G * dt * dt;
        if z_new > ground + 0.8 {
            self.z = z_new;
            self.vz -= AIR_G * dt;
            self.air = true;
        } else {
            self.z = ground;
            self.vz = ((ground - ground_before) / dt.max(1e-3)).clamp(-200.0, 250.0);
            self.air = false;
        }

        // Waypoint / lap tracking.
        if self.pos.distance(track.points[self.next_wp]) < WAYPOINT_RADIUS {
            if self.next_wp == 0 {
                self.lap += 1;
            }
            self.next_wp = (self.next_wp + 1) % track.points.len();
        }
    }

    /// Simple AI: steer at the next waypoint.
    pub fn ai_controls(&self, track: &Track) -> (f32, f32) {
        let to = track.points[self.next_wp] - self.pos;
        let mut diff = to.y.atan2(to.x) - self.angle;
        while diff > std::f32::consts::PI {
            diff -= std::f32::consts::TAU;
        }
        while diff < -std::f32::consts::PI {
            diff += std::f32::consts::TAU;
        }
        let steer = (diff * 2.5).clamp(-1.0, 1.0);
        let throttle = if diff.abs() > 0.9 { 0.5 } else { 1.0 };
        (throttle, steer)
    }

    /// Race progress used for ranking: laps, then waypoints, then closeness to the next one.
    pub fn progress(&self, track: &Track) -> f32 {
        let n = track.points.len() as f32;
        let wp = (self.next_wp as f32 + n - 1.0) % n; // last reached waypoint index
        self.lap as f32 * n + wp - self.pos.distance(track.points[self.next_wp]) / 1000.0
    }

    /// Draw the car as a small box sitting on the road: it tips forwards, back and sideways with
    /// the slope under each wheel. Drawn with the depth buffer, so walls and hills in front of it
    /// hide it properly.
    pub fn draw(&self, track: &Track) {
        const HALF_LEN: f32 = 14.0;
        const HALF_WID: f32 = 8.0;
        const HEIGHT: f32 = 9.0;

        let fwd = vec2(self.angle.cos(), self.angle.sin());
        let side = vec2(-fwd.y, fwd.x);
        let world = |l: f32, w: f32| self.pos + fwd * l + side * w;
        // Road height under each corner; points in between are blended from these.
        let corners = [(HALF_LEN, -HALF_WID), (HALF_LEN, HALF_WID), (-HALF_LEN, HALF_WID), (-HALF_LEN, -HALF_WID)];
        let ground: Vec<f32> = corners.iter().map(|&(l, w)| track.height_at(world(l, w))).collect();
        let ground_at = |l: f32, w: f32| {
            let (u, v) = ((l + HALF_LEN) / (2.0 * HALF_LEN), (w + HALF_WID) / (2.0 * HALF_WID));
            let front = ground[0] * (1.0 - v) + ground[1] * v;
            let back = ground[3] * (1.0 - v) + ground[2] * v;
            back * (1.0 - u) + front * u
        };
        // How far the car is above the road (zero unless it is in the air).
        let lift = (self.z - track.height_at(self.pos)).max(0.0);
        let pt = |l: f32, w: f32, h: f32| {
            let p = world(l, w);
            vec3(p.x, p.y, ground_at(l, w) + h + lift)
        };
        let shade = |k: f32| Color::new(self.color.r * k, self.color.g * k, self.color.b * k, 1.0);

        // Shadow, cast away from the light.
        let sh: Vec<Vec3> = corners.iter().map(|&(l, w)| pt(l, w, 0.6 - lift) + vec3(4.0, 4.0, 0.0)).collect();
        draw_poly(&sh, Color::new(0.0, 0.0, 0.0, 0.35));

        for i in 0..4 {
            let ((l1, w1), (l2, w2)) = (corners[i], corners[(i + 1) % 4]);
            // Sides facing the light are a little brighter.
            let out = (fwd * (l1 + l2) / 2.0 + side * (w1 + w2) / 2.0).normalize();
            let k = 0.5 + 0.25 * (-out.x * 0.4 - out.y * 0.5).max(0.0) + 0.15 * out.y.max(0.0);
            draw_poly(&[pt(l1, w1, 1.0), pt(l2, w2, 1.0), pt(l2, w2, HEIGHT), pt(l1, w1, HEIGHT)], shade(k));
        }

        // Roof, then a darker windscreen towards the front.
        let roof: Vec<Vec3> = corners.iter().map(|&(l, w)| pt(l, w, HEIGHT)).collect();
        draw_poly(&roof, self.color);
        let glass = Color::from_rgba(30, 40, 60, 255);
        draw_poly(&[pt(8.0, -6.0, HEIGHT + 0.3), pt(8.0, 6.0, HEIGHT + 0.3), pt(1.0, 6.0, HEIGHT + 0.3), pt(1.0, -6.0, HEIGHT + 0.3)], glass);

        if self.nitro_timer > 0.0 {
            let flame: Vec<Vec3> = (0..8)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 8.0;
                    pt(-HALF_LEN - 6.0 + 6.0 * a.cos(), 0.0, 4.0 + 5.0 * a.sin())
                })
                .collect();
            draw_poly(&flame, ORANGE);
        }
    }
}

/// Push overlapping cars apart.
pub fn collide(cars: &mut [Car]) {
    for i in 0..cars.len() {
        for j in (i + 1)..cars.len() {
            let d = cars[j].pos - cars[i].pos;
            let len = d.length();
            if len < 18.0 && len > 0.001 {
                let push = d / len * (18.0 - len) * 0.5;
                cars[i].pos -= push;
                cars[j].pos += push;
                let (a, b) = (cars[i].speed, cars[j].speed);
                cars[i].speed = a * 0.9 + b * 0.1;
                cars[j].speed = b * 0.9 + a * 0.1;
            }
        }
    }
}
