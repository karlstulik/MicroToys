//! The game state and its rules: menus, races, the shop and the career.

use crate::car::*;
use crate::career::{Career, CUPS};
use crate::gfx::{Color, GMesh};
use crate::input::{self, key_name, Bindings, ACTIONS, SETS};
use crate::track::{Track, SCREEN_H, SCREEN_W};
use crate::ui::*;
use crate::{car, career, fx, sfx};
use bevy::prelude::*;

/// The rivals: name, preferred paint (an index into `PAINTS`) and driving style.
pub const RIVALS: [(&str, usize, Personality); 3] = [
    ("Madman", 1, Personality::Madman),
    ("Hurricane", 2, Personality::Hurricane),
    ("Jammin'", 3, Personality::Jammin),
];

/// Stripe design (index into `STRIPES`) and side logo (index into `LOGOS`) each rival wears.
/// Keyboard steering: how fast (per second) the steer builds towards full lock, and how fast it
/// returns to centre.
const STEER_RISE: f32 = 3.5;
const STEER_RETURN: f32 = 7.0;
const RIVAL_STRIPES: [usize; 3] = [3, 2, 4];
const RIVAL_LOGOS: [usize; 3] = [3, 2, 6];

/// Paints of the three rivals when the player has paint `player`: each keeps its own colour
/// unless that is taken, in which case it gets the first free one, so no two cars share a colour.
pub fn rival_paints(player: usize) -> [usize; 3] {
    let mut used = vec![player];
    let mut out = [0; 3];
    for (i, &(_, want, _)) in RIVALS.iter().enumerate() {
        let later = |p: usize| RIVALS[i + 1..].iter().any(|r| r.1 == p);
        let pick = if used.contains(&want) {
            (0..PAINTS.len())
                .find(|p| !used.contains(p) && !later(*p))
                .unwrap_or(want)
        } else {
            want
        };
        used.push(pick);
        out[i] = pick;
    }
    out
}

/// Paints of the two rivals in a split-screen race: each keeps its own colour unless a player
/// has it, in which case it gets the first free one.
pub fn split_rival_paints(a: usize, b: usize) -> [usize; 2] {
    let mut used = vec![a, b];
    let mut out = [0; 2];
    for i in 0..2 {
        let want = RIVALS[i].1;
        let later = |p: usize| i == 0 && RIVALS[1].1 == p;
        let pick = if used.contains(&want) {
            (0..PAINTS.len())
                .find(|p| !used.contains(p) && !later(*p))
                .unwrap_or(want)
        } else {
            want
        };
        used.push(pick);
        out[i] = pick;
    }
    out
}

/// A stripe colour that shows up on a body of paint `body`.
fn contrast_paint(body: usize) -> usize {
    // White, Black and the light paints (Yellow, Pink, Silver, Orange) take black stripes.
    if matches!(body, 3 | 4 | 6 | 7 | 9) {
        8
    } else {
        7
    }
}

/// Car-choice input shared by the garage and the split screen: Up/Down move the cursor `sel` over
/// the `Livery` rows and the button after them, and Left/Right (plus `extra`, e.g. a click) change
/// the livery field under it. Returns the direction asked for (0 if none).
fn edit_livery(sel: &mut usize, livery: &mut Livery, keys: &ButtonInput<KeyCode>, extra: i32) -> i32 {
    let n = LIVERY_ROWS + 1;
    if keys.just_pressed(KeyCode::ArrowDown) {
        *sel = (*sel + 1) % n;
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        *sel = (*sel + n - 1) % n;
    }
    let dir = (keys.just_pressed(KeyCode::ArrowRight) as i32
        - keys.just_pressed(KeyCode::ArrowLeft) as i32
        + extra)
        .clamp(-1, 1);
    if dir != 0 && *sel < LIVERY_ROWS {
        livery.step(*sel, dir);
    }
    dir
}

/// One frame of E / Q (or the gamepad bumpers) zooming a race camera in and out (range 1..=3).
fn zoom_step(zoom: f32, dt: f32, keys: &ButtonInput<KeyCode>) -> f32 {
    // (Equal / Minus are what the gamepad bumpers are folded into, see `input.rs`.)
    let zin = keys.pressed(KeyCode::KeyE) || keys.pressed(KeyCode::Equal);
    let zout = keys.pressed(KeyCode::KeyQ) || keys.pressed(KeyCode::Minus);
    (zoom * (1.0 + 1.2 * dt * (zin as i32 - zout as i32) as f32)).clamp(1.0, 3.0)
}

/// Ease an on/off steering key pair into a progressive steer (see `STEER_RISE`): a tap nudges, a
/// hold reaches full lock in ~0.3 s, and letting go (or reversing) re-centres faster than it builds.
fn ease_steer(steer: &mut f32, keys: &ButtonInput<KeyCode>, dt: f32) -> f32 {
    let target = keys.pressed(KeyCode::ArrowRight) as i32 as f32
        - keys.pressed(KeyCode::ArrowLeft) as i32 as f32;
    let rate = if target == 0.0 || target * *steer < 0.0 {
        STEER_RETURN
    } else {
        STEER_RISE
    };
    let max_step = rate * dt;
    *steer += (target - *steer).clamp(-max_step, max_step);
    *steer
}

#[derive(Clone, Copy)]
pub enum State {
    Countdown(f32),
    Race,
    Results,
    Shop,
    /// Career: choose the car's design, paint and stripes (once, at the start of a career).
    Garage,
    /// Split screen: both players choose their car before the race.
    SplitSelect,
    /// Career: pick which cup to enter.
    CupSelect,
    /// Career: final standings of a finished cup.
    CupResults,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Quick,
    Career,
    /// Two players share the keyboard on a split screen (no shop, no career).
    Split,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Main,
    Career,
    /// Options hub: Display, Controls, Back.
    Options,
    /// Options > Display: window mode.
    Display,
    /// Options > Graphics: settings for slower computers.
    Graphics,
    /// Options > Controls: hub with the Keyboard and (touch devices only) Touch pages.
    Controls,
    /// Options > Controls > Keyboard: key bindings.
    Keyboard,
    /// Options > Controls > Touch (touch devices only): joystick and steering style.
    Touch,
    /// Quick play: choose how hard the rivals are.
    Difficulty,
    /// Multiplayer: the ways to play with a friend.
    Multiplayer,
    /// Key bindings.
    Help,
}

