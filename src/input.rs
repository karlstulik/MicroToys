//! Folds WASD and gamepads into the keyboard input the game logic reads, so every screen gets
//! the extra controls without knowing about them.

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

/// How far a stick must lean to count as a direction.
const STICK: f32 = 0.5;

/// The driving actions whose keys can be changed in Options > Controls.
pub const ACTIONS: [&str; 7] = [
    "Gas", "Brake", "Steer left", "Steer right", "Nitro", "Zoom in", "Zoom out",
];

/// Number of key sets: player 1 and player 2.
pub const SETS: usize = 2;

/// The key the game logic reads for each action.
const CANON: [KeyCode; 7] = [
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::ShiftLeft,
    KeyCode::KeyE,
    KeyCode::KeyQ,
];

/// Player 2's default keys.
const SET2: [KeyCode; 7] = [
    KeyCode::KeyW,
    KeyCode::KeyS,
    KeyCode::KeyA,
    KeyCode::KeyD,
    KeyCode::ShiftRight,
    KeyCode::Equal,
    KeyCode::Minus,
];

/// Which keys play each action while racing, in two sets (player 1: arrows, player 2: WASD by
/// default); either set drives the car. Menus always use arrows / WASD / Enter / Esc.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bindings(pub [[KeyCode; 7]; SETS]);

impl Default for Bindings {
    fn default() -> Self {
        // Player 1 (arrows, right hand) boosts with Right Shift and zooms with = / -; player 2
        // (WASD) boosts with Left Shift and zooms with E / Q.
        let mut set1 = CANON;
        set1[4] = KeyCode::ShiftRight;
        set1[5] = KeyCode::Equal;
        set1[6] = KeyCode::Minus;
        let mut set2 = SET2;
        set2[4] = KeyCode::ShiftLeft;
        set2[5] = KeyCode::KeyE;
        set2[6] = KeyCode::KeyQ;
        Bindings([set1, set2])
    }
}

impl Bindings {
    /// Give `action` of key set `set` a new key. A key already used somewhere else is swapped
    /// over to this slot's old key, so no key ever plays two actions.
    pub fn set(&mut self, set: usize, action: usize, key: KeyCode) {
        let old = self.0[set][action];
        for s in 0..SETS {
            for a in 0..CANON.len() {
                if self.0[s][a] == key {
                    self.0[s][a] = old;
                }
            }
        }
        self.0[set][action] = key;
    }

    /// Only key set `set`, for both sets: other keys with a driving meaning then do nothing.
    fn single(&self, set: usize) -> Bindings {
        Bindings([self.0[set]; SETS])
    }

    /// The game-logic keys of every action that some bound key satisfies `down` for.
    fn actions(&self, down: impl Fn(KeyCode) -> bool) -> Vec<KeyCode> {
        let mut out = vec![];
        for (i, &canon) in CANON.iter().enumerate() {
            if self.0.iter().any(|set| down(set[i])) {
                out.push(canon);
            }
        }
        out
    }

    /// While racing: swap the physical driving keys for what they are bound to.
    fn apply(
        &self,
        held: &mut HashSet<KeyCode>,
        taps: &mut Vec<KeyCode>,
        real: &ButtonInput<KeyCode>,
    ) {
        // Any key with a driving meaning (default or bound) only acts through its binding.
        let drop = |k: &KeyCode| {
            !CANON.contains(k) && !SET2.contains(k) && !self.0.iter().any(|s| s.contains(k))
        };
        held.retain(drop);
        taps.retain(drop);
        held.extend(self.actions(|k| real.pressed(k)));
        taps.extend(self.actions(|k| real.just_pressed(k)));
    }
}

/// Short name of a key for the controls screen.
pub fn key_name(k: KeyCode) -> String {
    let s = format!("{k:?}");
    match k {
        KeyCode::ArrowUp => "Up".into(),
        KeyCode::ArrowDown => "Down".into(),
        KeyCode::ArrowLeft => "Left".into(),
        KeyCode::ArrowRight => "Right".into(),
        KeyCode::ShiftLeft => "Left Shift".into(),
        KeyCode::ShiftRight => "Right Shift".into(),
        KeyCode::ControlLeft | KeyCode::ControlRight => "Ctrl".into(),
        KeyCode::AltLeft | KeyCode::AltRight => "Alt".into(),
        KeyCode::Equal => "=".into(),
        KeyCode::Minus => "-".into(),
        KeyCode::Comma => ",".into(),
        KeyCode::Period => ".".into(),
        _ => s
            .strip_prefix("Key")
            .or_else(|| s.strip_prefix("Digit"))
            .or_else(|| s.strip_prefix("Numpad"))
            .map(|r| if s.starts_with("Numpad") { format!("Num {r}") } else { r.to_string() })
            .unwrap_or(s),
    }
}

/// Keys that cannot be bound: they are used by menus, pausing and debugging.
pub fn bindable(k: KeyCode) -> bool {
    !matches!(
        k,
        KeyCode::Escape | KeyCode::Enter | KeyCode::F5 | KeyCode::F6 | KeyCode::F11
    )
}

