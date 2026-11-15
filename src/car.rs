use crate::gfx::{rng as rand, Color, GMesh, ORANGE};
use crate::track::{draw_poly, draw_poly_shaded, Surface, Track, GRAVITY};
use bevy::math::{vec2, vec3, Vec2, Vec3};

pub const LAPS: u32 = 4;
pub const WAYPOINT_RADIUS: f32 = 45.0;

/// Upgrade levels bought in the shop (0..=MAX_LEVEL).
#[derive(Clone, Copy, Default)]
pub struct Upgrades {
    pub accel: u32,
    pub top_speed: u32,
    pub tires: u32,
    pub nitro: u32,
    /// Softens the penalty for verge, mud and water.
    pub suspension: u32,
    /// Hits shove the car less and walls scrub less speed.
    pub armor: u32,
    /// Nitro lasts longer and pushes harder.
    pub boost: u32,
    /// Better grip on slippery surfaces and less slowdown on hills.
    pub traction: u32,
}

/// Number of upgrade types sold in the shop.
pub const UPGRADE_COUNT: usize = 8;

impl Upgrades {
    pub fn to_array(self) -> [u32; UPGRADE_COUNT] {
        [
            self.accel,
            self.top_speed,
            self.tires,
            self.nitro,
            self.suspension,
            self.armor,
            self.boost,
            self.traction,
        ]
    }

    pub fn from_array(a: [u32; UPGRADE_COUNT]) -> Self {
        Upgrades {
            accel: a[0],
            top_speed: a[1],
            tires: a[2],
            nitro: a[3],
            suspension: a[4],
            armor: a[5],
            boost: a[6],
            traction: a[7],
        }
    }

    /// Level of upgrade `i` (in shop order).
    pub fn get(&self, i: usize) -> u32 {
        self.to_array()[i]
    }

    /// Raise upgrade `i` by one level, up to `MAX_LEVEL`.
    pub fn add(&mut self, i: usize) {
        let mut a = self.to_array();
        a[i] = (a[i] + 1).min(MAX_LEVEL);
        *self = Upgrades::from_array(a);
    }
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
    /// Nitro left, in seconds of burn. Only drains while the boost is being held.
    pub nitro_fuel: f32,
    /// Nonzero while boosting this frame (also set by the shop to show off the flame).
    pub nitro_timer: f32,
    /// Whether the boost was on in the last update (what the flame and sparks follow).
    pub boosting: bool,
    /// AI cars hold the boost for this many more seconds.
    pub nitro_burst: f32,
    /// Height of the car's wheels, its vertical speed, and whether it is off the ground.
    pub z: f32,
    pub vz: f32,
    pub air: bool,
    /// Which car design to draw (0..KINDS).
    pub kind: usize,
    /// Sideways drift from knocks (px/s) and spin from off-centre hits (rad/s).
    pub knock: Vec2,
    pub spin: f32,
    /// Last steering input, where the rear wheels were last frame (for tyre tracks), and whether
    /// the car just landed from a jump.
    pub steer: f32,
    pub trail: Option<[Vec2; 2]>,
    pub landed: bool,
    /// How the body is tipped, as slopes (height per pixel): nose up along the car, and right
    /// side up across it. Eased towards the road under the wheels so the car tilts smoothly.
    pub pitch: f32,
    pub roll: f32,
    /// The road segment the car is on (see `Track::follow`); None until first placed.
    pub seg: Option<usize>,
    /// AI driver skill, 0 (easy) ..= 1 (expert). Sets pace, steering sharpness and nitro use.
    pub skill: f32,
    /// Suspension travel: how far the body rides above its rest height on the wheels (px, up is
    /// positive), plus the extra nose-up and right-side-up tilt of the body over the wheels, each
    /// with its rate of change. Bumps, landings and knocks set these bouncing.
    pub bounce: f32,
    pub bounce_v: f32,
    pub bob_pitch: f32,
    pub bob_pitch_v: f32,
    pub bob_roll: f32,
    pub bob_roll_v: f32,
}