#[derive(Resource)]
pub struct Game {
    pub track: Track,
    pub cars: Vec<Car>, // cars[0] is the player
    pub state: State,
    /// Parts owned and fitted, and the tuning dials.
    pub tune: Tune,
    /// The option each slot is showing in the tuning screen (it may not be owned yet).
    pub tune_view: [usize; SLOTS],
    pub money: u32,
    pub race_no: u32,
    pub next_place: usize,
    pub last_prize: u32,
    /// Car indices in finishing order, fixed when the player finishes (shown on the results screen).
    pub race_order: Vec<usize>,
    pub fx: fx::Fx,
    /// The track was replaced and its meshes need uploading.
    pub track_dirty: bool,
    /// `Some(selected item)` while the intro menu is up; a demo race of AI cars runs behind it.
    pub menu: Option<usize>,
    /// The menu items only appear once a key has been pressed on the title screen.
    pub menu_open: bool,
    /// The icon splash over the demo race at start-up; the first key press removes it.
    pub splash: bool,
    /// The game is paused (Esc); nothing advances and progress is kept.
    pub paused: bool,
    /// Highlighted pause-menu entry: 0 = Resume, 1 = Options, 2 = Quit to main menu.
    pub pause_sel: usize,
    /// The options menu is open on top of the pause screen: the selected row of its current page.
    pub pause_opts: Option<usize>,
    /// Which menu page is showing.
    pub page: Page,
    pub mode: Mode,
    /// Quick-play difficulty: 0 Easy, 1 Normal, 2 Hard.
    pub difficulty: usize,
    pub career: Career,
    /// How the player's car looks (chosen in the garage at the start of a career).
    pub livery: Livery,
    /// Selected garage row: 0..4 are the `Livery` fields, 4 is the Continue button.
    pub garage_sel: usize,
    /// A career save file exists (checked when the menu opens).
    pub save_exists: bool,
    pub save_info: String,
    /// Selected row on the cup screen: 0..4 are cups, 4 is "Main Menu".
    pub cup_sel: usize,
    /// Summary lines shown on the cup results screen.
    pub cup_msg: Vec<String>,
    /// Chosen display mode (index into DISPLAY_MODES), applied to the window by `game_update`.
    pub display: usize,
    /// Touch joystick style (index into `STICK_STYLES`): 0 floating, 1 fixed.
    pub touch_stick: usize,
    /// Touch steering style (index into `STEER_STYLES`): 0 wheel, 1 direction.
    pub touch_steer: usize,
    /// Touch controls are in use: shows Options > Controls. Off in a desktop browser until a
    /// finger touches the screen (see `touch::touch_device`).
    pub touch: bool,
    /// How far tyre tracks are remembered, in pixels of driving per car (Options > Graphics).
    pub track_dist: u32,
    /// Anti-aliasing level (index into `AA_MODES`: off, 2x, 4x), applied to the cameras by `game_update`.
    pub aa: usize,
    /// How many particles (spray, dust, splats) are kept (index into `EFFECT_LEVELS`).
    pub effects: usize,
    /// Graphics are automatic (Options > Graphics > Preset: Auto): `auto_tune` lowers the preset
    /// `auto_level` (index into `PRESETS`) when the frame rate is poor.
    pub auto_quality: bool,
    pub auto_level: usize,
    /// Frame-rate watch for `auto_tune`: start-up grace time, and the time and frames sampled.
    perf_warm: f32,
    perf_time: f32,
    perf_frames: u32,
    /// V-sync: frames wait for the display refresh (Options > Graphics), applied by `game_update`.
    pub vsync: bool,
    /// Keyboard keys for the driving actions (Options > Controls).
    pub binds: Bindings,
    /// Controls page: which key set (0 player 1, 1 player 2) the rows show and change.
    pub key_set: usize,
    /// Controls page: the action waiting for its new key, if any.
    pub rebinding: Option<usize>,
    /// A raw key pressed this frame (before WASD mirroring), for choosing a new binding.
    pub captured: Option<KeyCode>,
    pub display_dirty: bool,
    /// `track` was made in the shop for the next race, so `start_race` keeps it.
    pub track_ready: bool,
    /// How long the shop's test car has been (nearly) stopped, to put it back on the road.
    pub test_stuck: f32,
    /// Shop selection: the part slots, then the dials, then the Race button (`TUNE_ROWS`).
    pub shop_sel: usize,
    /// Seconds left of the "part just bought" animation in the shop's showroom, and which slot.
    pub shop_flash: f32,
    pub shop_last: usize,
    /// Mouse position in game (UI) pixels, and whether the left button was clicked this frame.
    pub mouse: Option<Vec2>,
    pub click: bool,
    /// The mouse moved this frame (hovering only changes the selection when it does).
    pub mouse_moved: bool,
    /// Race camera: zoom factor (1 = whole map) and the view centre in screen pixels.
    pub zoom: f32,
    /// Split screen: player 2's own zoom (target and eased value shown), kept apart from player 1's.
    pub zoom2: f32,
    pub view_zoom2: f32,
    /// The player's smoothed steering (-1..=1): keys are on/off, so this eases towards them.
    pub steer_input: f32,
    /// Split screen: player 2's smoothed steering, keys, and camera centre.
    pub steer2: f32,
    pub keys2: ButtonInput<KeyCode>,
    pub cam2: Vec2,
    /// Split screen: player 2's car look, each player's selected row on the car-choice screen
    /// (the `Livery` fields, then Ready) and whether each is ready.
    pub livery2: Livery,
    pub split_sel: [usize; 2],
    pub split_ready: [bool; 2],
    /// The zoom actually shown: eases towards `zoom` (or the title-screen demo zoom) so the view
    /// glides in and out instead of jumping.
    pub view_zoom: f32,
    pub cam: Vec2,
    /// Sounds queued by the game logic, played by `play_sfx`.
    pub sfx: Vec<sfx::Sfx>,
    /// How loudly cars are currently scraping each other (0..=1, decays); drives the scrape loop.
    pub scrape: f32,
    /// Seconds until the next car-to-car knock may sound, so rapid contact doesn't stack knocks.
    pub knock_cd: f32,
    /// Debug: MICROTOYS_AUTO lets the AI drive the player's car.
    pub autopilot: bool,
}

impl Game {
    /// Number of entries in the menu currently showing (the options list ends with "Back").
    pub fn menu_len(&self) -> usize {
        self.menu_items().len()
    }

    pub fn menu_items(&self) -> Vec<String> {
        match self.page {
            Page::Main => MENU_ITEMS.iter().map(|s| s.to_string()).collect(),
            Page::Help => vec!["Back".into()],
            Page::Multiplayer => vec!["Split Screen".into(), "Back".into()],
            Page::Career if self.save_exists => vec![
                "Continue Career".into(),
                "New Career (erases save)".into(),
                "Back".into(),
            ],
            Page::Career => vec!["New Career".into(), "Back".into()],
            Page::Difficulty => {
                let mut v: Vec<String> = DIFFICULTIES.iter().map(|s| s.to_string()).collect();
                v.push("Back".into());
                v
            }
            Page::Options => vec![
                "Display".into(),
                "Graphics".into(),
                "Controls".into(),
                "Back".into(),
            ],
            Page::Controls => {
                let mut v: Vec<String> = vec!["Keyboard".into()];
                if self.touch {
                    v.push("Touch".into());
                }
                v.push("Back".into());
                v
            }
            Page::Touch => vec![
                format!("Joystick: {}", STICK_STYLES[self.touch_stick]),
                format!("Steering: {}", STEER_STYLES[self.touch_steer]),
                "Back".into(),
            ],
            Page::Graphics => vec![
                if self.auto_quality {
                    format!("Preset: Auto ({})", PRESETS[self.auto_level])
                } else {
                    format!("Preset: {}", self.preset().map_or("Custom", |p| PRESETS[p]))
                },
                format!("Effects: {}", EFFECT_LEVELS[self.effects]),
                format!("Tyre track distance: {}", self.track_dist),
                format!("Anti-aliasing: {}", AA_MODES[self.aa]),
                format!("V-sync: {}", if self.vsync { "On" } else { "Off" }),
                "Back".into(),
            ],
            Page::Keyboard => {
                let mut v: Vec<String> = vec![format!("Keys: Player {}", self.key_set + 1)];
                v.extend(ACTIONS
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        if self.rebinding == Some(i) {
                            format!("{name}: press a key...")
                        } else {
                            format!("{name}: {}", key_name(self.binds.0[self.key_set][i]))
                        }
                    }));
                v.push("Reset keys".into());
                v.push("Back".into());
                v
            }
            Page::Display => {
                let mut v: Vec<String> = DISPLAY_MODES
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        if i == self.display {
                            format!("{} (on)", m)
                        } else {
                            m.to_string()
                        }
                    })
                    .collect();
                v.push("Back".into());
                v
            }
        }
    }
}