/// The merged input, kept between frames so `just_pressed` works on it.
#[derive(Default)]
pub struct Merged {
    pub keys: ButtonInput<KeyCode>,
    /// Left-stick direction (as -1/0/1 per axis) last frame, to turn stick flicks into menu presses.
    stick: IVec2,
    /// Split screen: player 1 drives with key set 1 only, and set 2 goes to `p2`.
    pub split: bool,
    /// Player 2's driving keys (as the canonical keys, like `keys`), filled in while `split` races.
    pub p2: ButtonInput<KeyCode>,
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
        binds: &Bindings,
    ) {
        self.keys.clear();
        let mut held: HashSet<KeyCode> = real.get_pressed().copied().collect();
        let mut taps: Vec<KeyCode> = real.get_just_pressed().copied().collect();
        self.p2.clear();
        if racing && self.split {
            // Each player has a key set of their own.
            binds.single(0).apply(&mut held, &mut taps, real);
            for (i, &canon) in CANON.iter().enumerate() {
                if real.pressed(binds.0[1][i]) {
                    self.p2.press(canon);
                } else {
                    self.p2.release(canon);
                }
            }
        } else if racing {
            // The player's own key bindings (WASD stays as the extra key of untouched actions).
            binds.apply(&mut held, &mut taps, real);
        } else {
            // Menus: WASD mirrors the arrow keys.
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
        }
        // Touch controls (see `touch.rs`) hold and tap keys just like the keyboard.
        held.extend(touch.0.iter().copied());
        taps.extend(touch.1.iter().copied());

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
        let b = Bindings::default();
        real.press(KeyCode::KeyW);
        m.update(&real, std::iter::empty(), true, (&HashSet::new(), &[]), &b);
        assert!(m.keys.pressed(KeyCode::ArrowUp));
        assert!(m.keys.just_pressed(KeyCode::ArrowUp));
        real.clear();
        m.update(&real, std::iter::empty(), true, (&HashSet::new(), &[]), &b);
        assert!(m.keys.pressed(KeyCode::ArrowUp));
        assert!(!m.keys.just_pressed(KeyCode::ArrowUp));
        real.release(KeyCode::KeyW);
        real.clear();
        m.update(&real, std::iter::empty(), true, (&HashSet::new(), &[]), &b);
        assert!(!m.keys.pressed(KeyCode::ArrowUp));
        // A key pressed and released within one frame is still seen as just pressed.
        real.press(KeyCode::Enter);
        real.release(KeyCode::Enter);
        m.update(&real, std::iter::empty(), false, (&HashSet::new(), &[]), &b);
        assert!(m.keys.just_pressed(KeyCode::Enter));
        assert!(!m.keys.pressed(KeyCode::Enter));
    }

    #[test]
    fn rebound_keys_replace_the_defaults_while_racing() {
        let mut b = Bindings::default();
        b.set(0, 0, KeyCode::KeyZ); // player 1 gas on Z
        let mut real = ButtonInput::default();
        let mut m = Merged::default();
        let none = (&HashSet::new(), &[][..]);
        real.press(KeyCode::KeyZ);
        m.update(&real, std::iter::empty(), true, none, &b);
        assert!(m.keys.pressed(KeyCode::ArrowUp) && m.keys.just_pressed(KeyCode::ArrowUp));
        // The old player 1 gas key no longer drives, but player 2's W still does.
        real.release(KeyCode::KeyZ);
        real.press(KeyCode::ArrowUp);
        m.update(&real, std::iter::empty(), true, none, &b);
        assert!(!m.keys.pressed(KeyCode::ArrowUp));
        real.press(KeyCode::KeyW);
        m.update(&real, std::iter::empty(), true, none, &b);
        assert!(m.keys.pressed(KeyCode::ArrowUp));
        real.release(KeyCode::KeyW);
        // Untouched actions keep their keys.
        real.press(KeyCode::KeyA);
        m.update(&real, std::iter::empty(), true, none, &b);
        assert!(m.keys.pressed(KeyCode::ArrowLeft));
        // Menus ignore the bindings.
        real.release(KeyCode::ArrowUp);
        real.release(KeyCode::KeyA);
        real.press(KeyCode::KeyZ);
        m.update(&real, std::iter::empty(), false, none, &b);
        assert!(!m.keys.pressed(KeyCode::ArrowUp));
    }

    #[test]
    fn binding_a_used_key_swaps_it() {
        let mut b = Bindings::default();
        b.set(0, 0, KeyCode::ArrowDown);
        assert_eq!(b.0[0][0], KeyCode::ArrowDown);
        assert_eq!(b.0[0][1], KeyCode::ArrowUp, "brake took gas's old key");
        // Taking the other player's key swaps across the sets.
        let mut b = Bindings::default();
        b.set(0, 0, KeyCode::KeyD);
        assert_eq!(b.0[1][3], KeyCode::ArrowUp);
        assert_eq!(b.actions(|k| k == KeyCode::KeyD), vec![KeyCode::ArrowUp]);
    }

    #[test]
    fn key_names_are_short() {
        assert_eq!(key_name(KeyCode::KeyZ), "Z");
        assert_eq!(key_name(KeyCode::Digit5), "5");
        assert_eq!(key_name(KeyCode::ArrowLeft), "Left");
        assert_eq!(key_name(KeyCode::Space), "Space");
    }
}