/// Downward pull on a car in the air (px/s^2).
const AIR_G: f32 = 420.0;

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
            nitro_fuel: (3 + upgrades.nitro) as f32 * (1.5 + 0.25 * upgrades.boost as f32),
            nitro_timer: 0.0,
            boosting: false,
            nitro_burst: 0.0,
            z: 0.0,
            vz: 0.0,
            air: false,
            kind: 0,
            knock: Vec2::ZERO,
            spin: 0.0,
            steer: 0.0,
            trail: None,
            landed: false,
            pitch: 0.0,
            roll: 0.0,
            seg: None,
            skill: 1.0,
            bounce: 0.0,
            bounce_v: 0.0,
            bob_pitch: 0.0,
            bob_pitch_v: 0.0,
            bob_roll: 0.0,
            bob_roll_v: 0.0,
        }
    }

    fn accel(&self) -> f32 {
        125.0 * (1.0 + 0.12 * self.upgrades.accel as f32)
    }
    pub fn top_speed(&self) -> f32 {
        200.0 * (1.0 + 0.06 * self.upgrades.top_speed as f32)
    }
    fn turn_rate(&self) -> f32 {
        2.6 * (1.0 + 0.10 * self.upgrades.tires as f32)
    }

    /// Fraction of full speed an AI driver of this skill manages.
    fn pace(&self) -> f32 {
        0.70 + 0.30 * self.skill
    }

    /// Where the car is going, including any drift from being knocked.
    pub fn velocity(&self) -> Vec2 {
        vec2(self.angle.cos(), self.angle.sin()) * self.speed + self.knock
    }

    /// Change the car's velocity by `dv` from a hit at world point `at`. The part along the car's
    /// heading changes its speed; the rest becomes sideways drift. Off-centre hits add spin.
    pub fn shove(&mut self, dv: Vec2, at: Vec2) {
        let f = vec2(self.angle.cos(), self.angle.sin());
        let dv = dv / (1.0 + 0.15 * self.upgrades.armor as f32);
        let v = self.velocity() + dv;
        self.speed = v.dot(f).max(0.0);
        self.knock = v - f * v.dot(f);
        let r = at - self.pos;
        self.spin = (self.spin + (r.x * dv.y - r.y * dv.x) * 0.04).clamp(-3.0, 3.0);
        // A knock jolts the body on its springs: it dips and rocks away from the hit.
        let hit = dv.length();
        let side = vec2(-f.y, f.x);
        let dir = r.normalize_or_zero();
        self.bounce_v -= hit * 0.12;
        self.bob_roll_v += dir.dot(side) * hit * 0.006;
        self.bob_pitch_v += dir.dot(f) * hit * 0.006;
    }

    /// Seconds of nitro one full "charge" holds.
    fn nitro_per_charge(&self) -> f32 {
        1.5 + 0.25 * self.upgrades.boost as f32
    }

    /// Nitro left, in charges (for the HUD).
    pub fn nitro_charges(&self) -> f32 {
        self.nitro_fuel / self.nitro_per_charge()
    }

    /// Boost for this frame, burning fuel; call every frame the button is held. Returns false when empty.
    pub fn burn_nitro(&mut self, dt: f32) -> bool {
        if self.nitro_fuel <= 0.0 {
            return false;
        }
        self.nitro_fuel = (self.nitro_fuel - dt).max(0.0);
        self.nitro_timer = dt.max(1e-4);
        true
    }

    /// AI: hold the boost for one charge's worth (or whatever is left).
    pub fn use_nitro(&mut self) {
        if self.nitro_fuel > 0.0 && self.nitro_burst <= 0.0 {
            self.nitro_burst = self.nitro_per_charge().min(self.nitro_fuel);
        }
    }

    /// Apply the brakes for one frame (no effect while airborne).
    pub fn brake(&mut self, dt: f32) {
        if !self.air {
            self.speed = (self.speed - 400.0 * dt).max(0.0);
        }
    }

    /// throttle in 0..=1, steer in -1..=1 (positive turns clockwise on screen).
    pub fn update(&mut self, dt: f32, throttle: f32, steer: f32, track: &Track) {
        let speed_before = self.speed;
        let angle_before = self.angle;
        if self.nitro_burst > 0.0 {
            self.nitro_burst = (self.nitro_burst - dt).max(0.0);
            self.burn_nitro(dt);
        }
        let boosting = self.nitro_timer > 0.0;
        self.boosting = boosting;
        self.nitro_timer = (self.nitro_timer - dt).max(0.0);

        let mut top = self.top_speed();
        let mut acc = self.accel();
        if !self.is_player {
            let pace = self.pace();
            top *= pace;
            acc *= pace;
        }
        if boosting {
            top *= 1.4 + 0.05 * self.upgrades.boost as f32;
            acc *= 2.5;
        }
        let susp = self.upgrades.suspension as f32;
        let trac = self.upgrades.traction as f32;
        let (surf_top, surf_acc, surf_grip) = track.surface_at(self.pos).handling();
        // Traction pulls slippery surfaces towards full grip and acceleration.
        let mut surf_grip = surf_grip + (1.0 - surf_grip).max(0.0) * 0.12 * trac;
        let surf_acc = surf_acc + (1.0 - surf_acc).max(0.0) * 0.12 * trac;
        if !self.air && track.in_puddle(self.pos) {
            top *= (0.7 + 0.05 * susp).min(1.0); // wading through water
            surf_grip *= 0.6;
        }
        if !self.air && track.in_mud(self.pos) {
            top *= (0.6 + 0.07 * susp).min(1.0); // wading through thick mud
            acc *= 0.7;
            surf_grip *= 0.75;
        }
        top *= surf_top;
        acc *= surf_acc;
        if !track.on_track(self.pos) {
            top *= 0.45 + 0.08 * susp; // verge drag
        }

        let seg = track.follow(self.pos, self.seg);
        let ground_before = track.height_on(self.pos, seg);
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
            let hill = if slope > 0.0 {
                1.0 - 0.12 * self.upgrades.traction as f32
            } else {
                1.0
            };
            self.speed = (self.speed - slope * hill * GRAVITY * dt).max(0.0);
        }

        // No steering or grip while in the air.
        let grip = if self.air {
            0.0
        } else {
            (self.speed / 80.0).clamp(0.0, 1.0) * surf_grip
        };
        self.angle += steer * self.turn_rate() * grip * dt;
        self.steer = steer;
        if self.air {
            self.spin = 0.0; // no turning in the air
        }
        self.angle += self.spin * dt;
        self.spin *= (1.0 - 4.0 * dt).max(0.0);
        self.pos += (vec2(self.angle.cos(), self.angle.sin()) * self.speed + self.knock) * dt;
        self.knock *= (1.0 - 3.0 * dt).max(0.0);

        // Barriers: can't leave the lane. Hitting one costs speed and turns the car to slide
        // along it rather than stopping it dead.
        let seg = track.follow(self.pos, Some(seg));
        let (p, wall) = track.constrain(self.pos, track.half_width - 2.0, seg);
        self.pos = p;
        let seg = track.follow(self.pos, Some(seg));
        self.seg = Some(seg);
        if let Some(along) = wall.filter(|_| !self.air) {
            self.speed *= 1.0 - 1.5 * dt * (1.0 - 0.15 * self.upgrades.armor as f32);
            let heading = vec2(self.angle.cos(), self.angle.sin());
            let along = if along.dot(heading) < 0.0 {
                -along
            } else {
                along
            };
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
        let ground = track.height_on(self.pos, seg);
        let was_air = self.air;
        let vz_before = self.vz;
        let z_new = self.z + self.vz * dt - 0.5 * AIR_G * dt * dt;
        if z_new > ground + 2.0 {
            self.z = z_new;
            self.vz -= AIR_G * dt;
            self.air = true;
        } else {
            self.z = ground;
            self.vz = ((ground - ground_before) / dt.max(1e-3)).clamp(-120.0, 140.0);
            self.air = false;
            self.landed = was_air;
        }

        // Tip the body to match the road under the axles (or the flight path in the air), eased
        // so small bumps in the height lookup do not make the car shake.
        let fwd = vec2(self.angle.cos(), self.angle.sin());
        let side = vec2(-fwd.y, fwd.x);
        let (target_pitch, target_roll, rate) = if self.air {
            ((self.vz / self.speed.max(80.0)).clamp(-0.6, 0.6), 0.0, 3.0)
        } else {
            let pitch = (track.height_at(self.pos + fwd * 9.0)
                - track.height_at(self.pos - fwd * 9.0))
                / 18.0;
            let roll = (track.height_at(self.pos + side * 7.0)
                - track.height_at(self.pos - side * 7.0))
                / 14.0;
            (
                pitch.clamp(-0.8, 0.8),
                roll.clamp(-0.4, 0.4),
                if self.landed { 60.0 } else { 14.0 },
            )
        };
        let k = 1.0 - (-rate * dt).exp();
        self.pitch += (target_pitch - self.pitch) * k;
        self.roll += (target_roll - self.roll) * k;

        self.suspension(dt, track, was_air, vz_before, speed_before, angle_before);

        // Waypoint / lap tracking.
        // Look a few waypoints ahead so cutting a corner or flying over one cannot stall the lap.
        let n = track.points.len();
        let mut hit = None;
        // Rivals only ever take the waypoint they are aiming at, so they do not cut corners early.
        let look = if self.is_player { 6 } else { 1 };
        // The finish line is waypoint 0: it only counts once the car is actually past it.
        let finish_dir = (track.points[1] - track.points[0]).normalize_or_zero();
        for k in 0..look {
            let wp = (self.next_wp + k) % n;
            let past_line = wp != 0 || (self.pos - track.points[0]).dot(finish_dir) >= 0.0;
            if past_line
                && self.pos.distance(track.points[wp]) < WAYPOINT_RADIUS * (1.0 + k as f32 * 0.5)
            {
                hit = Some(k);
            }
        }
        if let Some(k) = hit {
            for _ in 0..=k {
                if self.next_wp == 0 {
                    self.lap += 1;
                }
                self.next_wp = (self.next_wp + 1) % n;
            }
        }
    }

    /// Bounce the body on its springs over the wheels. The road kicks it when its height changes
    /// suddenly (bumps, crests, landings), rough ground shakes it, and the body squats and dives as
    /// the car speeds up and slows down and leans out of corners. Better suspension damps it.
    fn suspension(
        &mut self,
        dt: f32,
        track: &Track,
        was_air: bool,
        vz_before: f32,
        speed_before: f32,
        angle_before: f32,
    ) {
        if dt <= 0.0 {
            return;
        }
        let soft = self.upgrades.suspension as f32;
        let w = 19.0; // natural frequency (rad/s): a few bounces a second
        let zeta = 0.2 + 0.06 * soft; // a lively bounce that upgrades settle faster

        let (mut pitch_rest, mut roll_rest) = (0.0, 0.0);
        let mut rest = 0.0;
        if self.air {
            // The wheels hang down in the air, so the body sits a little high on them.
            rest = 1.2;
        } else if self.landed {
            // Touchdown: the springs take the fall and the body rocks with it.
            let fall = (-vz_before).max(0.0);
            self.bounce_v -= fall * 0.3;
            self.bob_pitch_v -= self.pitch * 4.0 + 0.012 * fall;
            self.bob_roll_v += rand::gen_range(-1.0, 1.0) * fall * 0.004;
        } else if !was_air {
            // The road surging up or dropping away under the wheels: the body lags behind it.
            let dvz = self.vz - vz_before;
            self.bounce_v -= dvz * 0.3;
            self.bob_pitch_v -= dvz * 0.0025;

            // Rough ground rattles the car more the faster it goes (scaled so the shake is the
            // same at any frame rate).
            let mut rough: f32 = match track.surface_at(self.pos) {
                Surface::Asphalt => 0.08,
                Surface::Dirt => 0.35,
                Surface::Sand => 0.5,
                Surface::Mud => 0.6,
            };
            if !track.on_track(self.pos) {
                rough = rough.max(1.2); // bouncing across the verge
            }
            if track.in_mud(self.pos) {
                rough = rough.max(0.8);
            }
            if track.in_puddle(self.pos) {
                rough = rough.max(0.5);
            }
            let rough = rough * (1.0 - 0.08 * soft) * (self.speed / 200.0).min(1.5);
            let shake = rough * dt.sqrt();
            self.bounce_v += rand::gen_range(-1.0, 1.0) * 95.0 * shake;
            self.bob_pitch_v += rand::gen_range(-1.0, 1.0) * 2.4 * shake;
            self.bob_roll_v += rand::gen_range(-1.0, 1.0) * 3.0 * shake;

            // Squat when accelerating, dive under braking, lean out of turns.
            let accel = (self.speed - speed_before) / dt;
            pitch_rest = (accel * 0.00022).clamp(-0.06, 0.05);
            let mut turn = self.angle - angle_before;
            while turn > std::f32::consts::PI {
                turn -= std::f32::consts::TAU;
            }
            while turn < -std::f32::consts::PI {
                turn += std::f32::consts::TAU;
            }
            roll_rest = (self.speed * turn / dt * 0.00011).clamp(-0.07, 0.07);
        }

        // Damped springs, stepped semi-implicitly so they stay stable at low frame rates.
        let spring = |x: &mut f32, v: &mut f32, rest: f32| {
            *v += (-w * w * (*x - rest) - 2.0 * zeta * w * *v) * dt;
            *x += *v * dt;
        };
        spring(&mut self.bounce, &mut self.bounce_v, rest);
        spring(&mut self.bob_pitch, &mut self.bob_pitch_v, pitch_rest);
        spring(&mut self.bob_roll, &mut self.bob_roll_v, roll_rest);

        // Bump stops: the body cannot fall through the wheels or fly off them.
        let stop = |x: &mut f32, v: &mut f32, lo: f32, hi: f32| {
            if *x < lo || *x > hi {
                *x = x.clamp(lo, hi);
                *v *= -0.3;
            }
        };
        stop(&mut self.bounce, &mut self.bounce_v, -2.2, 2.6);
        stop(&mut self.bob_pitch, &mut self.bob_pitch_v, -0.12, 0.12);
        stop(&mut self.bob_roll, &mut self.bob_roll_v, -0.12, 0.12);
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
        // Weak drivers react slowly, wander about and brake too much; experts are sharp.
        let wobble = (self.pos.x * 0.043 + self.pos.y * 0.061).sin() * 0.35 * (1.0 - self.skill);
        let steer = (diff * (1.6 + 0.9 * self.skill) + wobble).clamp(-1.0, 1.0);
        let brake_at = 0.6 + 0.3 * self.skill;
        let throttle = if diff.abs() > brake_at { 0.5 } else { 1.0 };
        (throttle, steer)
    }

    /// Race progress used for ranking: laps, then waypoints, then closeness to the next one.
    pub fn progress(&self, track: &Track) -> f32 {
        let n = track.points.len() as f32;
        let wp = (self.next_wp as f32 + n - 1.0) % n; // last reached waypoint index
        self.lap as f32 * n + wp - self.pos.distance(track.points[self.next_wp]) / 1000.0
    }

    /// Draw the car as a small model sitting on the road: it tips forwards, back and sideways with
    /// the slope under each wheel. Drawn with the depth buffer, so walls and hills in front of it
    /// hide it properly.
    pub fn draw(&self, track: &Track, opaque: &mut GMesh, alpha: &mut GMesh) {
        self.draw_on(&|p| track.height_at(p), opaque, alpha);
    }

    /// Draw the car over ground whose height at a point is `ground(p)` (the track, or a flat floor
    /// for the shop's showroom).
    pub fn draw_on(&self, ground: &dyn Fn(Vec2) -> f32, opaque: &mut GMesh, alpha: &mut GMesh) {
        const HALF_LEN: f32 = 14.0;
        const HALF_WID: f32 = 8.0;

        let fwd = vec2(self.angle.cos(), self.angle.sin());
        let side = vec2(-fwd.y, fwd.x);
        let world = |l: f32, w: f32| self.pos + fwd * l + side * w;
        let corners = [
            (HALF_LEN, -HALF_WID),
            (HALF_LEN, HALF_WID),
            (-HALF_LEN, HALF_WID),
            (-HALF_LEN, -HALF_WID),
        ];
        // The car is a rigid model: one frame (forward, across, up) tipped by the car's pitch and
        // roll, so every part tilts together instead of the body being stretched to fit the road.
        let f3 = vec3(fwd.x, fwd.y, self.pitch).normalize();
        let up = f3.cross(vec3(side.x, side.y, self.roll)).normalize();
        let s3 = up.cross(f3);
        let base = self.z.max(ground(self.pos));
        let origin = vec3(self.pos.x, self.pos.y, base);
        // Over a dip or a crest the flat underside can meet the road somewhere other than the
        // middle; lift the car just enough that the wheels never sink into it.
        let mut sink = 0.0f32;
        for l in [-HALF_LEN, -9.0, 0.0, 9.0, HALF_LEN] {
            for w in [-HALF_WID, 0.0, HALF_WID] {
                let q = origin + f3 * l + s3 * w;
                sink = sink.max(ground(vec2(q.x, q.y)) - q.z);
            }
        }
        let lift = vec3(0.0, 0.0, sink + 0.3);
        // The body rides on its springs (`sprung` on); the wheels and what hangs off them do not.
        let sprung = std::cell::Cell::new(false);
        let pt = |l: f32, w: f32, h: f32| {
            let travel = if sprung.get() {
                self.bounce + l * self.bob_pitch + w * self.bob_roll
            } else {
                0.0
            };
            origin + f3 * l + s3 * w + up * (h * 1.3 + travel) + lift
        };
        let paint = |p: Paint, k: f32| -> Color {
            let (r, g, b) = match p {
                Paint::Body => (self.color.r, self.color.g, self.color.b),
                Paint::Trim => (
                    self.color.r * 0.55,
                    self.color.g * 0.55,
                    self.color.b * 0.55,
                ),
                Paint::Dark => (0.12, 0.12, 0.14),
                Paint::Glass => (0.16, 0.24, 0.36),
                Paint::Lamp => (1.0, 0.95, 0.6),
                Paint::Tail => (0.9, 0.1, 0.1),
                Paint::Metal => (0.66, 0.69, 0.74),
                Paint::Rgb(r, g, b) => (r, g, b),
            };
            Color::new((r * k).min(1.0), (g * k).min(1.0), (b * k).min(1.0), 1.0)
        };

        // Shadow, cast away from the light.
        let sh: Vec<Vec3> = corners
            .iter()
            .map(|&(l, w)| {
                let p = world(l, w);
                vec3(p.x + 4.0, p.y + 4.0, ground(p) + 0.6)
            })
            .collect();
        draw_poly(alpha, &sh, Color::new(0.0, 0.0, 0.0, 0.35));

        // One face of a car part. Shaded from its real tilt in 3D against the sun, so a roof, a
        // windscreen and a side all light differently whichever way the car points or leans. Side
        // faces fade darker towards the ground, which also grounds the car on the road.
        // `hint` is roughly which way the face looks outwards; `grad` makes the first two corners
        // (the bottom edge) darker.
        let mut face = |v: [Vec3; 4], p: Paint, hint: Vec3, grad: bool| {
            let mut n = (v[1] - v[0]).cross(v[3] - v[0]);
            if n.length_squared() < 1e-6 {
                n = (v[2] - v[1]).cross(v[0] - v[1]);
            }
            let mut n = n.normalize_or_zero();
            if n.dot(hint) < 0.0 {
                n = -n;
            }
            let sun = vec3(-0.37, -0.46, 0.80).normalize();
            let k = 0.38 + 0.8 * n.dot(sun).max(0.0);
            let low = if grad { 0.6 } else { 1.0 };
            let cols = [
                paint(p, k * low),
                paint(p, k * low),
                paint(p, k),
                paint(p, k),
            ];
            draw_poly_shaded(opaque, &v, &cols);
        };

        // Draw one solid built from cross-sections along the car, each (length position, centre
        // across, half width, bottom, top): the sides, the top and both end caps.
        let mut loft = |secs: &[Sec], sp: Paint, tp: Paint| {
            let n = secs.len();
            for k in 0..n - 1 {
                let (a, b) = (secs[k], secs[k + 1]);
                for s in [-1.0f32, 1.0] {
                    let (wa, wb) = (a.1 + s * a.2, b.1 + s * b.2);
                    face(
                        [
                            pt(a.0, wa, a.3),
                            pt(b.0, wb, b.3),
                            pt(b.0, wb, b.4),
                            pt(a.0, wa, a.4),
                        ],
                        sp,
                        vec3(side.x * s, side.y * s, 0.0),
                        true,
                    );
                }
                // The steep front of a cabin is the windscreen.
                let top = if matches!(sp, Paint::Glass) && (a.4 - b.4).abs() > 1.2 {
                    Paint::Glass
                } else {
                    tp
                };
                face(
                    [
                        pt(a.0, a.1 - a.2, a.4),
                        pt(a.0, a.1 + a.2, a.4),
                        pt(b.0, b.1 + b.2, b.4),
                        pt(b.0, b.1 - b.2, b.4),
                    ],
                    top,
                    vec3(0.0, 0.0, 1.0),
                    false,
                );
            }
            for (s, out) in [(secs[0], -fwd), (secs[n - 1], fwd)] {
                face(
                    [
                        pt(s.0, s.1 - s.2, s.3),
                        pt(s.0, s.1 + s.2, s.3),
                        pt(s.0, s.1 + s.2, s.4),
                        pt(s.0, s.1 - s.2, s.4),
                    ],
                    sp,
                    vec3(out.x, out.y, 0.0),
                    true,
                );
            }
        };

        let (parts, wheels) = model(self.kind);
        let u = self.upgrades;
        // Suspension lifts the body off the wheels; bigger tyres are wider, taller and set wider apart.
        let raise = 0.5 * u.suspension as f32;
        let t = u.tires as f32;
        let wheels = (
            wheels.0,
            wheels.1,
            wheels.2 + 0.25 * t,
            wheels.3 * (1.0 + 0.04 * t),
            wheels.4 * (1.0 + 0.12 * t),
        );
        let (wl_front, wl_back, wc, wr, whw) = wheels;
        let (body_parts, ground_parts) = upgrade_parts(&parts, u, raise, wheels);
        let lifted = |secs: &[Sec]| -> Vec<Sec> {
            secs.iter()
                .map(|&(l, c, w, b, t)| (l, c, w, b + raise, t + raise))
                .collect()
        };
        sprung.set(true);
        for (secs, sp, tp) in parts.iter().chain(&body_parts) {
            loft(&lifted(secs), *sp, *tp);
        }
        sprung.set(false);
        for (secs, sp, tp) in &ground_parts {
            loft(secs, *sp, *tp);
        }
        // Wheels: dark, with chamfered corners so they look round from the side.
        for l in [wl_front, wl_back] {
            for s in [-1.0f32, 1.0] {
                let c = s * wc;
                let (r, d) = (wr, 2.0 * wr);
                loft(
                    &[
                        (l - r, c, whw, r * 0.6, r * 1.4),
                        (l - r * 0.6, c, whw, 0.1, d - 0.1),
                        (l + r * 0.6, c, whw, 0.1, d - 0.1),
                        (l + r, c, whw, r * 0.6, r * 1.4),
                    ],
                    Paint::Dark,
                    Paint::Dark,
                );
            }
        }

        sprung.set(true); // the flame comes out of the body's exhaust
        if self.boosting || self.nitro_timer > 0.0 {
            // Boost upgrades make the flame longer and hotter (orange towards blue).
            let b = u.boost as f32;
            let k = b / MAX_LEVEL as f32;
            let mix = |c: Color, t: Color| {
                Color::new(
                    c.r + (t.r - c.r) * k,
                    c.g + (t.g - c.g) * k,
                    c.b + (t.b - c.b) * k,
                    1.0,
                )
            };
            // Three nested, flickering layers: outer fire, bright middle, white-hot core.
            let layers = [
                (1.0, 1.0, mix(ORANGE, Color::new(0.2, 0.5, 1.0, 1.0))),
                (
                    0.7,
                    0.7,
                    mix(
                        Color::new(1.0, 0.85, 0.2, 1.0),
                        Color::new(0.4, 0.8, 1.0, 1.0),
                    ),
                ),
                (0.4, 0.45, Color::new(1.0, 1.0, 0.95, 1.0)),
            ];
            for (lk, wk, col) in layers {
                let len = (12.0 + 1.5 * b) * lk * rand::gen_range(0.8, 1.25);
                let wid = (5.0 + 0.4 * b) * wk;
                // A teardrop: blunt at the exhaust, pointing back.
                let flame: Vec<Vec3> = (0..8)
                    .map(|j| {
                        let a = j as f32 * std::f32::consts::TAU / 8.0;
                        let t = (1.0 - a.cos()) * 0.5; // 0 at the exhaust, 1 at the tip
                        pt(
                            -HALF_LEN + 1.0 - len * t,
                            0.0,
                            4.0 + raise + wid * a.sin() * (1.0 - t * 0.7),
                        )
                    })
                    .collect();
                draw_poly(opaque, &flame, col);
            }
        }
    }
}