impl Game {
    pub fn new() -> Self {
        let mut g = Game {
            track: Track::generate(),
            cars: vec![],
            state: State::Shop,
            tune: Tune::default(),
            tune_view: [0; SLOTS],
            money: 0,
            race_no: 0,
            next_place: 1,
            last_prize: 0,
            race_order: vec![],
            fx: fx::Fx::new(),
            track_dirty: true,
            menu: Some(0),
            menu_open: false,
            splash: true,
            paused: false,
            pause_sel: 0,
            pause_opts: None,
            page: Page::Main,
            mode: Mode::Quick,
            difficulty: 1,
            career: Career::new(),
            livery: Livery::default(),
            garage_sel: 0,
            save_exists: Career::exists(),
            save_info: String::new(),
            cup_sel: 0,
            cup_msg: vec![],
            display: 0,
            touch_stick: 0,
            touch_steer: 0,
            touch: crate::touch::touch_device(),
            track_dist: TRACK_DIST_DEFAULT,
            aa: 0,
            effects: 0,
            auto_quality: true,
            auto_level: 0,
            perf_warm: 0.0,
            perf_time: 0.0,
            perf_frames: 0,
            vsync: true,
            binds: Bindings::default(),
            key_set: 0,
            rebinding: None,
            captured: None,
            display_dirty: false,
            shop_sel: 0,
            track_ready: false,
            test_stuck: 0.0,
            shop_flash: 0.0,
            shop_last: 0,
            mouse: None,
            click: false,
            mouse_moved: false,
            steer_input: 0.0,
            steer2: 0.0,
            keys2: ButtonInput::default(),
            cam2: Vec2::new(SCREEN_W / 2.0, SCREEN_H / 2.0),
            livery2: Livery::default(),
            split_sel: [0; 2],
            split_ready: [false; 2],
            zoom: 2.0, // races start zoomed in half way (range 1..=3)
            view_zoom: 1.0,
            zoom2: 2.0,
            view_zoom2: 1.0,
            cam: Vec2::new(SCREEN_W / 2.0, SCREEN_H / 2.0),
            sfx: vec![],
            scrape: 0.0,
            knock_cd: 0.0,
            autopilot: std::env::var("MICROTOYS_AUTO").is_ok(),
        };
        // Graphics start automatic: the platform's usual level, lowered if the frame rate is poor.
        g.start_auto();
        g.start_race();
        g
    }

    /// Back to the intro menu, with a fresh demo race running behind it.
    pub fn open_menu(&mut self) {
        self.track_ready = false;
        self.menu = Some(0);
        self.menu_open = true;
        self.page = Page::Main;
        self.save_exists = Career::exists();
        self.start_race();
    }

    pub fn new_game(&mut self) {
        self.track_ready = false;
        self.mode = Mode::Quick;
        self.menu = None;
        self.livery = Livery::default();
        self.tune = Tune::default();
        self.money = 0;
        self.race_no = 0;
        self.last_prize = 0;
        self.start_race();
    }

    /// Two players on one screen against two rivals, on stock cars. They choose their cars first.
    pub fn new_split(&mut self) {
        self.track_ready = false;
        self.mode = Mode::Split;
        self.menu = None;
        self.livery = Livery::default();
        self.livery2 = Livery {
            kind: 1,
            paint: 2,
            ..Livery::default()
        };
        self.split_sel = [0; 2];
        self.split_ready = [false; 2];
        self.tune = Tune::default();
        self.money = 0;
        self.race_no = 0;
        self.last_prize = 0;
        self.start_race();
        self.state = State::SplitSelect;
    }

    /// Both humans of a split-screen race have finished.
    fn split_done(&self) -> bool {
        self.cars.iter().take(2).all(|c| c.place.is_some())
    }

    /// Car choice for two players: each has a cursor on the `Livery` rows plus a Ready row, moved
    /// with their own keys (gas / brake to move, steer to change). The nitro key marks ready; the
    /// race starts once both are.
    fn update_split_select(&mut self, keys: &ButtonInput<KeyCode>) {
        let keys2 = self.keys2.clone();
        for p in 0..2 {
            let k = if p == 0 { keys } else { &keys2 };
            if k.just_pressed(KeyCode::ShiftLeft) {
                self.split_ready[p] = !self.split_ready[p];
            } else if !self.split_ready[p] {
                let livery = if p == 0 { &mut self.livery } else { &mut self.livery2 };
                let dir = edit_livery(&mut self.split_sel[p], livery, k, 0);
                if dir > 0 && self.split_sel[p] == LIVERY_ROWS {
                    self.split_ready[p] = true;
                }
            }
        }
        if self.split_ready == [true; 2] {
            self.start_race();
        }
    }

    /// Start a fresh career in the garage, where the player picks their car.
    pub fn new_career(&mut self) {
        self.track_ready = false;
        self.mode = Mode::Career;
        self.career = Career::new();
        self.livery = Livery::default();
        self.garage_sel = 0;
        self.tune = Tune::default();
        self.money = 0;
        self.race_no = 0;
        self.last_prize = 0;
        self.cup_sel = 0;
        self.menu = None;
        self.start_race();
        self.state = State::Garage;
        self.save_career();
    }

    /// Resume the saved career: mid-cup goes to the shop before the next race, otherwise the cup screen.
    pub fn continue_career(&mut self) {
        let Some(c) = Career::load() else {
            return self.new_career();
        };
        self.track_ready = false;
        self.mode = Mode::Career;
        self.tune = Tune::from_array(c.tune);
        self.livery = Livery::from_array(c.livery);
        self.money = c.money;
        self.race_no = 0;
        self.last_prize = 0;
        self.cup_sel = c.unlocked - 1;
        self.shop_sel = 0;
        self.career = c;
        self.menu = None;
        self.start_race();
        self.state = if self.career.active.is_some() {
            State::Shop
        } else {
            State::CupSelect
        };
        if matches!(self.state, State::Shop) {
            self.open_shop();
        }
        if self
            .career
            .active
            .is_some_and(|c| self.career.race >= CUPS[c].races)
        {
            self.finish_cup(); // closed the game on the cup's last results screen
        }
    }

    pub fn save_career(&mut self) {
        self.career.money = self.money;
        self.career.tune = self.tune.to_array();
        self.career.livery = self.livery.to_array();
        if let Err(e) = self.career.save() {
            warn!("could not save the career: {e}");
        }
    }

    /// The cup finished: bonus cash, unlock the next cup for a top-two finish.
    pub fn finish_cup(&mut self) {
        let cup = self.career.active.take().unwrap_or(0);
        let rank = self.career.rank();
        let bonus = career::cup_bonus(cup, rank);
        self.money += bonus;
        let best = &mut self.career.best[cup];
        *best = if *best == 0 { rank } else { (*best).min(rank) };
        let mut msg = vec![format!(
            "{} finished: {}",
            CUPS[cup].name,
            career::ordinal(rank)
        )];
        if bonus > 0 {
            msg.push(format!("Cup bonus +${}", bonus));
        }
        if rank <= 2 && cup + 1 < CUPS.len() {
            if self.career.unlocked < cup + 2 {
                msg.push(format!("{} unlocked!", CUPS[cup + 1].name));
            }
            self.career.unlocked = self.career.unlocked.max(cup + 2);
            self.cup_sel = cup + 1;
        } else if rank <= 2 {
            msg.push("You are the MicroToys CHAMPION!".into());
            self.cup_sel = cup;
        } else {
            msg.push("Top two needed to advance - try again".into());
            self.cup_sel = cup;
        }
        self.cup_msg = msg;
        self.state = State::CupResults;
        self.save_career();
    }

