//! Touch controls: a floating joystick on the left, brake and nitro buttons on the right, a pause
//! button, and pinch to zoom the race camera. Like gamepads, they are folded into the keyboard
//! input the game logic reads (see `input.rs`); this module only decides which keys are held.
//! Everything here is in window pixels, so it is plain, testable logic with no Bevy systems.

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

/// Is this a touch device? In the browser: the main pointer is a finger (phones and tablets, not
/// a desktop with a mouse). Native builds start without them; a touchscreen turns them on once a
/// finger touches it.
#[cfg(target_arch = "wasm32")]
pub fn touch_device() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(pointer: coarse)").ok().flatten())
        .is_some_and(|m| m.matches())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn touch_device() -> bool {
    false
}

/// How far the joystick must lean (0..1 of its radius) to steer.
const STEER_DEAD: f32 = 0.3;

/// One finger on the screen this frame.
#[derive(Clone, Copy, Debug)]
pub struct Finger {
    pub id: u64,
    pub pos: Vec2,
    /// It touched down this frame.
    pub started: bool,
}

/// Where the on-screen controls sit for a window of `w` x `h` pixels.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub w: f32,
    pub h: f32,
}

impl Layout {
    /// Radius of the big buttons.
    pub fn r(&self) -> f32 {
        (self.w.min(self.h) * 0.09).clamp(32.0, 64.0)
    }

    /// Joystick travel (distance from where the thumb landed to a full lean).
    pub fn stick_radius(&self) -> f32 {
        self.r() * 1.6
    }

    /// (centre, radius) of the brake button.
    pub fn brake(&self) -> (Vec2, f32) {
        let r = self.r();
        (Vec2::new(self.w - 3.6 * r, self.h - 1.6 * r), r)
    }

    /// (centre, radius) of the nitro button.
    pub fn boost(&self) -> (Vec2, f32) {
        let r = self.r();
        (Vec2::new(self.w - 1.6 * r, self.h - 3.4 * r), r)
    }

    /// (centre, radius) of the pause / back button in the top-right corner.
    pub fn pause(&self) -> (Vec2, f32) {
        let r = self.r() * 0.6;
        (Vec2::new(self.w - 1.4 * r, 1.4 * r), r)
    }

    /// Centre of the joystick when it is fixed in the bottom-left corner.
    pub fn fixed_stick(&self) -> Vec2 {
        let r = self.r();
        Vec2::new(2.6 * r, self.h - 2.2 * r)
    }

    /// A thumb landing here starts the joystick: anywhere on the left of the screen (below the
    /// top), or on the fixed joystick.
    fn stick_zone(&self, p: Vec2, fixed: bool) -> bool {
        if fixed {
            p.distance(self.fixed_stick()) <= self.stick_radius() * 1.3
        } else {
            p.x < self.w * 0.45 && p.y > self.h * 0.2
        }
    }
}

fn hit((c, r): (Vec2, f32), p: Vec2) -> bool {
    // A little forgiving: fingers are bigger than a button's edge.
    p.distance(c) <= r * 1.25
}

/// What the touch controls want this frame.
#[derive(Default)]
pub struct Output {
    /// Keys to hold.
    pub held: HashSet<KeyCode>,
    /// Keys to tap once.
    pub taps: Vec<KeyCode>,
    /// Multiply the camera zoom by this (pinch); 1.0 when not pinching.
    pub zoom: f32,
    /// A finger touched down on the game (not on a control): a click for the menus.
    pub tap: Option<Vec2>,
}

/// The touch controls' state between frames.
#[derive(Default)]
pub struct TouchControls {
    /// Joystick finger and where it landed.
    pub stick: Option<(u64, Vec2)>,
    /// Joystick lean, -1..1 per axis (y down).
    pub lean: Vec2,
    pub brake: Option<u64>,
    pub boost: Option<u64>,
    /// Fingers that landed on the pause button (ignored afterwards).
    consumed: HashSet<u64>,
    /// Distance between the two pinching fingers last frame.
    pinch: Option<f32>,
    /// A finger has been seen: show the controls and drive with automatic gas.
    pub seen: bool,
    /// Direction steering instead of wheel steering: the car turns towards where the joystick is
    /// pushed and only accelerates while it is pushed (Options > Touch > Steering).
    pub direction: bool,
    /// The player's car heading in radians (screen coordinates, y down), for direction steering.
    pub heading: f32,
}

/// How far the joystick must be pushed (0..1) to drive in direction mode.
const DIR_DEAD: f32 = 0.25;
/// Heading error (radians) within which the car is considered to point the right way.
const DIR_TOLERANCE: f32 = 0.12;