/// One cross-section of a car part: (length position, centre across, half width, bottom, top).
type Sec = (f32, f32, f32, f32, f32);

#[derive(Clone, Copy)]
enum Paint {
    Body,
    Trim,
    Dark,
    Glass,
    Lamp,
    Tail,
    Metal,
    Rgb(f32, f32, f32),
}

type Part = (Vec<Sec>, Paint, Paint);

/// Height of the top of a solid at length position `l` (clamped to its ends).
fn top_at(secs: &[Sec], l: f32) -> f32 {
    for w in secs.windows(2) {
        let (a, b) = (w[0], w[1]);
        if l >= a.0 && l <= b.0 {
            let k = if b.0 > a.0 {
                (l - a.0) / (b.0 - a.0)
            } else {
                1.0
            };
            return a.4 + (b.4 - a.4) * k;
        }
    }
    if l < secs[0].0 {
        secs[0].4
    } else {
        secs[secs.len() - 1].4
    }
}

/// Visible add-ons for a car's upgrades, so you can see what a car has bought. The first list
/// rides on the suspension with the body; the second sits on the wheels (already allowing for the
/// body being raised by `raise`).
fn upgrade_parts(
    parts: &[Part],
    u: Upgrades,
    raise: f32,
    wheels: (f32, f32, f32, f32, f32),
) -> (Vec<Part>, Vec<Part>) {
    use Paint::*;
    let (wl_front, wl_back, wc, wr, whw) = wheels;
    let lv = |n: u32| n as f32;
    let block = |l0: f32, l1: f32, c: f32, hw: f32, lo: f32, hi: f32| {
        vec![(l0, c, hw, lo, hi), (l1, c, hw, lo, hi)]
    };
    let mut body: Vec<Part> = vec![];
    let mut ground: Vec<Part> = vec![];
    let main = &parts[0].0;
    let (b, f) = (main[0], main[main.len() - 1]);
    let all = || parts.iter().flat_map(|(s, _, _)| s.iter().copied());

    // Armor: steel bumpers that get deeper and taller, then side skirts from level 3.
    let bumper = if u.armor > 0 {
        0.6 + 0.4 * lv(u.armor)
    } else {
        0.0
    };
    if u.armor > 0 {
        let hi = 3.0 + 0.35 * lv(u.armor);
        body.push((block(f.0, f.0 + bumper, 0.0, 7.6, 1.6, hi), Metal, Metal));
        body.push((block(b.0 - bumper, b.0, 0.0, 7.6, 1.6, hi), Metal, Metal));
        if u.armor >= 3 {
            let hw = 0.3 + 0.1 * lv(u.armor);
            for s in [-1.0, 1.0] {
                body.push((
                    block(
                        wl_back + wr + 0.5,
                        wl_front - wr - 0.5,
                        s * (8.0 + hw),
                        hw,
                        1.8,
                        4.4,
                    ),
                    Metal,
                    Metal,
                ));
            }
        }
    }

    // Acceleration: exhaust pipes out the back (two, then four), and a blower on the hood from 4.
    if u.accel > 0 {
        let a = lv(u.accel);
        let back = b.0 - bumper - 0.8 - 0.3 * a;
        let offsets: &[f32] = if u.accel >= 3 { &[2.4, 4.0] } else { &[3.0] };
        for &o in offsets {
            for s in [-1.0, 1.0] {
                body.push((block(back, b.0 + 1.0, s * o, 0.55, 2.4, 3.5), Metal, Dark));
            }
        }
        if u.accel >= 4 {
            let top = top_at(main, 9.0);
            body.push((
                block(7.0, 10.5, 0.0, 1.7, top - 0.3, top + 1.6 + 0.3 * a),
                Metal,
                Dark,
            ));
        }
    }

    // Top speed: a rear wing above the roofline at the back, taller and wider each level.
    if u.top_speed > 0 {
        let t = lv(u.top_speed);
        let base = all()
            .filter(|s| s.0 <= -10.0)
            .map(|s| s.4)
            .fold(b.4, f32::max);
        let h = base + 1.6 + 0.4 * t;
        let span = 5.5 + 0.5 * t;
        for s in [-1.0, 1.0] {
            body.push((block(-12.8, -12.0, s * 3.0, 0.35, b.4 - 0.5, h), Dark, Dark));
        }
        body.push((
            vec![
                (-14.0 - 0.2 * t, 0.0, span, h, h + 0.5),
                (-11.0, 0.0, span, h + 0.3, h + 0.9),
            ],
            Rgb(0.35, 0.65, 1.0),
            Rgb(0.35, 0.65, 1.0),
        ));
    }

    // Nitro: one red bottle per level strapped along the roof.
    if u.nitro > 0 {
        let cabin = &parts[1.min(parts.len() - 1)].0;
        let mid = (cabin[0].0 + cabin[cabin.len() - 1].0) / 2.0;
        let top = cabin.iter().map(|s| s.4).fold(0.0, f32::max);
        let n = u.nitro as usize;
        for i in 0..n {
            let c = (i as f32 - (n as f32 - 1.0) / 2.0) * 1.5;
            let r = 0.6;
            body.push((
                vec![
                    (mid - 2.6, c, r * 0.6, top, top + 0.9),
                    (mid - 2.2, c, r, top, top + 1.3),
                    (mid + 2.2, c, r, top, top + 1.3),
                    (mid + 2.6, c, r * 0.6, top, top + 0.9),
                ],
                Rgb(1.0, 0.35, 0.2),
                Rgb(1.0, 0.45, 0.25),
            ));
        }
    }

    // Boost: a cyan racing stripe down the middle of the body, wider each level.
    if u.boost > 0 {
        let hw = 0.4 + 0.35 * lv(u.boost);
        let stripe: Vec<Sec> = main
            .iter()
            .map(|s| (s.0, 0.0, hw.min(s.2), s.4, s.4 + 0.12))
            .collect();
        let cyan = Rgb(0.3, 0.9, 0.95);
        body.push((stripe, cyan, cyan));
    }

    // Tyres: shiny hubcaps on the outside of the (already bigger) wheels.
    if u.tires > 0 {
        let k = 0.3 + 0.06 * lv(u.tires);
        for l in [wl_front, wl_back] {
            for s in [-1.0, 1.0] {
                ground.push((
                    block(
                        l - wr * k * 1.4,
                        l + wr * k * 1.4,
                        s * (wc + whw),
                        0.15,
                        wr - wr * k * 1.4,
                        wr + wr * k * 1.4,
                    ),
                    Metal,
                    Metal,
                ));
            }
        }
    }

    // Suspension: purple coil struts showing in the gap between wheel and raised body.
    if u.suspension > 0 {
        for l in [wl_front, wl_back] {
            for s in [-1.0, 1.0] {
                ground.push((
                    block(
                        l - 0.7,
                        l + 0.7,
                        s * (wc - whw - 0.5),
                        0.5,
                        wr * 0.8,
                        2.5 + raise,
                    ),
                    Rgb(0.75, 0.5, 1.0),
                    Rgb(0.75, 0.5, 1.0),
                ));
            }
        }
    }

    // Traction: mud flaps behind the rear wheels, then the front ones too from level 3.
    if u.traction > 0 {
        let hi = 2.6 + raise + 0.3 * lv(u.traction);
        let axles: &[f32] = if u.traction >= 3 {
            &[wl_back, wl_front]
        } else {
            &[wl_back]
        };
        for &l in axles {
            for s in [-1.0, 1.0] {
                let l0 = l - wr - 0.9;
                ground.push((
                    block(l0, l0 + 0.45, s * wc, whw + 0.3, 0.4, hi),
                    Dark,
                    Rgb(0.85, 0.6, 0.35),
                ));
            }
        }
    }

    (body, ground)
}

