//! Graphics settings that look after themselves. The first time the game runs, a short test behind
//! the title screen tries the settings from the best looking to the lightest and keeps the first
//! that runs smoothly. The settings are saved, so later starts use them straight away. While
//! Options > Graphics stays on Auto, a computer that turns slow later is stepped down further.

use crate::game::{Game, State};
use crate::paths;
use crate::ui::{AA_MODES, EFFECT_LEVELS, PRESETS, TRACK_DIST_MAX, VOLUME_STEPS};
use crate::version;

/// The saved settings (graphics, and the volumes of Options > Sound), next to the other saves.
pub const SETTINGS_FILE: &str = "settings.sav";

/// One step of the automatic settings: a graphics preset plus anti-aliasing.
pub struct AutoLevel {
    /// Index into `PRESETS`.
    pub preset: usize,
    /// Index into `AA_MODES`.
    pub aa: usize,
    /// The first-run test keeps this level if the average frame takes no longer than this (s).
    need: f32,
}

/// The levels, best looking first. Anti-aliasing is only for computers with plenty to spare,
/// since a race gets heavier than the test as tracks and spray build up. The other limits
/// still pass where the screen holds the frame rate to 60. The last level is always accepted.
pub const AUTO_LEVELS: [AutoLevel; 4] = [
    AutoLevel { preset: 0, aa: 2, need: 1.0 / 110.0 },
    AutoLevel { preset: 0, aa: 0, need: 1.0 / 55.0 },
    AutoLevel { preset: 1, aa: 0, need: 1.0 / 55.0 },
    AutoLevel { preset: 2, aa: 0, need: f32::MAX },
];

/// The level a computer starts at when it has not been tested: no anti-aliasing, all effects.
const UNTESTED_LEVEL: usize = 1;

/// Seconds ignored after start-up, and after each change of level during the test.
const WARMUP: f32 = 3.0;
const TEST_SETTLE: f32 = 1.0;
/// Seconds of frames timed for each level during the test, and by the watch afterwards.
const TEST_SAMPLE: f32 = 2.0;
const WATCH_SAMPLE: f32 = 3.0;
/// After the test, an average frame slower than this (under 40 fps) steps down a level.
const SLOW_FRAME: f32 = 1.0 / 40.0;
/// Frames longer than this are hitches (loading, a dragged window), not the computer's speed.
const HITCH: f32 = 0.5;

/// The state of the automatic settings.
pub struct FrameWatch {
    /// The level in use (index into `AUTO_LEVELS`).
    pub level: usize,
    /// The level the test chose, which is the one saved. Later steps down last until the game
    /// is closed, so one bad session (a laptop saving power) does not lower the settings for good.
    chosen: usize,
    /// The first-run test is running.
    pub testing: bool,
    /// Seconds still to ignore, then the time and number of frames sampled.
    wait: f32,
    time: f32,
    frames: u32,
}

impl Default for FrameWatch {
    fn default() -> Self {
        FrameWatch {
            level: UNTESTED_LEVEL,
            chosen: UNTESTED_LEVEL,
            testing: false,
            wait: WARMUP,
            time: 0.0,
            frames: 0,
        }
    }
}

impl FrameWatch {
    fn restart(&mut self, wait: f32) {
        self.wait = wait;
        self.time = 0.0;
        self.frames = 0;
    }

    /// Count a frame of `dt` seconds; the average frame time each time `window` seconds are full.
    fn sample(&mut self, dt: f32, window: f32) -> Option<f32> {
        if dt > HITCH {
            return None;
        }
        if self.wait > 0.0 {
            // A single long frame must not use up the whole wait.
            self.wait -= dt.min(0.1);
            return None;
        }
        self.time += dt;
        self.frames += 1;
        if self.time < window {
            return None;
        }
        let average = self.time / self.frames as f32;
        self.restart(0.0);
        Some(average)
    }
}

impl Game {
    /// Switch to the settings of automatic level `i`.
    fn apply_auto_level(&mut self, i: usize) {
        let i = i.min(AUTO_LEVELS.len() - 1);
        self.watch.level = i;
        self.aa = AUTO_LEVELS[i].aa;
        self.apply_preset(AUTO_LEVELS[i].preset);
    }

    /// Turn on automatic graphics without testing the computer: all effects, no anti-aliasing.
    pub fn start_auto(&mut self) {
        self.auto_quality = true;
        self.watch = FrameWatch::default();
        self.apply_auto_level(UNTESTED_LEVEL);
    }

    /// Turn on automatic graphics and test the computer, starting from the best settings (the
    /// first run, and whenever the player picks Auto again).
    pub fn start_test(&mut self) {
        self.auto_quality = true;
        self.watch = FrameWatch {
            testing: true,
            ..FrameWatch::default()
        };
        self.apply_auto_level(0);
    }

    /// The test is running, which needs frames drawn as fast as the computer can (no v-sync).
    pub fn testing_graphics(&self) -> bool {
        self.auto_quality && self.watch.testing
    }

    /// Time one frame that took `dt` seconds, for automatic graphics. Does nothing once the
    /// player has picked a preset or changed a graphics option by hand. A window without
    /// `focus` may be slowed by the system, so its frames do not count.
    pub fn watch_frame(&mut self, dt: f32, focus: bool) {
        // Only a race on screen (also the one behind the menu) shows what the computer can do.
        let racing = matches!(self.state, State::Countdown(_) | State::Race);
        if !self.auto_quality || !focus || !racing || self.splash {
            return;
        }
        let level = self.watch.level;
        let last = level + 1 >= AUTO_LEVELS.len();
        if self.watch.testing {
            if let Some(average) = self.watch.sample(dt, TEST_SAMPLE) {
                if average <= AUTO_LEVELS[level].need || last {
                    self.watch.testing = false;
                    self.watch.chosen = level;
                    self.settings_dirty = true;
                } else {
                    self.apply_auto_level(level + 1);
                    self.watch.restart(TEST_SETTLE);
                }
            }
        } else if !last {
            // Never back up, so the settings do not flip-flop.
            if self.watch.sample(dt, WATCH_SAMPLE).is_some_and(|a| a > SLOW_FRAME) {
                self.apply_auto_level(level + 1);
                self.watch.restart(TEST_SETTLE);
            }
        }
    }