impl TouchControls {
    /// Process this frame's fingers. `racing`: the car is under the player's control (controls
    /// show and drive); `gas`: the race is on (not the countdown), so the car accelerates by itself; `fixed`: the
    /// joystick sits in its corner instead of appearing under the thumb.
    pub fn update(
        &mut self,
        layout: Layout,
        fingers: &[Finger],
        racing: bool,
        gas: bool,
        fixed: bool,
    ) -> Output {
        let mut out = Output {
            zoom: 1.0,
            ..default()
        };
        let live: HashSet<u64> = fingers.iter().map(|f| f.id).collect();
        self.consumed.retain(|id| live.contains(id));
        for slot in [&mut self.brake, &mut self.boost] {
            if slot.is_some_and(|id| !live.contains(&id)) {
                *slot = None;
            }
        }
        if self.stick.is_some_and(|(id, _)| !live.contains(&id)) {
            self.stick = None;
        }
        if !fingers.is_empty() {
            self.seen = true;
        }

        for f in fingers.iter().filter(|f| f.started) {
            if hit(layout.pause(), f.pos) {
                self.consumed.insert(f.id);
                out.taps.push(KeyCode::Escape);
            } else if racing && hit(layout.brake(), f.pos) && self.brake.is_none() {
                self.brake = Some(f.id);
            } else if racing && hit(layout.boost(), f.pos) && self.boost.is_none() {
                self.boost = Some(f.id);
            } else if racing && layout.stick_zone(f.pos, fixed) && self.stick.is_none() {
                let origin = if fixed { layout.fixed_stick() } else { f.pos };
                self.stick = Some((f.id, origin));
            } else {
                out.tap = Some(f.pos);
            }
        }
        if !racing {
            self.brake = None;
            self.boost = None;
            self.stick = None;
        }

        // Joystick lean.
        self.lean = Vec2::ZERO;
        if let Some((id, origin)) = self.stick {
            if let Some(f) = fingers.iter().find(|f| f.id == id) {
                self.lean = ((f.pos - origin) / layout.stick_radius()).clamp_length_max(1.0);
            }
        }

        // Pinch: exactly two fingers that are not on a control.
        let free: Vec<&Finger> = fingers
            .iter()
            .filter(|f| {
                !self.consumed.contains(&f.id)
                    && self.brake != Some(f.id)
                    && self.boost != Some(f.id)
                    && self.stick.map(|s| s.0) != Some(f.id)
            })
            .collect();
        if let [a, b] = free[..] {
            let d = a.pos.distance(b.pos);
            if let Some(prev) = self.pinch.filter(|p| *p > 1.0) {
                out.zoom = (d / prev).clamp(0.5, 2.0);
            }
            self.pinch = Some(d);
        } else {
            self.pinch = None;
        }

        if racing {
            let pushed = self.lean.length() > DIR_DEAD;
            if self.direction {
                // Turn the shortest way towards the pushed direction.
                if pushed {
                    let want = self.lean.y.atan2(self.lean.x);
                    let diff = (want - self.heading + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    if diff > DIR_TOLERANCE {
                        out.held.insert(KeyCode::ArrowRight);
                    } else if diff < -DIR_TOLERANCE {
                        out.held.insert(KeyCode::ArrowLeft);
                    }
                }
            } else {
                if self.lean.x < -STEER_DEAD {
                    out.held.insert(KeyCode::ArrowLeft);
                }
                if self.lean.x > STEER_DEAD {
                    out.held.insert(KeyCode::ArrowRight);
                }
            }
            if gas && self.seen && (!self.direction || pushed) {
                out.held.insert(KeyCode::ArrowUp);
            }
            if self.brake.is_some() {
                out.held.insert(KeyCode::ArrowDown);
                out.held.remove(&KeyCode::ArrowUp);
            }
            if self.boost.is_some() {
                out.held.insert(KeyCode::ShiftLeft);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Layout = Layout { w: 800.0, h: 400.0 };

    fn f(id: u64, x: f32, y: f32, started: bool) -> Finger {
        Finger {
            id,
            pos: Vec2::new(x, y),
            started,
        }
    }

    #[test]
    fn joystick_steers_and_gas_is_automatic() {
        let mut t = TouchControls::default();
        let o = t.update(L, &[f(1, 100.0, 250.0, true)], true, true, false);
        assert!(
            o.held.contains(&KeyCode::ArrowUp),
            "gas is automatic once touching"
        );
        assert!(!o.held.contains(&KeyCode::ArrowLeft) && !o.held.contains(&KeyCode::ArrowRight));
        let o = t.update(L, &[f(1, 180.0, 250.0, false)], true, true, false);
        assert!(o.held.contains(&KeyCode::ArrowRight));
        let o = t.update(L, &[f(1, 20.0, 250.0, false)], true, true, false);
        assert!(o.held.contains(&KeyCode::ArrowLeft));
        let o = t.update(L, &[], true, true, false);
        assert!(
            !o.held.contains(&KeyCode::ArrowLeft),
            "letting go straightens the wheel"
        );
        assert!(t.stick.is_none());
    }

    #[test]
    fn direction_joystick_turns_towards_the_push_and_gas_needs_a_push() {
        let mut t = TouchControls {
            direction: true,
            heading: 0.0, // car points right
            ..default()
        };
        let o = t.update(L, &[f(1, 100.0, 250.0, true)], true, true, false);
        assert!(!o.held.contains(&KeyCode::ArrowUp), "no push, no gas");
        // Push down (screen y grows): the car, pointing right, must turn right (clockwise).
        let o = t.update(L, &[f(1, 100.0, 330.0, false)], true, true, false);
        assert!(o.held.contains(&KeyCode::ArrowUp));
        assert!(o.held.contains(&KeyCode::ArrowRight));
        // Push up: turn left.
        let o = t.update(L, &[f(1, 100.0, 170.0, false)], true, true, false);
        assert!(o.held.contains(&KeyCode::ArrowLeft));
        // Pushing the way the car already points: straight on.
        let o = t.update(L, &[f(1, 180.0, 250.0, false)], true, true, false);
        assert!(!o.held.contains(&KeyCode::ArrowLeft) && !o.held.contains(&KeyCode::ArrowRight));
        assert!(o.held.contains(&KeyCode::ArrowUp));
    }

    #[test]
    fn fixed_joystick_only_grabs_its_corner() {
        let mut t = TouchControls::default();
        // Left side, but away from the corner stick: not a joystick.
        let o = t.update(L, &[f(1, 150.0, 120.0, true)], true, true, true);
        assert!(t.stick.is_none() && o.tap.is_some());
        let c = L.fixed_stick();
        t.update(L, &[f(2, c.x + 5.0, c.y, true)], true, true, true);
        assert_eq!(
            t.stick,
            Some((2, c)),
            "leans are measured from the fixed centre"
        );
        let o = t.update(L, &[f(2, c.x + 60.0, c.y, false)], true, true, true);
        assert!(o.held.contains(&KeyCode::ArrowRight));
    }

    #[test]
    fn brake_and_boost_buttons() {
        let mut t = TouchControls::default();
        let (b, _) = L.brake();
        let (n, _) = L.boost();
        let o = t.update(
            L,
            &[f(1, b.x, b.y, true), f(2, n.x, n.y, true)],
            true,
            true,
            false,
        );
        assert!(o.held.contains(&KeyCode::ArrowDown));
        assert!(!o.held.contains(&KeyCode::ArrowUp), "braking lifts the gas");
        assert!(o.held.contains(&KeyCode::ShiftLeft));
        let o = t.update(L, &[f(2, n.x, n.y, false)], true, true, false);
        assert!(!o.held.contains(&KeyCode::ArrowDown));
        assert!(o.held.contains(&KeyCode::ShiftLeft));
    }

    #[test]
    fn pause_button_taps_escape_once() {
        let mut t = TouchControls::default();
        let (p, _) = L.pause();
        let o = t.update(L, &[f(1, p.x, p.y, true)], false, false, false);
        assert_eq!(o.taps, vec![KeyCode::Escape]);
        assert!(o.tap.is_none(), "not also a menu click");
        let o = t.update(L, &[f(1, p.x, p.y, false)], false, false, false);
        assert!(o.taps.is_empty());
    }

    #[test]
    fn two_free_fingers_pinch_to_zoom() {
        let mut t = TouchControls::default();
        let mid = |d: f32| [f(1, 600.0 - d, 100.0, false), f(2, 600.0 + d, 100.0, false)];
        let o = t.update(
            L,
            &[f(1, 550.0, 100.0, true), f(2, 650.0, 100.0, true)],
            true,
            true,
            false,
        );
        assert_eq!(o.zoom, 1.0, "no change on the first frame");
        let o = t.update(L, &mid(100.0), true, true, false);
        assert!(
            (o.zoom - 2.0).abs() < 1e-3,
            "fingers twice as far apart zoom in 2x"
        );
        let o = t.update(L, &mid(50.0), true, true, false);
        assert!((o.zoom - 0.5).abs() < 1e-3);
    }

    #[test]
    fn taps_outside_a_race_click_and_do_not_drive() {
        let mut t = TouchControls::default();
        let o = t.update(L, &[f(1, 100.0, 250.0, true)], false, false, false);
        assert_eq!(o.tap, Some(Vec2::new(100.0, 250.0)));
        assert!(o.held.is_empty() && t.stick.is_none());
    }
}