/// How many different car designs there are.
pub const KINDS: usize = 5;

/// One solid of a car: cross-sections, side paint, top paint.
type Solid = (Vec<Sec>, Paint, Paint);
/// Wheel layout: front position, rear position, distance from centre, radius, half width.
type Wheels = (f32, f32, f32, f32, f32);

/// The shape of each kind of car: solids (cross-sections, side paint, top paint) and the wheels
/// (front position, rear position, distance from centre, radius, half width). The car is about 28
/// long and 16 wide, facing +length.
fn model(kind: usize) -> (Vec<Solid>, Wheels) {
    use Paint::*;
    let mut p: Vec<Solid> = vec![];

    let wheels = match kind % KINDS {
        // Sports coupe: low, wide, with a swooping cabin and a rear wing.
        0 => {
            p.push((
                vec![
                    (-14.0, 0.0, 7.0, 2.0, 5.0),
                    (-10.0, 0.0, 8.0, 2.0, 6.0),
                    (7.0, 0.0, 8.0, 2.0, 6.0),
                    (14.0, 0.0, 6.5, 2.5, 3.8),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-8.0, 0.0, 6.0, 6.0, 6.0),
                    (-5.0, 0.0, 5.5, 6.0, 9.0),
                    (1.0, 0.0, 5.0, 6.0, 9.0),
                    (5.5, 0.0, 6.0, 6.0, 6.0),
                ],
                Glass,
                Body,
            ));
            p.push((
                vec![(-14.0, 0.0, 8.0, 7.6, 8.2), (-11.0, 0.0, 8.0, 7.6, 8.2)],
                Trim,
                Trim,
            ));
            for s in [-1.0, 1.0] {
                p.push((
                    vec![
                        (-13.0, s * 5.5, 0.6, 5.0, 7.6),
                        (-12.0, s * 5.5, 0.6, 5.0, 7.6),
                    ],
                    Dark,
                    Dark,
                ));
            }
            (9.0, -9.0, 8.4, 3.0, 1.8)
        }
        // Pickup truck: tall cab at the front, open bed behind it.
        1 => {
            p.push((
                vec![
                    (-14.0, 0.0, 8.0, 2.0, 4.0),
                    (-2.0, 0.0, 8.0, 2.0, 4.0),
                    (-2.0, 0.0, 8.0, 2.0, 5.2),
                    (14.0, 0.0, 8.0, 2.0, 4.4),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-3.0, 0.0, 7.0, 5.2, 9.8),
                    (3.0, 0.0, 7.0, 5.2, 9.8),
                    (7.0, 0.0, 7.0, 5.2, 5.4),
                ],
                Glass,
                Body,
            ));
            for s in [-1.0, 1.0] {
                p.push((
                    vec![
                        (-14.0, s * 7.2, 0.8, 4.0, 6.4),
                        (-3.0, s * 7.2, 0.8, 4.0, 6.4),
                    ],
                    Trim,
                    Trim,
                ));
            }
            p.push((
                vec![(-14.0, 0.0, 8.0, 4.0, 6.4), (-13.2, 0.0, 8.0, 4.0, 6.4)],
                Trim,
                Trim,
            ));
            (9.0, -9.0, 8.4, 3.6, 2.0)
        }
        // Hatchback: short, boxy and upright.
        2 => {
            p.push((
                vec![
                    (-13.5, 0.0, 7.5, 2.0, 5.5),
                    (11.0, 0.0, 7.5, 2.0, 5.5),
                    (14.0, 0.0, 7.0, 2.0, 4.4),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-12.5, 0.0, 7.0, 5.5, 6.5),
                    (-11.0, 0.0, 6.8, 5.5, 10.2),
                    (1.0, 0.0, 6.8, 5.5, 10.2),
                    (6.0, 0.0, 7.0, 5.5, 5.8),
                ],
                Glass,
                Body,
            ));
            (9.0, -9.0, 8.0, 2.8, 1.7)
        }
        // Open-wheel racer: narrow body, big wings, exposed wheels.
        3 => {
            p.push((
                vec![
                    (-9.0, 0.0, 3.2, 3.0, 6.0),
                    (0.0, 0.0, 3.2, 3.0, 6.5),
                    (10.0, 0.0, 2.6, 3.0, 4.5),
                    (15.0, 0.0, 1.6, 3.0, 3.6),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-5.0, 0.0, 2.4, 6.0, 6.0),
                    (-3.0, 0.0, 2.2, 6.0, 8.4),
                    (1.0, 0.0, 2.2, 6.0, 8.4),
                    (3.0, 0.0, 2.4, 6.0, 6.0),
                ],
                Dark,
                Dark,
            ));
            p.push((
                vec![(13.5, 0.0, 9.0, 2.5, 3.6), (15.5, 0.0, 9.0, 2.5, 3.6)],
                Trim,
                Trim,
            ));
            p.push((
                vec![(-14.0, 0.0, 8.0, 7.0, 8.6), (-11.0, 0.0, 8.0, 7.0, 8.6)],
                Trim,
                Trim,
            ));
            p.push((
                vec![(-13.0, 0.0, 0.8, 3.0, 7.0), (-12.0, 0.0, 0.8, 3.0, 7.0)],
                Dark,
                Dark,
            ));
            p.push((
                vec![(8.6, 0.0, 8.0, 3.2, 4.2), (9.4, 0.0, 8.0, 3.2, 4.2)],
                Dark,
                Dark,
            ));
            p.push((
                vec![(-9.4, 0.0, 8.0, 3.2, 4.2), (-8.6, 0.0, 8.0, 3.2, 4.2)],
                Dark,
                Dark,
            ));
            (9.0, -9.0, 8.8, 3.4, 2.2)
        }
        // Muscle car: long hood with a scoop, small cabin set back, ducktail spoiler.
        _ => {
            p.push((
                vec![
                    (-14.0, 0.0, 8.0, 2.0, 6.0),
                    (-3.0, 0.0, 8.0, 2.0, 6.4),
                    (13.0, 0.0, 8.0, 2.0, 5.2),
                    (14.5, 0.0, 7.5, 2.5, 4.0),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-9.0, 0.0, 7.0, 6.4, 6.4),
                    (-6.5, 0.0, 6.2, 6.4, 9.6),
                    (-2.0, 0.0, 6.2, 6.4, 9.6),
                    (1.5, 0.0, 7.0, 6.4, 6.4),
                ],
                Glass,
                Body,
            ));
            p.push((
                vec![(3.0, 0.0, 3.0, 5.9, 7.4), (8.0, 0.0, 3.0, 5.6, 7.0)],
                Dark,
                Dark,
            ));
            p.push((
                vec![(-14.0, 0.0, 7.5, 6.0, 6.6), (-12.0, 0.0, 7.5, 6.0, 6.8)],
                Trim,
                Trim,
            ));
            (9.5, -9.5, 8.4, 3.2, 1.9)
        }
    };
    if kind % KINDS != 3 {
        // Headlights and tail lights on the first solid's ends.
        let body = &p[0].0;
        let (b, f) = (body[0], body[body.len() - 1]);
        for s in [-1.0, 1.0] {
            p.push((
                vec![
                    (f.0 - 0.6, s * 5.0, 1.6, f.4 - 1.8, f.4 - 0.5),
                    (f.0 + 0.1, s * 5.0, 1.6, f.4 - 1.8, f.4 - 0.5),
                ],
                Lamp,
                Lamp,
            ));
            p.push((
                vec![
                    (b.0 - 0.1, s * 5.0, 1.8, b.4 - 2.0, b.4 - 0.8),
                    (b.0 + 0.6, s * 5.0, 1.8, b.4 - 2.0, b.4 - 0.8),
                ],
                Tail,
                Tail,
            ));
        }
    }
    (p, wheels)
}