    /// Menu input plus the demo race. Returns true when the player chose Quit.
    pub fn update_menu(&mut self, sel: usize, dt: f32, keys: &ButtonInput<KeyCode>) -> bool {
        let n = self.menu_len();
        let mut sel = sel;
        let mut chosen = false;
        if let Some(action) = self.rebinding {
            // Waiting for the new key: Esc or a click cancels, anything else is the binding.
            if let Some(k) = self.captured.take() {
                if input::bindable(k) {
                    self.binds.set(self.key_set, action, k);
                }
                self.rebinding = None;
            } else if self.click {
                self.rebinding = None;
            }
            self.menu = Some(sel);
            return false;
        }
        if self.splash {
            // Start-up splash: the first key or click only removes it; the demo keeps driving.
            self.splash = !(self.click || keys.get_just_pressed().any(|k| *k != KeyCode::F5));
        } else if !self.menu_open {
            // Title screen: the next key or click reveals the menu.
            self.menu_open = self.click || keys.get_just_pressed().any(|k| *k != KeyCode::F5);
        } else {
            // The mouse highlights the item under it; a click chooses it.
            if let Some(i) = self.pointer().and_then(|p| menu_hit(p, n, self.touch)) {
                sel = i;
                chosen |= self.click;
            }
            if keys.just_pressed(KeyCode::ArrowDown) {
                sel = (sel + 1) % n;
            }
            if keys.just_pressed(KeyCode::ArrowUp) {
                sel = (sel + n - 1) % n;
            }
            chosen |= keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
            if self.page == Page::Graphics && sel < GRAPHICS_ROWS {
                let dir = keys.just_pressed(KeyCode::ArrowRight) as i32
                    - keys.just_pressed(KeyCode::ArrowLeft) as i32;
                if dir != 0 {
                    self.step_graphics(sel, dir);
                }
            }
            if keys.just_pressed(KeyCode::Escape) {
                match self.page {
                    Page::Main => {
                        self.menu_open = false; // hide the menu again, the demo race keeps running
                        sel = 0;
                    }
                    Page::Career => {
                        self.page = Page::Main;
                        sel = 1;
                    }
                    Page::Options => {
                        self.page = Page::Main;
                        sel = 3;
                    }
                    Page::Display => {
                        self.page = Page::Options;
                        sel = 0;
                    }
                    Page::Graphics => {
                        self.page = Page::Options;
                        sel = 1;
                    }
                    Page::Controls => {
                        self.page = Page::Options;
                        sel = 2;
                    }
                    Page::Keyboard => {
                        self.page = Page::Controls;
                        sel = 0;
                    }
                    Page::Touch => {
                        self.page = Page::Controls;
                        sel = 1;
                    }
                    Page::Difficulty => {
                        self.page = Page::Main;
                        sel = 0;
                    }
                    Page::Multiplayer => {
                        self.page = Page::Main;
                        sel = 2;
                    }
                    Page::Help => {
                        self.page = Page::Main;
                        sel = 4;
                    }
                }
            }
        }
        self.menu = Some(sel);
        if chosen {
            match self.page {
                Page::Options => match sel {
                    0 => {
                        self.page = Page::Display;
                        self.menu = Some(self.display);
                    }
                    1 => {
                        self.page = Page::Graphics;
                        self.menu = Some(0);
                    }
                    2 => {
                        self.page = Page::Controls;
                        self.menu = Some(0);
                    }
                    _ => {
                        self.page = Page::Main;
                        self.menu = Some(3);
                    }
                },
                Page::Display => {
                    if sel < DISPLAY_MODES.len() {
                        self.display = sel;
                        self.display_dirty = true;
                    } else {
                        self.page = Page::Options;
                        self.menu = Some(0);
                    }
                }
                Page::Controls => match sel {
                    0 => {
                        self.page = Page::Keyboard;
                        self.menu = Some(0);
                    }
                    1 if self.touch => {
                        self.page = Page::Touch;
                        self.menu = Some(0);
                    }
                    _ => {
                        self.page = Page::Options;
                        self.menu = Some(2);
                    }
                },
                Page::Keyboard => {
                    let reset = ACTIONS.len() + 1;
                    if sel == 0 {
                        self.key_set = (self.key_set + 1) % SETS;
                    } else if sel < reset {
                        self.rebinding = Some(sel - 1);
                    } else if sel == reset {
                        self.binds = Bindings::default();
                    } else {
                        self.page = Page::Controls;
                        self.menu = Some(0);
                    }
                }
                Page::Touch => {
                    if sel == 0 {
                        self.touch_stick = (self.touch_stick + 1) % STICK_STYLES.len();
                    } else if sel == 1 {
                        self.touch_steer = (self.touch_steer + 1) % STEER_STYLES.len();
                    } else {
                        self.page = Page::Controls;
                        self.menu = Some(1);
                    }
                }
                Page::Graphics => {
                    if sel < GRAPHICS_ROWS {
                        // Enter or a click adds a step (wrapping round); Left / Right adjust too.
                        self.step_graphics(sel, 1);
                    } else {
                        self.page = Page::Options;
                        self.menu = Some(1);
                    }
                }
                Page::Help => {
                    self.page = Page::Main;
                    self.menu = Some(4);
                }
                Page::Multiplayer => {
                    if sel == 0 {
                        self.new_split();
                    } else {
                        self.page = Page::Main;
                        self.menu = Some(2);
                    }
                }
                Page::Difficulty => {
                    if sel < DIFFICULTIES.len() {
                        self.difficulty = sel;
                        self.new_game();
                    } else {
                        self.page = Page::Main;
                        self.menu = Some(0);
                    }
                }
                Page::Career => {
                    let off = self.save_exists as usize;
                    if self.save_exists && sel == 0 {
                        self.continue_career();
                    } else if sel == off {
                        self.new_career();
                    } else {
                        self.page = Page::Main;
                        self.menu = Some(1);
                    }
                }
                Page::Main => match sel {
                    0 => {
                        self.page = Page::Difficulty;
                        self.menu = Some(self.difficulty);
                    }
                    1 => {
                        self.page = Page::Career;
                        self.save_exists = Career::exists();
                        self.save_info = self.save_summary();
                        self.menu = Some(0);
                    }
                    2 => {
                        self.page = Page::Multiplayer;
                        self.menu = Some(0);
                    }
                    3 => {
                        self.page = Page::Options;
                        self.menu = Some(0);
                    }
                    4 => {
                        self.page = Page::Help;
                        self.menu = Some(0);
                    }
                    _ => return true,
                },
            }
            return false;
        }
        if self.pause_opts.is_some() {
            return false; // the options opened from the pause screen: the race stays frozen
        }
        match self.state {
            State::Countdown(t) => {
                let t = t - dt;
                self.state = if t <= 0.0 {
                    State::Race
                } else {
                    State::Countdown(t)
                };
            }
            _ => self.update_race(dt, &ButtonInput::default()),
        }
        false
    }

