//! Folds WASD and gamepads into the keyboard input the game logic reads, so every screen gets
//! the extra controls without knowing about them.

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

/// How far a stick must lean to count as a direction.
const STICK: f32 = 0.5;

/// The merged input, kept between frames so `just_pressed` works on it.
#[derive(Default)]
pub struct Merged {
    pub keys: ButtonInput<KeyCode>,
    /// Left-stick direction (as -1/0/1 per axis) last frame, to turn stick flicks into menu presses.
    stick: IVec2,
}

impl Merged {
    /// Rebuild the merged input from this frame's keyboard, gamepads and touch controls. `racing` picks the
    /// driving layout for the pads (held buttons); otherwise they navigate menus (single presses).
    pub fn update<'a>(
        &mut self,
        real: &ButtonInput<KeyCode>,
        pads: impl Iterator<Item = &'a Gamepad>,
        racing: bool,
        touch: (&HashSet<KeyCode>, &[KeyCode]),
    ) {
        self.keys.clear();
        let mut held: HashSet<KeyCode> = real.get_pressed().copied().collect();
        let mut taps: Vec<KeyCode> = real.get_just_pressed().copied().collect();
        // Touch controls (see `touch.rs`) hold and tap keys just like the keyboard.
        held.extend(touch.0.iter().copied());
        taps.extend(touch.1.iter().copied());

        // WASD mirrors the arrow keys.
        for (from, to) in [
            (KeyCode::KeyW, KeyCode::ArrowUp),
            (KeyCode::KeyA, KeyCode::ArrowLeft),
            (KeyCode::KeyS, KeyCode::ArrowDown),
            (KeyCode::KeyD, KeyCode::ArrowRight),
        ] {
            if real.pressed(from) {
                held.insert(to);
            }
            if real.just_pressed(from) {
                taps.push(to);
            }
        }

        let mut stick = IVec2::ZERO;
        for pad in pads {
            let s = pad.left_stick();
            let d = pad.dpad();
            let dir = |v: f32| (v > STICK) as i32 - (v < -STICK) as i32;
            // Whichever of stick and d-pad is pushed; pushing them opposite ways cancels out.
            let x = (dir(s.x) + dir(d.x)).clamp(-1, 1);
            stick += IVec2::new(x, (dir(s.y) + dir(d.y)).clamp(-1, 1));
            if pad.just_pressed(GamepadButton::Start) {
                taps.push(KeyCode::Escape);
            }
            if racing {
                let gas = pad.pressed(GamepadButton::South)
                    || pad.get(GamepadButton::RightTrigger2).unwrap_or(0.0) > 0.2;
                let brake = pad.pressed(GamepadButton::East)
                    || pad.pressed(GamepadButton::West)
                    || pad.get(GamepadButton::LeftTrigger2).unwrap_or(0.0) > 0.2;
                let pairs = [
                    (gas, KeyCode::ArrowUp),
                    (brake, KeyCode::ArrowDown),
                    (x < 0, KeyCode::ArrowLeft),
                    (x > 0, KeyCode::ArrowRight),
                    (pad.pressed(GamepadButton::North), KeyCode::ShiftLeft),
                    (pad.pressed(GamepadButton::RightTrigger), KeyCode::Equal),
                    (pad.pressed(GamepadButton::LeftTrigger), KeyCode::Minus),
                ];
                for (on, key) in pairs {
                    if on {
                        held.insert(key);
                    }
                }
            } else {
                if pad.just_pressed(GamepadButton::South) {
                    taps.push(KeyCode::Enter);
                }
                if pad.just_pressed(GamepadButton::East) {
                    taps.push(KeyCode::Escape);
                }
            }
        }
        // Menus: a stick or d-pad push moves the selection once, like an arrow key tap.
        let stick = stick.clamp(IVec2::splat(-1), IVec2::ONE);
        if !racing {
            let edges = [
                (stick.x < 0 && self.stick.x >= 0, KeyCode::ArrowLeft),
                (stick.x > 0 && self.stick.x <= 0, KeyCode::ArrowRight),
                (stick.y > 0 && self.stick.y <= 0, KeyCode::ArrowUp),
                (stick.y < 0 && self.stick.y >= 0, KeyCode::ArrowDown),
            ];
            for (on, key) in edges {
                if on {
                    taps.push(key);
                }
            }
        }
        self.stick = stick;

        let stale: Vec<KeyCode> = self
            .keys
            .get_pressed()
            .filter(|k| !held.contains(*k))
            .copied()
            .collect();
        for k in stale {
            self.keys.release(k);
        }
        for &k in &held {
            self.keys.press(k);
        }
        // Taps that are not held (a key pressed and released within the frame, or a pad tap)
        // still register as just pressed.
        for k in taps {
            if !held.contains(&k) {
                self.keys.press(k);
                self.keys.release(k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasd_mirrors_arrows_and_taps_register_once() {
        let mut real = ButtonInput::default();
        let mut m = Merged::default();
        real.press(KeyCode::KeyW);
        m.update(&real, std::iter::empty(), true, (&HashSet::new(), &[]));
        assert!(m.keys.pressed(KeyCode::ArrowUp));
        assert!(m.keys.just_pressed(KeyCode::ArrowUp));
        real.clear();
        m.update(&real, std::iter::empty(), true, (&HashSet::new(), &[]));
        assert!(m.keys.pressed(KeyCode::ArrowUp));
        assert!(!m.keys.just_pressed(KeyCode::ArrowUp));
        real.release(KeyCode::KeyW);
        real.clear();
        m.update(&real, std::iter::empty(), true, (&HashSet::new(), &[]));
        assert!(!m.keys.pressed(KeyCode::ArrowUp));
        // A key pressed and released within one frame is still seen as just pressed.
        real.press(KeyCode::Enter);
        real.release(KeyCode::Enter);
        m.update(&real, std::iter::empty(), false, (&HashSet::new(), &[]));
        assert!(m.keys.just_pressed(KeyCode::Enter));
        assert!(!m.keys.pressed(KeyCode::Enter));
    }
}