/// Knock cars into each other: each car is two overlapping circles (nose and tail). Overlaps are
/// pushed apart and the cars swap momentum, so a hit from behind shoves the car in front forwards,
/// a side hit throws it sideways and an off-centre hit sets it spinning. Returns where cars hit
/// and how hard.
pub fn collide(cars: &mut [Car]) -> Vec<(Vec2, f32)> {
    const R: f32 = 8.5;
    let mut hits = vec![];
    for i in 0..cars.len() {
        for j in (i + 1)..cars.len() {
            if cars[i].pos.distance(cars[j].pos) > 40.0 || (cars[i].z - cars[j].z).abs() > 8.0 {
                continue;
            }
            let circles = |c: &Car| {
                let f = vec2(c.angle.cos(), c.angle.sin());
                [c.pos + f * 6.0, c.pos - f * 6.0]
            };
            let (ci, cj) = (circles(&cars[i]), circles(&cars[j]));
            let mut deepest: Option<(Vec2, f32, Vec2)> = None;
            for a in ci {
                for b in cj {
                    let d = b - a;
                    let len = d.length();
                    let overlap = 2.0 * R - len;
                    if len > 0.001 && overlap > 0.0 && deepest.is_none_or(|x| overlap > x.1) {
                        deepest = Some((d / len, overlap, (a + b) / 2.0));
                    }
                }
            }
            if let Some((n, overlap, at)) = deepest {
                cars[i].pos -= n * overlap * 0.5;
                cars[j].pos += n * overlap * 0.5;
                let approach = (cars[j].velocity() - cars[i].velocity()).dot(n);
                if approach < 0.0 {
                    let dv = n * (-approach * 0.8); // equal masses, a lively bounce
                    cars[i].shove(-dv, at);
                    cars[j].shove(dv, at);
                    hits.push((at, -approach));
                }
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::WHITE;

    fn car_at(pos: Vec2, angle: f32) -> Car {
        Car::new(pos, angle, WHITE, false, Upgrades::default())
    }

    #[test]
    fn upgrades_round_trip_and_cap() {
        let a = [0, 1, 2, 3, 4, 5, 0, 1];
        assert_eq!(Upgrades::from_array(a).to_array(), a);
        let mut u = Upgrades::default();
        for _ in 0..MAX_LEVEL + 3 {
            u.add(2);
        }
        assert_eq!(u.get(2), MAX_LEVEL, "levels stop at the maximum");
        assert_eq!(u.tires, MAX_LEVEL);
        assert_eq!(u.get(0), 0, "other upgrades are untouched");
    }

    #[test]
    fn upgrades_make_the_car_faster() {
        let base = car_at(Vec2::ZERO, 0.0);
        let u = Upgrades {
            top_speed: 3,
            ..Default::default()
        };
        let fast = Car::new(Vec2::ZERO, 0.0, WHITE, false, u);
        assert!(fast.top_speed() > base.top_speed());
    }

    #[test]
    fn braking_stops_at_zero() {
        let mut c = car_at(Vec2::ZERO, 0.0);
        c.speed = 50.0;
        c.brake(1.0);
        assert_eq!(c.speed, 0.0);
        c.air = true;
        c.speed = 50.0;
        c.brake(1.0);
        assert_eq!(c.speed, 50.0, "no braking in the air");
    }

    #[test]
    fn nitro_burns_down_and_runs_out() {
        let mut c = car_at(Vec2::ZERO, 0.0);
        let full = c.nitro_charges();
        assert!(full > 0.0);
        assert!(c.burn_nitro(0.5));
        assert!(c.nitro_charges() < full);
        while c.burn_nitro(1.0) {}
        assert_eq!(c.nitro_fuel, 0.0);
        assert!(!c.burn_nitro(0.1), "an empty tank gives no boost");
        c.use_nitro();
        assert_eq!(
            c.nitro_burst, 0.0,
            "AI cannot start a burst on an empty tank"
        );
    }

    #[test]
    fn shove_from_behind_adds_speed() {
        let mut c = car_at(Vec2::ZERO, 0.0);
        c.speed = 10.0;
        c.shove(vec2(20.0, 0.0), c.pos);
        assert!((c.speed - 30.0).abs() < 1e-3);
        assert!(c.knock.length() < 1e-3);
        assert_eq!(
            c.spin, 0.0,
            "a hit through the centre does not spin the car"
        );
    }

    #[test]
    fn collide_pushes_overlapping_cars_apart() {
        let mut cars = vec![car_at(vec2(0.0, 0.0), 0.0), car_at(vec2(14.0, 0.0), 0.0)];
        cars[0].speed = 100.0; // rear car runs into the one in front
        let before = cars[0].pos.distance(cars[1].pos);
        let hits = collide(&mut cars);
        assert_eq!(hits.len(), 1);
        assert!(cars[0].pos.distance(cars[1].pos) > before);
        assert!(cars[1].speed > 0.0, "the car in front is shoved forwards");
        assert!(cars[0].speed < 100.0, "the car behind loses speed");
    }

    #[test]
    fn collide_ignores_distant_and_airborne_cars() {
        let mut far = vec![car_at(vec2(0.0, 0.0), 0.0), car_at(vec2(100.0, 0.0), 0.0)];
        assert!(collide(&mut far).is_empty());
        let mut above = vec![car_at(vec2(0.0, 0.0), 0.0), car_at(vec2(5.0, 0.0), 0.0)];
        above[1].z = 20.0;
        assert!(collide(&mut above).is_empty());
    }
}