    /// Automatic graphics: watch the frame rate and, when it stays low, drop to the next lighter
    /// preset (never back up, so the settings do not flip-flop). Does nothing once the player has
    /// picked a preset or changed a graphics option by hand.
    fn auto_tune(&mut self, dt: f32) {
        if !self.auto_quality || self.auto_level + 1 >= PRESETS.len() {
            return;
        }
        // Let start-up (map generation, loading) settle, and ignore hitches such as a hidden tab.
        if self.perf_warm < AUTO_WARMUP {
            self.perf_warm += dt;
            return;
        }
        if dt > 0.2 {
            return;
        }
        self.perf_time += dt;
        self.perf_frames += 1;
        if self.perf_time >= AUTO_WINDOW {
            let avg = self.perf_time / self.perf_frames as f32;
            self.perf_time = 0.0;
            self.perf_frames = 0;
            if avg > AUTO_SLOW_FRAME {
                self.auto_level += 1;
                self.apply_preset(self.auto_level);
            }
        }
    }

    /// Start automatic graphics from the platform's usual level (phones and tablets lighter).
    fn start_auto(&mut self) {
        self.auto_quality = true;
        self.auto_level = if self.touch { 1 } else { 0 };
        self.perf_warm = 0.0;
        self.perf_time = 0.0;
        self.perf_frames = 0;
        self.apply_preset(self.auto_level);
    }

    /// Which graphics preset the settings match (index into `PRESETS`), or None when customised.
    pub fn preset(&self) -> Option<usize> {
        PRESET_VALUES
            .iter()
            .position(|&(dist, effects)| dist == self.track_dist && effects == self.effects)
    }

    /// Set the effects level (index into `EFFECT_LEVELS`).
    pub fn set_effects(&mut self, i: usize) {
        self.effects = i.min(EFFECT_LEVELS.len() - 1);
        self.fx.detail = EFFECT_DETAIL[self.effects];
    }

    /// Apply a graphics preset (index into `PRESETS`): tyre tracks and effects.
    pub fn apply_preset(&mut self, i: usize) {
        let (dist, effects) = PRESET_VALUES[i.min(PRESETS.len() - 1)];
        self.track_dist = dist;
        self.fx.mark_dist = dist as f32;
        self.set_effects(effects);
    }

    /// Step Options > Graphics row `row` by `dir` (+1 / -1), wrapping round.
    fn step_graphics(&mut self, row: usize, dir: i32) {
        match row {
            0 => {
                // Auto, then the fixed presets. From a customised state either direction lands on one.
                let n = PRESETS.len() as i32 + 1;
                let cur = if self.auto_quality {
                    Some(0)
                } else {
                    self.preset().map(|p| p + 1)
                };
                let next = cur.map_or(if dir > 0 { 0 } else { n as usize - 1 }, |c| {
                    (c as i32 + dir).rem_euclid(n) as usize
                });
                if next == 0 {
                    self.start_auto();
                } else {
                    self.auto_quality = false;
                    self.apply_preset(next - 1);
                }
            }
            1 => {
                self.auto_quality = false;
                let n = EFFECT_LEVELS.len() as i32;
                self.set_effects((self.effects as i32 + dir).rem_euclid(n) as usize);
            }
            2 => {
                self.auto_quality = false;
                self.adjust_track_dist(dir);
            }
            3 => {
                self.auto_quality = false;
                self.aa = (self.aa as i32 + dir).rem_euclid(AA_MODES.len() as i32) as usize;
            }
            _ => self.vsync = !self.vsync,
        }
    }

    /// Change the tyre-track distance by `steps` (negative lowers it), wrapping past either end.
    pub fn adjust_track_dist(&mut self, steps: i32) {
        let n = ((TRACK_DIST_MAX - TRACK_DIST_MIN) / TRACK_DIST_STEP + 1) as i32;
        let i = ((self.track_dist - TRACK_DIST_MIN) / TRACK_DIST_STEP) as i32;
        let i = (i + steps).rem_euclid(n) as u32;
        self.track_dist = TRACK_DIST_MIN + i * TRACK_DIST_STEP;
        self.fx.mark_dist = self.track_dist as f32;
    }

    pub fn start_race(&mut self) {
        // A new random map every race (unless the shop already made the next one).
        if !std::mem::take(&mut self.track_ready) {
            self.track = Track::generate();
        }
        self.track_dirty = true;
        let p0 = self.track.points[0];
        let dir = (self.track.points[1] - p0).normalize();
        let nrm = Vec2::new(-dir.y, dir.x);
        let angle = dir.y.atan2(dir.x);
        let slot = |i: usize| {
            p0 - dir * (20.0 + 28.0 * (i / 2) as f32)
                + nrm * if i.is_multiple_of(2) { -16.0 } else { 16.0 }
        };

        self.cars.clear();
        self.fx.clear();
        // Every road starts differently worn: anywhere from untouched to churned up.
        self.fx
            .lay_old_tracks(&self.track, crate::gfx::rng::gen_range(0.0, 1.0));
        let mut player = Car::new(slot(3), angle, self.livery.color(), true);
        self.livery.apply(&mut player);
        self.tune.apply(&mut player);
        self.cars.push(player);
        // Rivals drive the other designs, so nobody shares the player's.
        let other_kinds: Vec<usize> = (0..car::KINDS)
            .filter(|&k| k != self.livery.kind && !(self.mode == Mode::Split && k == self.livery2.kind))
            .collect();
        let rival_paints = rival_paints(self.livery.paint);
        let split = self.mode == Mode::Split && self.menu.is_none();
        let rival_paints = if split {
            // Player 2 has a car of their own; only two rivals race.
            let mut p2 = Car::new(slot(2), angle, self.livery2.color(), true);
            self.livery2.apply(&mut p2);
            self.tune.apply(&mut p2);
            self.cars.push(p2);
            let r = split_rival_paints(self.livery.paint, self.livery2.paint);
            [r[0], r[1], 0]
        } else {
            rival_paints
        };
        let rivals = if split { 2 } else { RIVALS.len() };
        for (i, &(_, _, personality)) in RIVALS.iter().enumerate().take(rivals) {
            // Every rival drives a stock car, exactly as the player's starts out: only how well
            // they drive changes. In a career that follows the cup; quick play follows the chosen
            // difficulty and still toughens up a little each race.
            let skill = match (self.mode, self.career.active) {
                (Mode::Career, Some(cup)) if self.menu.is_none() => {
                    career::rival_skill(cup, self.career.race, i)
                }
                _ => {
                    let base = [0.0, 0.5, 0.9][self.difficulty.min(2)];
                    (base + 0.03 * self.race_no as f32 + 0.03 * i as f32).min(1.0)
                }
            };
            let paint = rival_paints[i];
            let mut rival = Car::new(slot(i), angle, PAINTS[paint].1, false);
            rival.stripe = RIVAL_STRIPES[i];
            rival.stripe_color = PAINTS[contrast_paint(paint)].1;
            rival.logo = RIVAL_LOGOS[i];
            rival.logo_color = rival.stripe_color;
            rival.personality = personality;
            rival.skill = skill;
            rival.kind = other_kinds[i % other_kinds.len()];
            self.cars.push(rival);
        }
        self.next_place = 1;
        // The demo behind the menu drives off immediately; a real race gets the countdown.
        self.state = if self.menu.is_some() {
            State::Race
        } else {
            State::Countdown(3.0)
        };
    }