    /// The graphics settings as the text of the settings file.
    fn graphics_text(&self) -> String {
        format!(
            "{}auto={}\nauto_level={}\neffects={}\ntrack_dist={}\naa={}\nvsync={}\n\
             music_volume={}\nsfx_volume={}\n",
            version::save_header(),
            self.auto_quality as u8,
            self.watch.chosen,
            self.effects,
            self.track_dist,
            self.aa,
            self.vsync as u8,
            self.music_volume,
            self.sfx_volume,
        )
    }

    /// Take the graphics settings from the text of a settings file. False, changing nothing, if
    /// this build cannot read it.
    fn use_graphics_text(&mut self, text: &str) -> bool {
        let Some(text) = version::check_save(text) else {
            return false;
        };
        let get = |key: &str| -> Option<u32> {
            text.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                .and_then(|v| v.trim().parse().ok())
        };
        let Some(auto) = get("auto") else {
            return false;
        };
        if let Some(v) = get("vsync") {
            self.vsync = v != 0;
        }
        if let Some(v) = get("music_volume") {
            self.music_volume = v.min(VOLUME_STEPS);
        }
        if let Some(v) = get("sfx_volume") {
            self.sfx_volume = v.min(VOLUME_STEPS);
        }
        if auto != 0 {
            self.start_auto();
            let level = get("auto_level").map_or(UNTESTED_LEVEL, |v| v as usize);
            self.apply_auto_level(level);
            self.watch.chosen = self.watch.level;
        } else {
            self.auto_quality = false;
            if let Some(v) = get("effects") {
                self.set_effects((v as usize).min(EFFECT_LEVELS.len() - 1));
            }
            if let Some(v) = get("track_dist") {
                self.track_dist = v.min(TRACK_DIST_MAX);
                self.fx.mark_dist = self.track_dist as f32;
            }
            if let Some(v) = get("aa") {
                self.aa = (v as usize).min(AA_MODES.len() - 1);
            }
        }
        true
    }

    /// At start-up: use the saved graphics settings, or test the computer if there are none.
    pub fn load_graphics(&mut self) {
        let loaded = paths::read(SETTINGS_FILE).is_some_and(|t| self.use_graphics_text(&t));
        if !loaded {
            self.start_test();
        }
    }

    /// Write the settings file if the settings have changed since the last call.
    pub fn save_graphics_if_changed(&mut self) {
        if !std::mem::take(&mut self.settings_dirty) {
            return;
        }
        if let Err(e) = paths::write(SETTINGS_FILE, &self.graphics_text()) {
            bevy::log::warn!("could not save the settings: {e}");
        }
    }

    /// What the Preset row of Options > Graphics shows.
    pub fn preset_label(&self) -> String {
        if !self.auto_quality {
            return format!("Preset: {}", self.preset().map_or("Custom", |p| PRESETS[p]));
        }
        if self.watch.testing {
            "Preset: Auto (testing...)".into()
        } else {
            format!("Preset: Auto ({})", PRESETS[AUTO_LEVELS[self.watch.level].preset])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run frames of `dt` seconds on a game in a race for `seconds`.
    fn run(game: &mut Game, dt: f32, seconds: f32) {
        for _ in 0..(seconds / dt) as usize {
            game.watch_frame(dt, true);
        }
    }

    fn testing_game() -> Game {
        let _guard = crate::gfx::rng::test_lock();
        let mut game = Game::new();
        game.splash = false;
        game.start_test();
        game
    }

    #[test]
    fn the_test_keeps_the_best_level_that_runs_smoothly() {
        for (frame, level) in [(0.004, 0), (1.0 / 60.0, 1), (0.1, 3)] {
            let mut game = testing_game();
            run(&mut game, frame, 30.0);
            assert!(!game.testing_graphics(), "{frame}");
            assert_eq!(game.watch.chosen, level, "{frame}");
            assert!(game.settings_dirty);
        }
    }

    #[test]
    fn frames_without_focus_do_not_count() {
        let mut game = testing_game();
        for _ in 0..2000 {
            game.watch_frame(0.1, false);
        }
        assert!(game.testing_graphics());
        assert_eq!(game.watch.level, 0);
    }

    #[test]
    fn a_later_slow_spell_is_not_saved() {
        let mut game = testing_game();
        run(&mut game, 0.004, 30.0);
        run(&mut game, 0.05, 10.0);
        assert!(game.watch.level > 0);
        assert!(game.graphics_text().contains("auto_level=0"));
    }

    #[test]
    fn settings_come_back_from_their_text() {
        let mut game = testing_game();
        game.auto_quality = false;
        game.set_effects(2);
        game.track_dist = 3000;
        game.aa = 1;
        game.vsync = false;
        game.music_volume = 3;
        game.sfx_volume = 0;
        let text = game.graphics_text();
        let mut other = testing_game();
        assert!(other.use_graphics_text(&text));
        assert!(!other.auto_quality && !other.vsync);
        assert_eq!((other.music_volume, other.sfx_volume), (3, 0));
        assert_eq!((other.effects, other.track_dist, other.aa), (2, 3000, 1));
        assert!(!other.use_graphics_text("auto=1\n"), "no version line");
    }
}