    /// Returns true when the game should quit.
    pub fn update(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) -> bool {
        self.auto_tune(dt);
        // F5 (new random map) works behind the menu and during a quick-play race, but never in
        // a career (where the map is part of the cup).
        let quick_race = self.menu.is_none()
            && self.mode == Mode::Quick
            && matches!(self.state, State::Countdown(_) | State::Race);
        if (self.menu.is_some() || quick_race) && keys.just_pressed(KeyCode::F5) {
            self.paused = false;
            self.pause_opts = None;
            self.start_race();
            return false;
        }
        if let Some(sel) = self.menu {
            return self.update_menu(sel, dt, keys);
        }
        // Debug cheat (debug builds only): F6 opens the shop and grants 100000 money.
        if cfg!(debug_assertions) && keys.just_pressed(KeyCode::F6) {
            self.money += 100_000;
            self.paused = false;
            self.shop_sel = 0;
            self.open_shop();
            return false;
        }
        if self.paused {
            if let Some(sel) = self.pause_opts {
                // Options opened from the pause screen: reuse the menu pages, then come back.
                self.menu_open = true;
                self.update_menu(sel, dt, keys);
                self.pause_opts = if self.page == Page::Main {
                    self.pause_sel = 1;
                    None
                } else {
                    self.menu
                };
                self.menu = None;
                return false;
            }
        }
        if keys.just_pressed(KeyCode::Escape) {
            self.paused = !self.paused; // pause / resume, progress is kept
            self.pause_sel = 0;
            return false;
        }
        if self.paused {
            if keys.just_pressed(KeyCode::ArrowDown) {
                self.pause_sel = (self.pause_sel + 1) % PAUSE_ITEMS.len();
            }
            if keys.just_pressed(KeyCode::ArrowUp) {
                self.pause_sel = (self.pause_sel + PAUSE_ITEMS.len() - 1) % PAUSE_ITEMS.len();
            }
            let mut chosen = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
            if let Some(p) = self.pointer() {
                if let Some(i) = pause_hit(p, self.touch) {
                    self.pause_sel = i;
                    chosen |= self.click;
                }
            }
            if keys.just_pressed(KeyCode::KeyQ) {
                self.pause_sel = 2;
                chosen = true;
            }
            if chosen {
                if self.pause_sel == 0 {
                    self.paused = false;
                } else if self.pause_sel == 1 {
                    self.page = Page::Options;
                    self.pause_opts = Some(0);
                } else {
                    self.paused = false;
                    self.open_menu(); // quit to the main menu (progress is lost)
                }
            }
            return false;
        }
        match self.state {
            State::Countdown(t) => {
                // The player can line up the camera before the start.
                self.update_zoom(dt, keys);
                if self.mode == Mode::Split {
                    self.zoom2 = zoom_step(self.zoom2, dt, &self.keys2);
                }
                let t = t - dt;
                self.state = if t <= 0.0 {
                    State::Race
                } else {
                    State::Countdown(t)
                };
            }
            State::Race => self.update_race(dt, keys),
            State::Results => {
                let clicked = self.click
                    && self.mouse.is_some_and(|p| {
                        in_centered_rect(p, self.next_btn_y(), NEXT_BTN.1, NEXT_BTN.2)
                    });
                if (keys.just_pressed(KeyCode::Enter) || clicked) && self.mode == Mode::Split {
                    self.start_race(); // another race on a new map, same cars
                } else if keys.just_pressed(KeyCode::Enter) || clicked {
                    let cup_done = self.mode == Mode::Career
                        && self
                            .career
                            .active
                            .is_some_and(|c| self.career.race >= CUPS[c].races);
                    if cup_done {
                        self.finish_cup();
                    } else {
                        self.open_shop();
                    }
                }
            }
            State::Garage => self.update_garage(keys),
            State::SplitSelect => self.update_split_select(keys),
            State::CupResults => {
                let clicked = self.click
                    && self
                        .mouse
                        .is_some_and(|p| in_centered_rect(p, 560.0, NEXT_BTN.1, NEXT_BTN.2));
                if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) || clicked
                {
                    self.state = State::CupSelect;
                }
            }
            State::CupSelect => {
                let n = CUPS.len() + 1;
                if keys.just_pressed(KeyCode::ArrowDown) {
                    self.cup_sel = (self.cup_sel + 1) % n;
                }
                if keys.just_pressed(KeyCode::ArrowUp) {
                    self.cup_sel = (self.cup_sel + n - 1) % n;
                }
                let mut go = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
                if let Some(hit) = self.pointer().and_then(cup_hit) {
                    self.cup_sel = hit;
                    go |= self.click;
                }
                if go {
                    if self.cup_sel == CUPS.len() {
                        self.open_menu();
                    } else if self.cup_sel < self.career.unlocked {
                        self.career.active = Some(self.cup_sel);
                        self.career.race = 0;
                        self.career.points = [0; 4];
                        self.shop_sel = 0;
                        self.save_career();
                        self.open_shop();
                    }
                }
            }
            State::Shop => {
                self.drive_test(dt);
                self.update_shop(keys);
            }
        }
        false
    }

    /// The name of each car in tables, by car index.
    pub fn car_names(&self) -> [&'static str; 4] {
        if self.mode == Mode::Split {
            ["Player 1", "Player 2", RIVALS[0].0, RIVALS[1].0]
        } else {
            ["You", RIVALS[0].0, RIVALS[1].0, RIVALS[2].0]
        }
    }

    /// The colour of each car in tables and the HUD: the player, then the three rivals.
    pub fn car_colors(&self) -> [Color; 4] {
        let r = rival_paints(self.livery.paint);
        if self.mode == Mode::Split {
            let r = split_rival_paints(self.livery.paint, self.livery2.paint);
            return [
                self.livery.color(),
                self.livery2.color(),
                PAINTS[r[0]].1,
                PAINTS[r[1]].1,
            ];
        }
        [
            self.livery.color(),
            PAINTS[r[0]].1,
            PAINTS[r[1]].1,
            PAINTS[r[2]].1,
        ]
    }

    /// Show the shop, with every slot showing the part that is fitted. The next race's track is
    /// made now, picked for variety: the shop's test car drives round it and the race reuses it.
    pub fn open_shop(&mut self) {
        self.state = State::Shop;
        self.shop_sel = 0;
        self.tune_view = self.tune.fitted.map(|f| f as usize);
        self.track = Track::generate_varied(4);
        self.track_ready = true;
        self.track_dirty = true;
        self.fx.clear();
        self.fx
            .lay_old_tracks(&self.track, crate::gfx::rng::gen_range(0.0, 1.0));
        self.place_test_car(0);
    }

    /// Put the player's car (alone) on the road at waypoint `wp`, facing along it, fitted with
    /// what is bolted on now.
    fn place_test_car(&mut self, wp: usize) {
        let n = self.track.points.len();
        let (a, b) = (self.track.points[wp % n], self.track.points[(wp + 1) % n]);
        let dir = (b - a).normalize_or_zero();
        let mut car = Car::new(
            a - dir * 20.0,
            dir.y.atan2(dir.x),
            self.livery.color(),
            true,
        );
        self.livery.apply(&mut car);
        self.tune.apply(&mut car);
        car.next_wp = (wp + 1) % n;
        if let Some(old) = self.cars.first() {
            car.dirt = old.dirt;
            car.stain = old.stain;
            car.lap = old.lap;
        }
        self.cars = vec![car];
        self.test_stuck = 0.0;
    }

    /// The shop's test drive: the player's car races round the next track on its own, alone.
    /// It is retuned every frame to what the cursor shows, so a part takes effect at once.
    fn drive_test(&mut self, dt: f32) {
        if self.cars.is_empty() {
            return;
        }
        self.preview_tune().retune(&mut self.cars[0]);
        let ai = self.cars[0].ai_controls(&self.track, &self.cars);
        let car = &mut self.cars[0];
        if ai.brake {
            car.brake(dt);
        }
        if ai.nitro {
            car.burn_nitro(dt);
        }
        car.update(dt, ai.throttle, ai.steer, &self.track);
        // The tank refills slowly, so the nitro flame keeps showing.
        let cap = car.nitro_capacity();
        car.nitro_fuel = (car.nitro_fuel + dt * cap * 0.2).min(cap);
        self.test_stuck = if car.speed.abs() < 8.0 {
            self.test_stuck + dt
        } else {
            0.0
        };
        if self.test_stuck > 2.5 {
            // Wedged against something: back onto the road.
            let wp = car.next_wp + self.track.points.len() - 1;
            self.place_test_car(wp);
        }
        self.fx.update(dt, &mut self.cars, &self.track);
    }

    /// The tune to show on the showroom car: what is fitted, plus the part under the cursor so it
    /// can be tried on before buying.
    pub fn preview_tune(&self) -> Tune {
        let mut t = self.tune;
        if matches!(self.state, State::Shop) && self.shop_sel < SLOTS {
            t.fitted[self.shop_sel] = self.tune_view[self.shop_sel] as u32;
        }
        t
    }

    /// Fit the part under the cursor, buying it first if it is not owned yet and affordable.
    fn use_part(&mut self, slot: usize, option: usize) {
        if self.tune.is_owned(slot, option) {
            self.tune.fit(slot, option);
        } else if self.money >= PARTS[slot][option].price {
            self.money -= PARTS[slot][option].price;
            self.tune.buy(slot, option);
            self.shop_flash = FLASH_TIME;
            self.shop_last = slot;
        }
    }

    /// Shop input. The cursor sits on a part chip, a dial or the Race button. Arrows move it
    /// (Left/Right turn a dial), Enter fits the part under it or buys it, and the mouse does the
    /// same by hovering and clicking.
    fn update_shop(&mut self, keys: &ButtonInput<KeyCode>) {
        let pressed = |k| keys.just_pressed(k);
        let sel = self.shop_sel;
        let mut act = pressed(KeyCode::Enter) || pressed(KeyCode::Space);
        let mut go = false;
        let dir = pressed(KeyCode::ArrowRight) as i32 - pressed(KeyCode::ArrowLeft) as i32;
        if sel < SLOTS {
            // Chips run left to right across the panel, then on into the next panel.
            let view = self.tune_view[sel] as i32 + dir;
            if (0..OPTIONS as i32).contains(&view) {
                self.tune_view[sel] = view as usize;
            } else if dir > 0 && sel.is_multiple_of(2) && sel + 1 < SLOTS {
                self.shop_sel = sel + 1;
                self.tune_view[sel + 1] = 0;
            } else if dir < 0 && sel % 2 == 1 {
                self.shop_sel = sel - 1;
                self.tune_view[sel - 1] = OPTIONS - 1;
            }
        } else if sel < TUNE_ROWS {
            self.tune.turn_dial(sel - SLOTS, dir);
        }
        if pressed(KeyCode::ArrowDown) {
            self.shop_sel = if sel + 2 < SLOTS {
                sel + 2
            } else if sel < SLOTS {
                SLOTS
            } else {
                (sel + 1).min(TUNE_ROWS)
            };
        }
        if pressed(KeyCode::ArrowUp) {
            self.shop_sel = if sel > SLOTS {
                sel - 1
            } else if sel == SLOTS {
                SLOTS - 2
            } else if sel >= 2 {
                sel - 2
            } else {
                sel
            };
        }
        if let Some(hit) = self.pointer().and_then(shop_hit) {
            match hit {
                ShopHit::Chip(s, o) => {
                    self.shop_sel = s;
                    self.tune_view[s] = o;
                    // A click fits or buys straight away.
                    act |= self.click;
                }
                ShopHit::Dial(d, v) => {
                    self.shop_sel = SLOTS + d;
                    if let Some(v) = v.filter(|_| self.click) {
                        self.tune.dial[d] = v;
                    }
                    act = false;
                }
                ShopHit::Race => {
                    self.shop_sel = TUNE_ROWS;
                    go = self.click;
                }
            }
        }
        if act && self.shop_sel < SLOTS {
            let (s, o) = (self.shop_sel, self.tune_view[self.shop_sel]);
            self.use_part(s, o);
        } else if act && self.shop_sel == TUNE_ROWS {
            go = true;
        }
        if go {
            self.race_no += 1;
            self.shop_sel = 0;
            self.save_career();
            self.start_race();
        }
    }

    /// Garage input: Up/Down pick a row, Left/Right (or clicking either half of a row) change it,
    /// and the Continue button moves on to the cup screen.
    fn update_garage(&mut self, keys: &ButtonInput<KeyCode>) {
        let (mut dir, mut go) = (0, false);
        if let Some((row, d)) = self.pointer().and_then(garage_hit) {
            self.garage_sel = row;
            if self.click {
                go = row == LIVERY_ROWS;
                dir = d;
            }
        }
        let enter = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
        go |= enter && self.garage_sel == LIVERY_ROWS;
        // (Enter on a row steps it on, like clicking its right half.)
        dir += enter as i32;
        edit_livery(&mut self.garage_sel, &mut self.livery, keys, dir);
        if go {
            self.state = State::CupSelect;
            self.save_career();
        }
    }

    /// The mouse position when it should pick what is under it: it moved or clicked this frame,
    /// so a cursor resting over a menu doesn't fight the arrow keys.
    pub fn pointer(&self) -> Option<Vec2> {
        self.mouse.filter(|_| self.mouse_moved || self.click)
    }

    /// How loud a sound at `at` is: full at the player's car, fading with distance.
    pub fn loudness(&self, at: Vec2) -> f32 {
        1.0 / (1.0 + self.cars[0].pos.distance(at) / 150.0)
    }

    /// Top of the button on the results screen (lower in a career, to make room for the standings).
    pub fn next_btn_y(&self) -> f32 {
        // Pinned to the bottom of the screen, leaving room for the hint line beneath.
        SCREEN_H - NEXT_BTN.2 - 60.0
    }

    /// E / Q (or the gamepad bumpers) zoom the race camera in and out.
    fn update_zoom(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) {
        self.zoom = zoom_step(self.zoom, dt, keys);
    }

    /// Brake and nitro for human car `i` from its keys (the gas and steering are read in
    /// `update_race`).
    fn driver_aids(&mut self, i: usize, dt: f32, keys: &ButtonInput<KeyCode>) {
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        // Nitro burns only while Shift is held, so a quick tap spends just a little.
        if shift && self.menu.is_none() && self.cars[i].place.is_none() {
            let fresh =
                keys.just_pressed(KeyCode::ShiftLeft) || keys.just_pressed(KeyCode::ShiftRight);
            if self.cars[i].burn_nitro(dt) && fresh {
                let vol = if i == 0 { 1.0 } else { self.loudness(self.cars[i].pos) };
                self.sfx.push(sfx::Sfx::Nitro { vol });
            }
        }
        if self.menu.is_none()
            && self.cars[i].place.is_none()
            && (keys.pressed(KeyCode::ArrowDown)
                || keys.pressed(KeyCode::ControlLeft)
                || keys.pressed(KeyCode::ControlRight))
        {
            // Brake while rolling forward; once stopped, keep holding to back up.
            if self.cars[i].speed > 0.0 {
                self.cars[i].brake(dt);
            } else {
                self.cars[i].reverse(dt);
            }
        }
    }

    pub fn update_race(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) {
        let throttle = if keys.pressed(KeyCode::ArrowUp) {
            1.0
        } else {
            0.0
        };
        let steer = ease_steer(&mut self.steer_input, keys, dt);
        let demo = self.menu.is_some();
        let split = self.mode == Mode::Split && !demo && self.cars.len() > 1;
        let keys2 = std::mem::take(&mut self.keys2);
        let throttle2 = if keys2.pressed(KeyCode::ArrowUp) { 1.0 } else { 0.0 };
        let steer2 = if split {
            ease_steer(&mut self.steer2, &keys2, dt)
        } else {
            0.0
        };
        self.update_zoom(dt, keys);
        self.driver_aids(0, dt, keys);
        if split {
            self.zoom2 = zoom_step(self.zoom2, dt, &keys2);
            self.driver_aids(1, dt, &keys2);
        }
        self.keys2 = keys2;

        for i in 0..self.cars.len() {
            let auto = self.cars[i].is_player && (demo || self.autopilot); // menu demo / debug autopilot
            if self.cars[i].place.is_some() {
                // Finished: roll to a stop.
                self.cars[i].update(dt, 0.0, 0.0, &self.track);
            } else {
                let (t, s) = if self.cars[i].is_player && !auto {
                    if i == 0 {
                        (throttle, steer)
                    } else {
                        (throttle2, steer2)
                    }
                } else {
                    let ai = self.cars[i].ai_controls(&self.track, &self.cars);
                    let car = &mut self.cars[i];
                    if ai.brake {
                        car.brake(dt);
                    }
                    let fresh = !car.boosting;
                    if ai.nitro && car.burn_nitro(dt) && fresh {
                        let vol = self.loudness(self.cars[i].pos);
                        self.sfx.push(sfx::Sfx::Nitro { vol });
                    }
                    (ai.throttle, ai.steer)
                };
                self.cars[i].update(dt, t, s, &self.track);
                if self.cars[i].lap >= LAPS {
                    self.cars[i].place = Some(self.next_place);
                    self.next_place += 1;
                }
            }
        }
        for i in 0..self.cars.len() {
            if self.cars[i].landed {
                let vol = self.loudness(self.cars[i].pos);
                self.sfx.push(sfx::Sfx::Land { vol });
            }
            // A real knock into a barrier (not just scraping along it) clunks and kicks up dust.
            let hit = self.cars[i].wall_hit;
            // Even a scrape wears the barrier a little; harder knocks mash it in.
            if hit > 6.0 {
                if let Some(seg) = self.cars[i].seg {
                    self.track.batter(self.cars[i].pos, seg, hit);
                }
            }
            if hit > 40.0 {
                let at = self.cars[i].pos;
                let vol = self.loudness(at);
                self.sfx.push(sfx::Sfx::Crash {
                    strength: hit * 0.5,
                    vol,
                });
                let z = self.track.height_at(at);
                let col = Color::from_rgba(215, 205, 190, 255);
                self.fx.burst(at, z + 3.0, hit * 1.5, col);
                if hit > 90.0 {
                    // Chunks of black rubber fly off a hard hit.
                    self.fx
                        .burst(at, z + 4.0, hit * 2.0, Color::from_rgba(35, 33, 32, 255));
                }
            }
        }
        self.knock_cd -= dt;
        self.scrape = (self.scrape - dt * 2.5).max(0.0);
        for (at, strength) in collide(&mut self.cars) {
            let vol = self.loudness(at);
            // Knocks are rate-limited; continued contact is carried by the scrape loop instead.
            if self.knock_cd <= 0.0 {
                self.sfx.push(sfx::Sfx::Bump { strength, vol });
                self.knock_cd = 0.18;
            }
            self.scrape = self.scrape.max(vol * (0.5 + 0.2 * strength).min(1.0));
            let z = self.track.height_at(at);
            let col = Color::from_rgba(215, 205, 190, 255);
            self.fx.burst(at, z + 3.0, strength * 3.0, col);
        }
        self.fx.update(dt, &mut self.cars, &self.track);

        if demo {
            // Keep the background action going: start a new demo race on a new map.
            if self.cars.iter().any(|c| c.place.is_some()) {
                self.start_race();
            }
            return;
        }
        if split {
            if self.split_done() {
                self.race_order = self.standings();
                self.last_prize = 0;
                self.state = State::Results;
            }
            return;
        }
        if let Some(place) = self.cars[0].place {
            // End once the player has finished; award cash by finish order.
            self.last_prize = career::base_prize(place);
            self.race_order = self.standings();
            if let (Mode::Career, Some(cup)) = (self.mode, self.career.active) {
                self.last_prize = career::prize(cup, place);
                // Championship points for everyone by their current race order.
                for (rank, &car) in self.race_order.clone().iter().enumerate() {
                    self.career.points[car] += career::POINTS[rank.min(career::POINTS.len() - 1)];
                }
                self.career.race += 1;
            }
            self.money += self.last_prize;
            self.state = State::Results;
            if self.mode == Mode::Career {
                self.save_career();
            }
        }
    }

    pub fn standings(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.cars.len()).collect();
        order.sort_by(|&a, &b| {
            let key = |i: usize| match self.cars[i].place {
                Some(p) => 1000.0 - p as f32,
                None => self.cars[i].progress(&self.track),
            };
            key(b).total_cmp(&key(a))
        });
        order
    }

    pub fn save_summary(&self) -> String {
        match Career::load() {
            Some(c) => format!(
                "Cups unlocked {}/{}   Cash ${}",
                c.unlocked,
                CUPS.len(),
                c.money
            ),
            None => String::new(),
        }
    }

    /// Everything that moves, as triangles: tyre tracks, cars (opaque) with their shadows, dust.
    pub fn build_dynamic(&self, opaque: &mut GMesh, alpha: &mut GMesh) {
        opaque.clear();
        alpha.clear();
        self.fx.draw_marks(alpha);
        for car in &self.cars {
            car.draw(&self.track, opaque, alpha);
        }
        self.fx.draw_ploughs(alpha);
        self.fx.draw_dust(alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_cars_share_a_paint() {
        for player in 0..PAINTS.len() {
            let r = rival_paints(player);
            let mut all = vec![player, r[0], r[1], r[2]];
            all.sort();
            all.dedup();
            assert_eq!(all.len(), 4, "player paint {player} clashes: {r:?}");
        }
    }

    #[test]
    fn split_rivals_never_share_a_paint_with_players() {
        for a in 0..PAINTS.len() {
            for b in 0..PAINTS.len() {
                if a == b {
                    continue;
                }
                let r = split_rival_paints(a, b);
                let mut all = vec![a, b, r[0], r[1]];
                all.sort();
                all.dedup();
                assert_eq!(all.len(), 4, "players {a},{b} clash: {r:?}");
            }
        }
    }

    #[test]
    fn rivals_keep_their_colours_when_free() {
        assert_eq!(rival_paints(0), [1, 2, 3]);
    }
}
