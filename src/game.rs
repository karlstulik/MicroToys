//! The game state and its rules: menus, races, the shop and the career.

use crate::car::*;
use crate::career::{Career, CUPS};
use crate::drivers::Drivers;
use crate::graphics;
use crate::gfx::{Color, GMesh};
use crate::input::{self, key_name, Bindings, ACTIONS, SETS};
use crate::net::{self, Net};
use crate::track::{Track, UI_H, UI_W};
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
pub fn rival_paints(player: usize, wants: [usize; 3]) -> [usize; 3] {
    let mut used = vec![player];
    let mut out = [0; 3];
    for (i, &want) in wants.iter().enumerate() {
        let later = |p: usize| wants[i + 1..].contains(&p);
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
pub fn split_rival_paints(a: usize, b: usize, wants: [usize; 3]) -> [usize; 2] {
    let mut used = vec![a, b];
    let mut out = [0; 2];
    for i in 0..2 {
        let want = wants[i];
        let later = |p: usize| i == 0 && wants[1] == p;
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

/// One line of the career scoreboard.
pub struct ScoreRow {
    pub name: &'static str,
    pub player: bool,
    /// The driver's level (the player has none).
    pub level: Option<u32>,
    pub races: u32,
    pub wins: u32,
    pub money: u32,
}

/// Car-choice input shared by the garage and the split screen: Up/Down move the cursor `sel` over
/// the `Livery` rows and the button after them, and Left/Right (plus `extra`, e.g. a click) change
/// the livery field under it. Returns the direction asked for (0 if none).
fn edit_livery(
    sel: &mut usize,
    livery: &mut Livery,
    keys: &ButtonInput<KeyCode>,
    extra: i32,
) -> i32 {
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
    /// Split screen: both players choose their car before the race.
    SplitSelect,
    /// Career: pick which cup to enter.
    CupSelect,
    /// Career: final standings of a finished cup.
    CupResults,
    /// Online: waiting for players (host) or for the host to start the race (guest).
    Lobby,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Quick,
    Career,
    /// Two players share the keyboard on a split screen (no shop, no career).
    Split,
    /// Up to four people race over the network (see `net.rs`): no shop, no career.
    Online,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Main,
    Career,
    /// Options hub: Display, Controls, Back.
    Options,
    /// Options > Display: window mode.
    Display,
    /// Options > Sound: music and effects volume.
    Sound,
    /// Options > Graphics: settings for slower computers.
    Graphics,
    /// Options > Controls: hub (currently just the Keyboard page).
    Controls,
    /// Options > Controls > Keyboard: key bindings.
    Keyboard,
    /// Quick play: choose how hard the rivals are.
    Difficulty,
    /// Multiplayer: the ways to play with a friend.
    Multiplayer,
    /// Multiplayer > Join: type the host's address.
    Join,
    /// Key bindings.
    Help,
}

/// Something the shop asks to confirm before taking the money.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purchase {
    /// A car of this design.
    Car(usize),
    /// Option `.1` of part slot `.0`, for the car being driven.
    Part(usize, usize),
}

/// A quick-play race set aside while the player visits the garage (Tab): resumed as it was.
pub struct SavedRace {
    state: State,
    cars: Vec<Car>,
    fx: fx::Fx,
    race_order: Vec<usize>,
    next_place: usize,
}

#[derive(Resource)]
pub struct Game {
    /// The race paused by Tab while the garage is open (quick play only).
    pub saved_race: Option<SavedRace>,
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
    /// The 20 AI drivers: skills, experience, money, cars (see `drivers.rs`).
    pub drivers: Drivers,
    /// The three drivers on the grid as cars 1..=3 (indices into `drivers.list`).
    pub field: [usize; 3],
    /// A career save file exists (checked when the menu opens).
    pub save_exists: bool,
    /// The difficulty page is choosing a new career's difficulty rather than a quick race's.
    pub career_pick: bool,
    pub save_info: String,
    /// Selected event on the career dashboard (index into `Career::sorted_events`).
    pub cup_sel: usize,
    /// First event row shown in the dashboard list.
    pub dash_top: usize,
    /// One-line feedback on the dashboard ("Joined ...", "No race booked today").
    pub dash_msg: String,
    /// The event whose details dialog is open on the dashboard (index into `Career::events`), and
    /// why joining it failed, if it did.
    pub ev_dialog: Option<usize>,
    /// The race (0-based) of the open event whose track is being viewed, and its picture
    /// (width, height, RGBA) until the scene plugin uploads it.
    pub ev_preview: Option<u32>,
    pub track_view: Option<(u32, u32, Vec<u8>)>,
    pub track_view_new: bool,
    pub dlg_msg: String,
    /// The calendar overlay is open on the dashboard, and the month shown (0 = the current one).
    pub cal_open: bool,
    pub cal_month: i32,
    /// Summary lines shown on the cup results screen.
    pub cup_msg: Vec<String>,
    /// Chosen display mode (index into DISPLAY_MODES), applied to the window by `game_update`.
    pub display: usize,
    /// How far tyre tracks are remembered, in pixels of driving per car (Options > Graphics).
    pub track_dist: u32,
    /// Anti-aliasing level (index into `AA_MODES`: off, 2x, 4x), applied to the cameras by `game_update`.
    pub aa: usize,
    /// How many particles (spray, dust, splats) are kept (index into `EFFECT_LEVELS`).
    pub effects: usize,
    /// Graphics are automatic (Options > Graphics > Preset: Auto), looked after by `watch`
    /// (see `graphics.rs`).
    pub auto_quality: bool,
    pub watch: graphics::FrameWatch,
    /// The graphics settings changed and are waiting to be saved.
    pub settings_dirty: bool,
    /// V-sync: frames wait for the display refresh (Options > Graphics), applied by `game_update`.
    pub vsync: bool,
    /// Music volume, 0 to `VOLUME_STEPS` (Options > Sound).
    pub music_volume: u32,
    /// Sound effects and engine volume, 0 to `VOLUME_STEPS` (Options > Sound).
    pub sfx_volume: u32,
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
    /// Feature bench: every new map is built from this seed instead of a random one.
    pub fixed_seed: Option<u64>,
    /// Feature bench: endless test drive: the player's stock car races alone, with no countdown,
    /// laps, finish, prizes or upgrades.
    pub solo: bool,
    /// Feature bench: how many cars are racing.
    pub solo_cars: usize,
    /// Feature bench: lane and cruise speed for the preview car.
    #[cfg(feature = "bench")]
    pub bench_loop: Option<crate::bench::BenchLoop>,
    /// Feature bench: long straight preview instead of a full circuit.
    #[cfg(feature = "bench")]
    pub bench_preview: bool,
    /// Feature bench: the preview car cruises on its lane at `bench_loop.cruise`. Off, the player
    /// drives it with the normal controls.
    #[cfg(feature = "bench")]
    pub bench_autopilot: bool,
    #[cfg(feature = "bench")]
    pub bench_feature: Option<usize>,
    /// Feature bench: snapped centre of the sliding road window.
    #[cfg(feature = "bench")]
    pub bench_window_x: f32,
    /// Feature bench: surfaces along the strip. One entry is the whole road; several repeat.
    #[cfg(feature = "bench")]
    pub bench_surfaces: Vec<crate::track::Surface>,
    /// How long the shop's test car has been (nearly) stopped, to put it back on the road.
    pub test_stuck: f32,
    /// Shop selection: the part slots, then the dials, then the Race button (`TUNE_ROWS`).
    /// Derived from `shop_cat`, `shop_row` and `shop_dial` after every shop input.
    pub shop_sel: usize,
    /// The design under the cursor on the shop's Cars tab.
    pub shop_car: usize,
    /// The row under the cursor on the shop's Paint tab.
    pub shop_paint: usize,
    /// The purchase confirmation dialog while it is open: what is for sale, and whether Buy is
    /// highlighted (else Cancel).
    pub buy_ask: Option<(Purchase, bool)>,
    /// The shop is open as the career garage (from the dashboard), not before a race.
    pub shop_garage: bool,
    /// The shop's menu is hidden (Tab or its button) so the next track shows clearly behind it.
    pub shop_hidden: bool,
    /// The part slot shown on the shop's carousel.
    pub shop_cat: usize,
    /// The shop's parent tab: 0 Upgrades (carousel and options), 1 Tuning (the dials).
    pub shop_tab: usize,
    /// Where the cursor is: 0 the tab bar, 1 the carousel, 2 the options, 3 the dials, 4 the Race
    /// button. Tab 0 walks rows 0, 1, 2, 4; tab 1 walks 0, 3, 4.
    pub shop_row: usize,
    /// The dial the cursor is on in the tuning section.
    pub shop_dial: usize,
    /// Seconds left of the "part just bought" animation in the shop's showroom, and which slot.
    pub shop_flash: f32,
    pub shop_last: usize,
    /// Mouse position in game (UI) pixels, and whether the left button was clicked this frame.
    pub mouse: Option<Vec2>,
    pub click: bool,
    /// Mouse wheel scroll this frame (positive = up).
    pub wheel: f32,
    /// The mouse moved this frame (hovering only changes the selection when it does).
    pub mouse_moved: bool,
    /// Race camera: zoom factor (1 = whole map) and the view centre in screen pixels.
    pub zoom: f32,
    /// The race view stays fully zoomed out (the map generator tuner wants the whole map).
    pub zoom_out_only: bool,
    /// Map generator tuner: the parts and dials of each car on the grid (index = place on the grid,
    /// 0 the player), kept when cars are cleared and added again.
    #[cfg(feature = "bench")]
    pub solo_tunes: Vec<Tune>,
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
    /// The last start-light number beeped (0 once "go" has sounded), None outside a start.
    beeped: Option<i32>,
    /// How loudly cars are currently scraping each other (0..=1, decays); drives the scrape loop.
    pub scrape: f32,
    /// How loudly cars are rubbing along barriers (0..=1, decays); drives the wall-scuff loop.
    pub wall_scrape: f32,
    /// Cool-down between barrier knock sounds, so a car wobbling against a wall does not rattle.
    pub wall_cd: f32,
    /// Seconds until the next car-to-car knock may sound, so rapid contact doesn't stack knocks.
    pub knock_cd: f32,
    /// Debug: MICROTOYS_AUTO lets the AI drive the player's car.
    pub autopilot: bool,
    /// The online session (hosting or joined), if one is open. See `net.rs` and the `net_*` methods.
    pub net: Option<Net>,
    /// Why the last online attempt ended (shown on the Multiplayer page).
    pub net_msg: String,
    /// The address typed on the Join page.
    pub join_text: String,
    /// Lobby: the selected row of the car panel (the `Livery` fields, then the start button).
    pub lobby_sel: usize,
    /// How to build the next online race (set just before `start_race`).
    net_setup: Option<OnlineSetup>,
    /// The online race being shown (its id), to notice when the host starts another.
    net_race: Option<u16>,
    /// Online: the host's numbering of each car in `cars` (cars[0] is always the car this machine
    /// drives, so the view, HUD and sounds need not know about online play).
    net_order: Vec<usize>,
    /// Online: the name shown for each car.
    net_names: [&'static str; 4],
    /// Online: what each car's driver was doing (the host records it, guests replay it).
    net_ctl: Vec<net::Ctl>,
    /// Host: seconds since the first human finished (the race ends for everyone after a while).
    net_end_t: f32,
    /// Online: the race is really over (everyone has finished or time ran out). Before that a
    /// player who has finished already sees the results while the others keep racing.
    pub net_over: bool,
}

/// What `start_race` needs to build an online race the same way on every machine.
struct OnlineSetup {
    seed: u64,
    /// The car (host numbering) this machine drives.
    me: usize,
    /// Liveries of the human cars, by car (host numbering). The other cars are computer drivers.
    liveries: Vec<net::LiveryBytes>,
    race_id: u16,
}

/// Names of the human drivers online, by car (host numbering).
const PLAYER_NAMES: [&str; 4] = ["Player 1", "Player 2", "Player 3", "Player 4"];

impl Game {
    /// Number of entries in the menu currently showing (the options list ends with "Back").
    pub fn menu_len(&self) -> usize {
        self.menu_items().len()
    }

    pub fn menu_items(&self) -> Vec<String> {
        match self.page {
            Page::Main => MENU_ITEMS.iter().map(|s| s.to_string()).collect(),
            Page::Help => vec!["Back".into()],
            Page::Multiplayer => vec![
                "Split Screen".into(),
                "Host Online Game".into(),
                "Join Online Game".into(),
                "Back".into(),
            ],
            Page::Join => vec![
                format!("Address: {}_", self.join_text),
                "Connect".into(),
                "Back".into(),
            ],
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
                "Sound".into(),
                "Back".into(),
            ],
            Page::Sound => vec![
                format!("Music volume: {}%", self.music_volume * 100 / VOLUME_STEPS),
                format!("Effects volume: {}%", self.sfx_volume * 100 / VOLUME_STEPS),
                "Back".into(),
            ],
            Page::Controls => vec!["Keyboard".into(), "Back".into()],
            Page::Graphics => vec![
                self.preset_label(),
                format!("Effects: {}", EFFECT_LEVELS[self.effects]),
                format!("Tyre track distance: {}", self.track_dist),
                format!("Anti-aliasing: {}", AA_MODES[self.aa]),
                format!("V-sync: {}", if self.vsync { "On" } else { "Off" }),
                "Back".into(),
            ],
            Page::Keyboard => {
                let mut v: Vec<String> = vec![format!("Keys: Player {}", self.key_set + 1)];
                v.extend(ACTIONS.iter().enumerate().map(|(i, name)| {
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
            drivers: Drivers::load().unwrap_or_default(),
            field: [0, 1, 2],
            save_exists: Career::exists(),
            career_pick: false,
            save_info: String::new(),
            cup_sel: 0,
            dash_top: 0,
            dash_msg: String::new(),
            ev_dialog: None,
            ev_preview: None,
            track_view: None,
            track_view_new: false,
            dlg_msg: String::new(),
            cal_open: false,
            cal_month: 0,
            cup_msg: vec![],
            display: 0,
            track_dist: TRACK_DIST_DEFAULT,
            aa: 0,
            effects: 0,
            auto_quality: true,
            watch: graphics::FrameWatch::default(),
            settings_dirty: false,
            vsync: true,
            music_volume: VOLUME_STEPS,
            sfx_volume: VOLUME_STEPS,
            binds: Bindings::default(),
            key_set: 0,
            rebinding: None,
            captured: None,
            display_dirty: false,
            shop_sel: 0,
            shop_car: 0,
            shop_paint: 0,
            buy_ask: None,
            shop_garage: false,
            shop_hidden: false,
            saved_race: None,
            shop_cat: 0,
            shop_tab: 0,
            shop_row: 0,
            shop_dial: 0,
            track_ready: false,
            fixed_seed: None,
            solo: false,
            solo_cars: 0,
            #[cfg(feature = "bench")]
            bench_loop: None,
            #[cfg(feature = "bench")]
            bench_preview: false,
            #[cfg(feature = "bench")]
            bench_autopilot: false,
            #[cfg(feature = "bench")]
            bench_feature: None,
            #[cfg(feature = "bench")]
            bench_window_x: crate::bench::snap_x(crate::bench::BENCH_SPAWN_X),
            #[cfg(feature = "bench")]
            bench_surfaces: vec![crate::track::Surface::Dirt],
            test_stuck: 0.0,
            shop_flash: 0.0,
            shop_last: 0,
            mouse: None,
            click: false,
            wheel: 0.0,
            mouse_moved: false,
            steer_input: 0.0,
            steer2: 0.0,
            keys2: ButtonInput::default(),
            cam2: Vec2::new(UI_W / 2.0, UI_H / 2.0),
            livery2: Livery::default(),
            split_sel: [0; 2],
            split_ready: [false; 2],
            zoom_out_only: false,
            #[cfg(feature = "bench")]
            solo_tunes: vec![Tune::default(); RIVALS.len() + 1],
            zoom: 3.0, // races start fully zoomed in (range 1..=3)
            view_zoom: 1.0,
            zoom2: 2.0,
            view_zoom2: 1.0,
            cam: Vec2::new(UI_W / 2.0, UI_H / 2.0),
            sfx: vec![],
            beeped: None,
            scrape: 0.0,
            wall_scrape: 0.0,
            wall_cd: 0.0,
            knock_cd: 0.0,
            autopilot: std::env::var("MICROTOYS_AUTO").is_ok(),
            net: None,
            net_msg: String::new(),
            join_text: String::new(),
            lobby_sel: 0,
            net_setup: None,
            net_race: None,
            net_order: vec![],
            net_names: PLAYER_NAMES,
            net_ctl: vec![],
            net_end_t: 0.0,
            net_over: false,
        };
        // Graphics start automatic; `main` then loads the saved settings or tests the computer.
        g.start_auto();
        g.start_race();
        g
    }

    /// Back to the intro menu, with a fresh demo race running behind it.
    pub fn open_menu(&mut self) {
        self.net = None; // leaving an online game says goodbye (see `Drop` in net.rs)
        if self.mode == Mode::Online {
            self.mode = Mode::Quick;
        }
        self.track_ready = true; // keep the demo map; a new one is made when the race starts
        self.menu = Some(0);
        self.menu_open = true;
        self.page = Page::Main;
        self.save_exists = Career::exists();
        self.start_race();
    }

    pub fn new_game(&mut self) {
        self.track_ready = true; // keep the demo map; a new one is made when the race starts
        self.mode = Mode::Quick;
        self.menu = None;
        self.livery = Livery::default();
        self.tune = Tune::default();
        self.money = 0;
        self.race_no = 0;
        self.last_prize = 0;
        // Quick play uses the career's garage, with every car in it: its own fleet, never saved
        // (`save_career` only writes in a career; `continue_career` loads the real one from disk).
        self.career = Career::new();
        self.career.fleet = (0..KINDS)
            .map(|kind| {
                let livery = Livery { kind, paint: kind % PAINTS.len(), ..Livery::default() };
                let mut car = [0; LIVERY_FIELDS + TUNE_FIELDS];
                car[..LIVERY_FIELDS].copy_from_slice(&livery.to_array());
                car[LIVERY_FIELDS..].copy_from_slice(&Tune::default().to_array());
                car
            })
            .collect();
        self.load_car(0);
        self.start_race();
        self.open_shop(); // the Cars carousel first, then upgrades, tuning and paint, then race
    }

    /// Two players on one screen against two rivals, on stock cars. They choose their cars first.
    pub fn new_split(&mut self) {
        self.track_ready = true; // keep the demo map; a new one is made when the race starts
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
                let livery = if p == 0 {
                    &mut self.livery
                } else {
                    &mut self.livery2
                };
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
        self.track_ready = true; // keep the demo map; a new one is made when the race starts
        self.mode = Mode::Career;
        self.career = Career::new();
        // A new career starts in a fresh world: the 20 drivers begin again too.
        self.drivers = Drivers::new();
        self.save_drivers();
        self.livery = Livery::default();
        self.tune = Tune::default();
        // Some cash and no car: the first stop is the showroom, to buy one.
        self.money = START_CASH;
        self.race_no = 0;
        self.last_prize = 0;
        self.cup_sel = 0;
        self.menu = None;
        self.dash_msg.clear();
        self.start_race();
        // The dashboard first; its Garage button leads to the cars, upgrades and tuning.
        self.dash_msg = "Welcome! Open the Garage to buy your first car".into();
        self.state = State::CupSelect;
        self.save_career();
    }

    /// Write the car being driven (look and parts) back into the fleet.
    fn sync_fleet(&mut self) {
        self.write_fleet();
    }

    fn write_fleet(&mut self) {
        let mut car = [0; LIVERY_FIELDS + TUNE_FIELDS];
        car[..LIVERY_FIELDS].copy_from_slice(&self.livery.to_array());
        car[LIVERY_FIELDS..].copy_from_slice(&self.tune.to_array());
        if let Some(slot) = self.career.fleet.get_mut(self.career.current) {
            *slot = car;
        }
    }

    /// Make fleet car `i` the one being driven.
    fn load_car(&mut self, i: usize) {
        let Some(car) = self.career.fleet.get(i).copied() else {
            return;
        };
        self.career.current = i;
        self.livery = Livery::from_array(std::array::from_fn(|k| car[k]));
        self.tune = Tune::from_array(std::array::from_fn(|k| car[LIVERY_FIELDS + k]));
    }

    /// Whether the player already has a car of design `kind` (only one of each is allowed).
    pub fn owns_design(&self, kind: usize) -> bool {
        self.career.fleet.iter().any(|c| c[0] as usize == kind)
    }

    /// Buy the car on show (its design sets the price) with stock parts and drive it from now on.
    fn buy_car(&mut self) -> bool {
        let price = CAR_PRICES[self.livery.kind];
        if self.money < price || self.owns_design(self.livery.kind) {
            return false;
        }
        self.money -= price;
        self.tune = Tune::default();
        self.career.fleet.push([0; LIVERY_FIELDS + TUNE_FIELDS]);
        self.career.current = self.career.fleet.len() - 1;
        self.write_fleet();
        true
    }

    /// Resume the saved career: mid-cup goes to the shop before the next race, otherwise the cup screen.
    pub fn continue_career(&mut self) {
        let Some(c) = Career::load() else {
            return self.new_career();
        };
        self.track_ready = true; // keep the demo map; a new one is made when the race starts
        self.mode = Mode::Career;
        let car = c.fleet.get(c.current).copied();
        self.tune = car.map_or_else(Tune::default, |a| {
            Tune::from_array(std::array::from_fn(|k| a[LIVERY_FIELDS + k]))
        });
        self.livery = car.map_or_else(Livery::default, |a| {
            Livery::from_array(std::array::from_fn(|k| a[k]))
        });
        self.money = c.money;
        self.race_no = 0;
        self.last_prize = 0;
        self.cup_sel = 0;
        self.dash_top = 0;
        self.cal_open = false;
        self.dash_msg.clear();
        self.shop_sel = 0;
        self.career = c;
        self.menu = None;
        self.start_race();
        self.shop_garage = false;
        self.state = if self.career.active.is_some() {
            State::Shop
        } else {
            State::CupSelect
        };
        if matches!(self.state, State::Shop) {
            self.open_shop(); // (no car yet: the shop opens on its Cars tab)
        }
        if self
            .career
            .active
            .is_some_and(|c| self.career.race >= CUPS[c].races)
        {
            self.finish_cup(); // closed the game on the cup's last results screen
        }
    }

    pub fn save_drivers(&self) {
        if let Err(e) = self.drivers.save() {
            warn!("could not save the drivers: {e}");
        }
    }

    pub fn save_career(&mut self) {
        self.sync_fleet();
        if self.mode != Mode::Career {
            return; // quick play's garage lives in `career` too, but must never reach the save file
        }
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
        } else if rank <= 2 {
            msg.push("You are the MicroToys CHAMPION!".into());
        } else {
            msg.push("Top two needed to advance - try again".into());
        }
        // The event is over: it leaves the calendar. Back on the dashboard, start at the top.
        self.career.finish_event();
        self.cup_sel = 0;
        self.dash_top = 0;
        msg.push(format!("Today is {}", career::date_text(self.career.day)));
        self.cup_msg = msg;
        self.state = State::CupResults;
        self.save_career();
    }

    /// Career dashboard input: Up/Down pick an event, Enter joins it (it becomes full and its days are
    /// booked), R races today's booked event, N skips to the next day, C opens the calendar.
    fn update_dashboard(&mut self, keys: &ButtonInput<KeyCode>) {
        let enter = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
        if self.cal_open {
            if keys.just_pressed(KeyCode::ArrowLeft) {
                self.cal_month -= 1;
            }
            if keys.just_pressed(KeyCode::ArrowRight) {
                self.cal_month += 1;
            }
            let mut close = enter || keys.just_pressed(KeyCode::KeyC);
            if self.click {
                let p = self.pointer();
                match p.and_then(cal_hit) {
                    Some(CalHit::Prev) => self.cal_month -= 1,
                    Some(CalHit::Next) => self.cal_month += 1,
                    Some(CalHit::Close) => close = true,
                    // A click on the panel does nothing; outside it closes the calendar.
                    None => close |= !p.is_some_and(in_calendar),
                }
            }
            if close {
                self.cal_open = false;
                self.cal_month = 0;
            }
            return;
        }
        if let Some(i) = self.ev_dialog {
            // The event dialog: Enter or the Join button books it, Backspace / Close / a click outside closes.
            let hit = self.pointer().and_then(dlg_hit);
            let click = self.click;
            if self.ev_preview.is_some() {
                // The track view: any click, Enter or Backspace goes back to the dialog.
                if click || enter || keys.just_pressed(KeyCode::Backspace) {
                    self.ev_preview = None;
                }
                return;
            }
            let races = self.career.events[i].races();
            let digit = [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
            ]
            .iter()
            .position(|&d| keys.just_pressed(d))
            .filter(|&k| (k as u32) < races);
            let row = self
                .pointer()
                .filter(|_| click)
                .and_then(|p| dlg_row_hit(p, races));
            if let Some(k) = row.or(digit) {
                // Show the race's track: build the map from its seed and properties.
                let e = self.career.events[i];
                let t = Self::build_race_track(&e, k as u32);
                self.track_view = Some(crate::minimap::track_view_rgba(&t));
                self.track_view_new = true;
                self.ev_preview = Some(k as u32);
                return;
            }
            if keys.just_pressed(KeyCode::Backspace)
                || (click && hit == Some(DlgHit::Close))
                || (click && hit.is_none() && self.mouse.is_some_and(|p| !in_dialog(p)))
            {
                self.ev_dialog = None;
            } else if (enter || (click && hit == Some(DlgHit::Join))) && self.career.events[i].full {
                // Booked already: the button leaves the event.
                let name = self.career.events[i].name();
                if self.career.leave(i) {
                    self.save_career();
                    self.dash_msg = format!("Left {name}: its days are free again");
                    self.ev_dialog = None;
                } else {
                    self.dlg_msg = "Already started - it cannot be left".into();
                }
            } else if enter || (click && hit == Some(DlgHit::Join)) {
                let tier = Some(self.player_tier());
                match self.career.join_problem(i, tier) {
                    Some(why) => self.dlg_msg = why.to_string(),
                    None => {
                        self.career.join(i, tier);
                        self.save_career();
                        let e = self.career.events[i];
                        let days = if e.races() == 1 { "day" } else { "days" };
                        self.dash_msg = format!(
                            "Joined {}: {} {} booked from {}",
                            e.name(),
                            e.races(),
                            days,
                            career::short_date(e.start)
                        );
                        self.ev_dialog = None;
                    }
                }
            }
            return;
        }
        let list = self.career.sorted_events(self.player_tier());
        let n = list.len();
        if n > 0 {
            if keys.just_pressed(KeyCode::ArrowDown) {
                self.cup_sel = (self.cup_sel + 1) % n;
            }
            if keys.just_pressed(KeyCode::ArrowUp) {
                self.cup_sel = (self.cup_sel + n - 1) % n;
            }
            if keys.just_pressed(KeyCode::PageDown) {
                self.cup_sel = (self.cup_sel + DASH_ROWS).min(n - 1);
            }
            if keys.just_pressed(KeyCode::PageUp) {
                self.cup_sel = self.cup_sel.saturating_sub(DASH_ROWS);
            }
        }
        self.cup_sel = self.cup_sel.min(n.saturating_sub(1));
        let mut join = enter;
        let mut race = keys.just_pressed(KeyCode::KeyR);
        let mut cal = keys.just_pressed(KeyCode::KeyC);
        let mut skip = keys.just_pressed(KeyCode::KeyN);
        let mut menu = keys.just_pressed(KeyCode::KeyM);
        let mut garage = keys.just_pressed(KeyCode::KeyG);
        if let Some(hit) = self.pointer().and_then(cup_hit) {
            match hit {
                DashHit::Row(r) if self.dash_top + r < n => {
                    self.cup_sel = self.dash_top + r;
                    join |= self.click;
                }
                DashHit::Row(_) => {}
                DashHit::Race => race |= self.click,
                DashHit::Calendar => cal |= self.click,
                DashHit::SkipDay => skip |= self.click,
                DashHit::Menu => menu |= self.click,
                DashHit::Garage => garage |= self.click,
            }
        }
        // The mouse wheel scrolls the list; the selection follows into view.
        if self.wheel != 0.0 && n > DASH_ROWS {
            let step = if self.wheel > 0.0 { -1 } else { 1 };
            let top = (self.dash_top as i32 + step).clamp(0, (n - DASH_ROWS) as i32) as usize;
            self.dash_top = top;
            self.cup_sel = self.cup_sel.clamp(top, top + DASH_ROWS - 1);
        }
        // Keep the selected event in view.
        if self.cup_sel < self.dash_top {
            self.dash_top = self.cup_sel;
        } else if self.cup_sel >= self.dash_top + DASH_ROWS {
            self.dash_top = self.cup_sel + 1 - DASH_ROWS;
        }
        if join && n > 0 {
            // Open the event's dialog: all the details, then Join from there.
            self.ev_dialog = Some(list[self.cup_sel]);
            self.ev_preview = None;
            self.dlg_msg.clear();
            return;
        }
        if race {
            match self.career.today_event() {
                Some(i) => return self.begin_event(i),
                None => {
                    self.dash_msg = "No race booked for today - join an event, then skip days until it starts".into()
                }
            }
        }
        if skip {
            self.skip_day();
        }
        if cal {
            self.cal_open = true;
            self.cal_month = 0;
        }
        if garage {
            self.open_garage();
        }
        if menu {
            self.open_menu();
        }
    }

    /// Open the garage from the dashboard: the shop (cars, upgrades, tuning) with no race ahead.
    pub fn open_garage(&mut self) {
        self.dash_msg.clear();
        self.shop_garage = true;
        self.open_shop();
    }

    /// Move the calendar on one day without racing; a booked event that starts today is missed.
    fn skip_day(&mut self) {
        let missed = self.career.today_event().map(|i| self.career.events[i].name());
        self.career.advance_day();
        self.save_career();
        let today = career::date_text(self.career.day);
        self.dash_msg = match missed {
            Some(name) => format!("Missed {name}! It is now {today}"),
            None => format!("It is now {today}"),
        };
    }

    /// The player is booked into event `i` and it is today: set up the cup or single race and go to the shop.
    fn begin_event(&mut self, i: usize) {
        let Some(e) = self.career.events.get(i).copied() else {
            return;
        };
        if self.career.fleet.is_empty() {
            self.dash_msg = "You need a car first - open the Garage".into();
            return;
        }
        self.career.start_event(i);
        self.career.active = e.cup;
        if e.cup.is_some() {
            self.career.race = 0;
            self.career.points = [0; 4];
        }
        self.dash_msg.clear();
        self.shop_garage = false;
        self.shop_sel = 0;
        self.save_career(); // (`open_shop` picks this race's rivals)
        self.open_shop();
    }

    /// The map of the coming career race, built from the event's seed and track properties.
    fn career_race_track(&self) -> Option<Track> {
        if self.mode != Mode::Career {
            return None;
        }
        let (e, k) = self.running_event()?;
        Some(Self::build_race_track(&e, k))
    }

    /// Build race `k` of event `e` from its fixed seed and properties: always the same map.
    fn build_race_track(e: &crate::career::Event, k: u32) -> Track {
        use crate::track::spec::{self, CrossPick, MapSpec};
        let m = e.race_map(k);
        let mut s = MapSpec::new();
        s.theme = Some(m.theme);
        s.cross = [CrossPick::None, CrossPick::Flat, CrossPick::Jump, CrossPick::Bridge][m.cross];
        s.set_feature(spec::PUDDLES, Some(career::PUDDLE_COUNTS[m.puddles]));
        s.set_feature(spec::MUD, Some(career::MUD_COUNTS[m.mud]));
        s.set_feature(spec::HILLS, Some(career::HILL_COUNTS[m.hills]));
        let before = spec::get();
        spec::set(s);
        crate::gfx::rng::srand(m.seed);
        let track = Track::generate_varied(4);
        spec::set(before);
        track
    }

    /// The tier the player drives in: how many drivers are stronger decides the band.
    pub fn player_tier(&self) -> usize {
        let me = self.player_strength();
        let stronger = self
            .drivers
            .list
            .iter()
            .filter(|d| d.overall_strength() > me)
            .count();
        career::tier_of_rank(stronger, self.drivers.list.len() + 1)
    }

    /// Draw the rivals of the coming race from the tier the running event sets for it. A cup
    /// draws them once, before its first race, and keeps the same three drivers to the end.
    fn set_race_field(&mut self) {
        let Some(e) = self.career.events.iter().find(|e| e.started).copied() else {
            return;
        };
        if e.cup.is_some() && self.career.race > 0 {
            return;
        }
        let window = career::tier_window(e.race_tier(0));
        let me = self.player_strength();
        self.career.field = self.drivers.pick_field(window, Some(me)).map(|d| d as u32);
    }

    /// The event being raced, and which of its races is next or running (0-based).
    pub fn running_event(&self) -> Option<(crate::career::Event, u32)> {
        let e = self.career.events.iter().find(|e| e.started).copied()?;
        Some((e, if e.cup.is_some() { self.career.race } else { 0 }))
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
            if self.page == Page::Join {
                self.type_address(keys);
            }
            // The mouse highlights the item under it; a click chooses it.
            if let Some(i) = self.pointer().and_then(|p| menu_hit(p, n)) {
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
            let dir = keys.just_pressed(KeyCode::ArrowRight) as i32
                - keys.just_pressed(KeyCode::ArrowLeft) as i32;
            if self.page == Page::Graphics && sel < GRAPHICS_ROWS && dir != 0 {
                self.step_graphics(sel, dir);
            }
            if self.page == Page::Sound && sel < SOUND_ROWS && dir != 0 {
                // Left / Right stop at either end, so holding one never jumps from silent to full.
                let v = self.volume_mut(sel);
                *v = v.saturating_add_signed(dir).min(VOLUME_STEPS);
                self.settings_dirty = true;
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
                    Page::Sound => {
                        self.page = Page::Options;
                        sel = 3;
                    }
                    Page::Difficulty if self.career_pick => {
                        self.career_pick = false;
                        self.page = Page::Career;
                        sel = self.save_exists as usize;
                    }
                    Page::Difficulty => {
                        self.page = Page::Main;
                        sel = 0;
                    }
                    Page::Multiplayer => {
                        self.page = Page::Main;
                        sel = 2;
                    }
                    Page::Join => {
                        self.page = Page::Multiplayer;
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
                    3 => {
                        self.page = Page::Sound;
                        self.menu = Some(0);
                    }
                    _ => {
                        self.page = Page::Main;
                        self.menu = Some(3);
                    }
                },
                Page::Sound => {
                    if sel < SOUND_ROWS {
                        // Enter or a click adds a step, wrapping from full back to silent.
                        let v = self.volume_mut(sel);
                        *v = (*v + 1) % (VOLUME_STEPS + 1);
                        self.settings_dirty = true;
                    } else {
                        self.page = Page::Options;
                        self.menu = Some(3);
                    }
                }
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
                Page::Multiplayer => match sel {
                    0 => self.new_split(),
                    1 => self.start_host(),
                    2 => {
                        self.net_msg.clear();
                        self.page = Page::Join;
                        self.menu = Some(0);
                    }
                    _ => {
                        self.page = Page::Main;
                        self.menu = Some(2);
                    }
                },
                Page::Join => {
                    if sel < 2 {
                        self.start_join();
                    } else {
                        self.page = Page::Multiplayer;
                        self.menu = Some(2);
                    }
                }
                Page::Difficulty if self.career_pick => {
                    self.career_pick = false;
                    if sel < DIFFICULTIES.len() {
                        self.new_career();
                        self.career.difficulty = sel;
                        self.save_career();
                    } else {
                        self.page = Page::Career;
                        self.menu = Some(self.save_exists as usize);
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
                        self.career_pick = true;
                        self.page = Page::Difficulty;
                        self.menu = Some(self.career.difficulty.min(2));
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

    /// The volume changed by row `row` of Options > Sound.
    fn volume_mut(&mut self, row: usize) -> &mut u32 {
        if row == 0 {
            &mut self.music_volume
        } else {
            &mut self.sfx_volume
        }
    }

    /// What the music's loudness is multiplied by.
    pub fn music_gain(&self) -> f32 {
        volume_gain(self.music_volume)
    }

    /// What the loudness of sound effects and engines is multiplied by.
    pub fn sfx_gain(&self) -> f32 {
        volume_gain(self.sfx_volume)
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
        self.settings_dirty = true;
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
                    self.start_test();
                } else {
                    // (the fixed presets leave anti-aliasing alone, but not what Auto chose)
                    if self.auto_quality {
                        self.aa = 0;
                    }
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

    #[cfg(feature = "bench")]
    fn generate_track_map(&self) -> Track {
        if self.bench_preview {
            let seed = self.fixed_seed.unwrap_or(0);
            Track::generate_bench(
                self.bench_feature.unwrap_or(0),
                self.bench_window_x,
                seed,
                &self.bench_surfaces,
            )
        } else {
            Track::generate()
        }
    }

    /// Recentres the infinite-strip window on the car without moving it.
    #[cfg(feature = "bench")]
    pub fn slide_bench_road(&mut self) {
        if !self.bench_preview || self.cars.is_empty() {
            return;
        }
        let center = crate::bench::snap_x(self.cars[0].pos.x);
        if center == self.bench_window_x {
            return;
        }
        self.bench_window_x = center;
        let seed = self.fixed_seed.unwrap_or(0);
        crate::gfx::rng::srand(seed);
        let snap = self.bench_car_snapshot();
        self.track = self.generate_track_map();
        self.track_dirty = true;
        self.bench_car_restore(snap);
    }

    #[cfg(feature = "bench")]
    fn bench_car_snapshot(&self) -> Option<(Vec2, f32, f32)> {
        self.cars.first().map(|c| (c.pos, c.angle, c.speed))
    }

    #[cfg(feature = "bench")]
    fn bench_car_restore(&mut self, snap: Option<(Vec2, f32, f32)>) {
        let Some((pos, angle, speed)) = snap else {
            return;
        };
        if let Some(car) = self.cars.first_mut() {
            car.pos = pos;
            car.angle = angle;
            car.speed = speed;
        }
    }

    /// Feature bench: lane and start of the preview car for the current map. The cruise speed is
    /// the tuner's, so it survives a rebuild.
    #[cfg(feature = "bench")]
    pub fn refresh_bench_loop(&mut self) {
        let mut loop_ = crate::bench::compute_bench_loop(&self.track);
        if let Some(old) = self.bench_loop {
            loop_.cruise = old.cruise;
        }
        self.bench_loop = Some(loop_);
    }

    #[cfg(not(feature = "bench"))]
    fn generate_track_map(&self) -> Track {
        Track::generate()
    }

    /// Feature bench: builds the map of `seed` again (after a track value changed) and, if a race
    /// is on, restarts it on that map, closing any menu.
    #[cfg(feature = "bench")]
    pub fn rebuild_track(&mut self, seed: u64) {
        let on_bench_race = self.bench_preview
            && matches!(self.state, State::Race | State::Countdown(_))
            && self.net.is_none()
            && self.cars.first().is_some();
        let snap = if on_bench_race {
            self.bench_car_snapshot()
        } else {
            None
        };
        crate::gfx::rng::srand(seed);
        self.track = self.generate_track_map();
        self.track_dirty = true;
        self.refresh_bench_loop();
        if (matches!(self.state, State::Race | State::Countdown(_))
            || (self.solo && matches!(self.state, State::Results)))
            && self.net.is_none()
        {
            // Straight into the race: no splash, menu or pause screen over the result.
            self.splash = false;
            self.menu = None;
            self.menu_open = false;
            self.paused = false;
            self.pause_opts = None;
            self.track_ready = true;
            if on_bench_race {
                self.bench_car_restore(snap);
            } else {
                self.start_race();
            }
        }
    }

    pub fn start_race(&mut self) {
        let online = self.net_setup.take();
        if let Some(o) = &online {
            // Online, the host's seed makes every machine build the same map.
            crate::gfx::rng::srand(o.seed);
            self.track_ready = false;
            self.track = Track::generate();
        } else if !std::mem::take(&mut self.track_ready) {
            // A new random map every race (unless the shop already made the next one, or the
            // bench pins the seed so tweaks are always compared on the same map).
            if let Some(seed) = self.fixed_seed {
                crate::gfx::rng::srand(seed);
            }
            self.track = self.generate_track_map();
        }
        self.track_dirty = true;
        self.beeped = None; // a restart counts down from the top again
        #[cfg(feature = "bench")]
        if self.bench_preview {
            self.refresh_bench_loop();
        }
        let p0 = self.track.points[0];
        let dir = (self.track.points[1] - p0).normalize();
        let nrm = Vec2::new(-dir.y, dir.x);
        let angle = dir.y.atan2(dir.x);
        let slot = |i: usize| {
            p0 - dir * (20.0 + 38.0 * (i / 2) as f32)
                + nrm * if i.is_multiple_of(2) { -16.0 } else { 16.0 }
        };

        self.pick_field();
        self.cars.clear();
        self.fx.clear();
        // The road starts with the laps of earlier traffic set on the track's features (0 = clean).
        self.fx
            .lay_old_tracks(&self.track, crate::track::spec::tyre_laps());
        if let Some(o) = online {
            self.build_online_cars(&o, angle, &slot);
            return;
        }
        // The feature bench can start with no cars on the map at all.
        let empty_grid = self.solo && self.solo_cars == 0;
        let mut player = Car::new(slot(3), angle, self.livery.color(), true);
        self.livery.apply(&mut player);
        // Test driving uses the stock car, so tweaks are judged without any upgrades.
        if !self.solo {
            self.tune.apply(&mut player);
        }
        // The map generator tuner gives every car on the grid its own parts.
        #[cfg(feature = "bench")]
        if self.solo {
            self.solo_tunes[0].apply(&mut player);
        }
        if !empty_grid {
            self.cars.push(player);
        }
        #[cfg(feature = "bench")]
        if self.bench_preview {
            if let Some(loop_) = self.bench_loop {
                if let Some(car) = self.cars.first_mut() {
                    car.pos = loop_.start_pos;
                    car.angle = loop_.start_angle;
                    car.speed = loop_.cruise;
                }
            }
        }
        // Rivals drive the other designs, so nobody shares the player's.
        let other_kinds: Vec<usize> = (0..car::KINDS)
            .filter(|&k| {
                k != self.livery.kind && !(self.mode == Mode::Split && k == self.livery2.kind)
            })
            .collect();
        let wants = self.field.map(|d| self.drivers.list[d].paint);
        let rival_paints = rival_paints(self.livery.paint, wants);
        let split = self.mode == Mode::Split && self.menu.is_none();
        let rival_paints = if split {
            // Player 2 has a car of their own; only two rivals race.
            let mut p2 = Car::new(slot(2), angle, self.livery2.color(), true);
            self.livery2.apply(&mut p2);
            self.tune.apply(&mut p2);
            self.cars.push(p2);
            let r = split_rival_paints(self.livery.paint, self.livery2.paint, wants);
            [r[0], r[1], 0]
        } else {
            rival_paints
        };
        let rivals = if self.solo {
            self.solo_cars.saturating_sub(1).min(RIVALS.len())
        } else if split {
            2
        } else {
            RIVALS.len()
        };
        // The drivers pick a car each and set it up for this road (the demo and the bench use
        // stock cars, so nothing changes in the garages).
        let setups: Vec<(usize, Tune)> = if self.menu.is_some() || self.solo {
            (0..rivals)
                .map(|i| (other_kinds[i % other_kinds.len()], Tune::default()))
                .collect()
        } else {
            let paved = self.track.paved();
            self.drivers
                .prepare_field(&self.field[..rivals], &other_kinds, paved)
        };
        for i in 0..rivals {
            #[allow(unused_mut)]
            let mut rival = self.rival_car(i, angle, slot(i), rival_paints[i], setups[i]);
            #[cfg(feature = "bench")]
            if self.solo {
                self.solo_tunes[i + 1].apply(&mut rival);
            }
            self.cars.push(rival);
        }
        self.next_place = 1;
        // The demo behind the menu drives off immediately; a real race gets the countdown.
        self.state = if self.menu.is_some() || self.solo {
            State::Race
        } else {
            State::Countdown(3.0)
        };
    }

    /// Who races on the grid this time: the cup's drivers in a career, otherwise three drivers
    /// of about the chosen difficulty (the best three behind the menu).
    fn pick_field(&mut self) {
        if self.menu.is_some() {
            self.field = self.drivers.ranking()[..3].try_into().unwrap_or([0, 1, 2]);
        } else if self.mode == Mode::Career && !self.solo {
            self.field = self.career.field.map(|d| d as usize);
        } else if !self.solo && matches!(self.mode, Mode::Quick | Mode::Split) {
            let window = career::QUICK_RANKS[self.difficulty.min(2)];
            self.field = self.drivers.pick_field(window, Some(self.player_strength()));
        }
    }

    /// How strong the player is (skill from races driven, plus their fitted car), for matching
    /// them with rivals of about their own strength.
    fn player_strength(&self) -> f32 {
        crate::drivers::player_strength(&self.tune, self.career.races)
    }

    /// Rival `i` of the grid: its look, personality, skills and the car (`kind`, `tune`) its driver
    /// chose for this road.
    fn rival_car(
        &self,
        i: usize,
        angle: f32,
        pos: Vec2,
        paint: usize,
        (kind, tune): (usize, Tune),
    ) -> Car {
        let driver = &self.drivers.list[self.field[i]];
        let mut rival = Car::new(pos, angle, PAINTS[paint].1, false);
        rival.stripe = RIVAL_STRIPES[i];
        rival.stripe_color = PAINTS[contrast_paint(paint)].1;
        rival.logo = RIVAL_LOGOS[i];
        rival.logo_color = rival.stripe_color;
        rival.kind = kind; // (before the tune: each design has its own performance)
        tune.apply(&mut rival);
        if self.menu.is_some() {
            // The menu demo shows everyone driving as well as they can, and has no ramming: the
            // madman drives a tidy race like everyone else.
            rival.skill = 1.0;
            rival.personality = if driver.personality == Personality::Madman {
                Personality::Hurricane
            } else {
                driver.personality
            };
        } else {
            rival.skill = driver.overall();
            rival.aspects = Some(driver.skills);
            rival.personality = driver.personality;
        }
        rival
    }

    /// Feature tuner: takes every car off the map (and out of the rebuilt maps to come).
    #[cfg(feature = "bench")]
    pub fn clear_solo_cars(&mut self) {
        self.cars.clear();
        self.solo_cars = 0;
        self.next_place = 1;
    }

    /// Feature tuner: puts one more car on the start grid (the first is the player, driven by the
    /// autopilot; the rest are rivals). The count is kept in `solo_cars`, so a rebuilt map starts
    /// with the same cars. Does nothing when the grid is full.
    #[cfg(feature = "bench")]
    pub fn add_solo_car(&mut self) {
        let i = self.cars.len();
        if i > RIVALS.len() || self.track.points.len() < 2 {
            return;
        }
        let p0 = self.track.points[0];
        let dir = (self.track.points[1] - p0).normalize();
        let nrm = Vec2::new(-dir.y, dir.x);
        let angle = dir.y.atan2(dir.x);
        let slot = |k: usize| {
            p0 - dir * (20.0 + 38.0 * (k / 2) as f32)
                + nrm * if k.is_multiple_of(2) { -16.0 } else { 16.0 }
        };
        let mut car = if i == 0 {
            let mut player = Car::new(slot(3), angle, self.livery.color(), true);
            self.livery.apply(&mut player);
            player
        } else {
            let other_kinds: Vec<usize> = (0..car::KINDS)
                .filter(|&k| k != self.livery.kind)
                .collect();
            let wants = self.field.map(|d| self.drivers.list[d].paint);
            let paints = rival_paints(self.livery.paint, wants);
            let kind = other_kinds[(i - 1) % other_kinds.len()];
            self.rival_car(i - 1, angle, slot(i - 1), paints[i - 1], (kind, Tune::default()))
        };
        self.solo_tunes[i].apply(&mut car);
        self.cars.push(car);
        self.solo_cars = self.cars.len();
    }

    /// Queue the start-light beeps: one as each countdown number appears and another on "go".
    fn count_beeps(&mut self) {
        let count = match self.state {
            State::Countdown(t) if self.menu.is_none() => Some(t.ceil() as i32),
            // "Go" only follows a countdown, not a race that is merely resumed.
            State::Race if self.menu.is_none() && self.beeped.is_some() => Some(0),
            _ => None,
        };
        // Only downwards: an online guest's timer may be nudged back up by the host.
        if let Some(n) = count {
            if self.beeped.is_none_or(|last| n < last) {
                self.beeped = Some(n);
                self.sfx.push(sfx::Sfx::Beep { go: n == 0 });
            }
        } else {
            self.beeped = None;
        }
    }

    /// Returns true when the game should quit.
    pub fn update(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) -> bool {
        let quit = self.update_frame(dt, keys);
        self.count_beeps();
        quit
    }

    /// One frame of `update`, without the start beeps.
    fn update_frame(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) -> bool {
        self.net_tick(dt);
        if self.net.is_some() && self.paused && self.menu.is_none() {
            // Other people are still driving, so the race goes on behind the pause screen
            // (this car just coasts: the pause menu uses the driving keys).
            let idle = ButtonInput::<KeyCode>::default();
            match self.state {
                State::Countdown(t) => {
                    let t = t - dt;
                    self.state = if t <= 0.0 {
                        State::Race
                    } else {
                        State::Countdown(t)
                    };
                }
                State::Race => self.update_race(dt, &idle),
                _ => {}
            }
        }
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
        // Quick play only: Tab sets the race aside and opens the garage on the same map; Tab again
        // (or START RACE) resumes the race where it was.
        if self.net.is_none() && keys.just_pressed(KeyCode::Tab) {
            if self.saved_race.is_some() && matches!(self.state, State::Shop) {
                self.resume_race();
                return false;
            }
            if self.mode == Mode::Quick
                && !self.solo
                && !self.paused
                && matches!(self.state, State::Race | State::Countdown(_))
            {
                self.paused = false;
                self.shop_sel = 0;
                self.saved_race = Some(SavedRace {
                    state: self.state,
                    cars: std::mem::take(&mut self.cars),
                    fx: std::mem::replace(&mut self.fx, fx::Fx::new()),
                    race_order: self.race_order.clone(),
                    next_place: self.next_place,
                });
                self.fx.mark_dist = self.track_dist as f32;
                self.open_shop_with(false);
                return false;
            }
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
        if matches!(self.state, State::Lobby) && keys.just_pressed(KeyCode::Escape) {
            self.leave_online(String::new()); // back out of the lobby
            return false;
        }
        if matches!(self.state, State::Shop)
            && self.buy_ask.is_some()
            && keys.just_pressed(KeyCode::Escape)
        {
            self.buy_ask = None; // closes the dialog rather than pausing
            return false;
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
                if let Some(i) = pause_hit(p) {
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
                if self.mode == Mode::Online {
                    // The others may still be racing behind the results: keep the race going.
                    if !self.net_over {
                        self.update_race_online(dt, keys);
                    }
                    // Only the host can start the next race, once it is over; guests wait.
                    if self.net_over && (keys.just_pressed(KeyCode::Enter) || clicked) {
                        self.host_start_race();
                    }
                } else if (keys.just_pressed(KeyCode::Enter) || clicked) && self.mode == Mode::Split
                {
                    self.start_race(); // another race on a new map, same cars
                } else if keys.just_pressed(KeyCode::Enter) || clicked {
                    let cup_done = self.mode == Mode::Career
                        && self
                            .career
                            .active
                            .is_some_and(|c| self.career.race >= CUPS[c].races);
                    if cup_done {
                        self.finish_cup();
                    } else if self.mode == Mode::Career && self.career.active.is_none() {
                        // A single race: its event is over, back to the dashboard.
                        self.career.finish_event();
                        self.cup_sel = 0;
                        self.dash_top = 0;
                        self.save_career();
                        self.state = State::CupSelect;
                    } else {
                        self.open_shop();
                    }
                }
            }
            State::SplitSelect => self.update_split_select(keys),
            State::Lobby => self.update_lobby(keys),
            State::CupResults => {
                let clicked = self.click
                    && self
                        .mouse
                        .is_some_and(|p| in_centered_rect(p, CUP_BTN_Y, NEXT_BTN.1, NEXT_BTN.2));
                if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) || clicked
                {
                    self.state = State::CupSelect;
                }
            }
            State::CupSelect => self.update_dashboard(keys),
            State::Shop => {
                self.drive_test(dt);
                self.update_shop(keys);
            }
        }
        false
    }

    /// The name of each car in tables, by car index.
    pub fn car_names(&self) -> [&'static str; 4] {
        if self.mode == Mode::Online {
            self.net_names
        } else if self.mode == Mode::Split {
            let name = |i: usize| self.drivers.list[self.field[i]].name;
            ["Player 1", "Player 2", name(0), name(1)]
        } else {
            let name = |i: usize| self.drivers.list[self.field[i]].name;
            ["You", name(0), name(1), name(2)]
        }
    }

    /// The colour of each car in tables and the HUD: the player, then the three rivals.
    pub fn car_colors(&self) -> [Color; 4] {
        if self.mode == Mode::Online && self.cars.len() == 4 {
            return std::array::from_fn(|i| self.cars[i].color);
        }
        let wants = self.field.map(|d| self.drivers.list[d].paint);
        let r = rival_paints(self.livery.paint, wants);
        if self.mode == Mode::Split {
            let r = split_rival_paints(self.livery.paint, self.livery2.paint, wants);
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
        self.open_shop_with(true);
    }

    /// Put the race set aside by Tab back on the road with the car as the garage left it.
    fn resume_race(&mut self) {
        let Some(s) = self.saved_race.take() else {
            return;
        };
        self.state = s.state;
        self.cars = s.cars;
        self.fx = s.fx;
        self.race_order = s.race_order;
        self.next_place = s.next_place;
        if let Some(car) = self.cars.first_mut() {
            self.livery.apply(car);
            self.tune.retune(car);
        }
        self.paused = false;
        self.shop_sel = 0;
    }

    /// `open_shop`; with `new_track` false the map on screen stays and the shop does not reset
    /// the effects (the Tab garage visit during a race).
    fn open_shop_with(&mut self, new_track: bool) {
        if new_track {
            self.saved_race = None;
        }
        // (A garage visit mid-race keeps the rivals already on the grid.)
        if self.mode == Mode::Career && new_track {
            self.set_race_field();
        }
        self.state = State::Shop;
        self.shop_hidden = false;
        self.buy_ask = None;
        self.shop_sel = 0;
        self.shop_cat = 0;
        // The garage opens on its carousel of cars; a pre-race shop on the upgrades.
        // Quick play starts there too, before its first race.
        let garage = (self.mode == Mode::Career && (self.shop_garage || self.career.fleet.is_empty()))
            || (self.mode == Mode::Quick && self.race_no == 0 && new_track);
        self.shop_tab = if garage { 2 } else { 0 };
        self.shop_car = self
            .career
            .fleet
            .get(self.career.current)
            .map_or(0, |c| c[0] as usize);
        self.shop_row = if self.shop_tab == 2 { 6 } else { 0 };
        self.shop_dial = 0;
        self.tune_view = self.tune.fitted.map(|f| f as usize);
        // A career race is built from its own seed and properties; anything else is random.
        // The garage keeps the map already on screen.
        if new_track && !(self.shop_garage && self.mode == Mode::Career) {
            self.track = self.career_race_track().unwrap_or_else(|| Track::generate_varied(4));
            self.track_ready = true;
            self.track_dirty = true;
        }
        if new_track {
            self.fx.clear();
            self.fx
                .lay_old_tracks(&self.track, crate::track::spec::tyre_laps());
        }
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

    /// Quick play's car carousel: no car has been picked yet, so none is on the road (the test
    /// drive stands still and its car, minimap marker included, is not shown).
    pub fn choosing_car(&self) -> bool {
        self.mode == Mode::Quick && matches!(self.state, State::Shop) && self.shop_tab == 2
    }

    /// The shop's test drive: the player's car races round the next track on its own, alone.
    /// It is retuned every frame to what the cursor shows, so a part takes effect at once.
    fn drive_test(&mut self, dt: f32) {
        if self.cars.is_empty() || self.choosing_car() {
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

    /// What an option costs: nothing in quick play, where there is no money.
    pub fn part_price(&self, slot: usize, option: usize) -> u32 {
        if self.mode == Mode::Quick {
            0
        } else {
            PARTS[slot][option].price
        }
    }

    /// Fit the part under the cursor, buying it first if it is not owned yet and affordable
    /// (callers that charge for it ask first, see `choose_part`).
    fn use_part(&mut self, slot: usize, option: usize) {
        if self.mode == Mode::Career && self.career.fleet.is_empty() {
            return; // no car to fit it to
        }
        if self.tune.is_owned(slot, option) {
            self.tune.fit(slot, option);
        } else if self.money >= self.part_price(slot, option) {
            self.money -= self.part_price(slot, option);
            self.tune.buy(slot, option);
            self.shop_flash = FLASH_TIME;
            self.shop_last = slot;
        }
    }

    /// Enter or a click on a part option: fit it, or ask first if it has to be paid for.
    fn choose_part(&mut self, slot: usize, option: usize) {
        let price = self.part_price(slot, option);
        let has_car = !(self.mode == Mode::Career && self.career.fleet.is_empty());
        if has_car && !self.tune.is_owned(slot, option) && price > 0 && self.money >= price {
            // Cancel first: a second Enter spends nothing.
            self.buy_ask = Some((Purchase::Part(slot, option), false));
        } else {
            self.use_part(slot, option);
        }
    }

    /// Shop input. A parent selector picks Upgrades (a carousel of part slots with its options
    /// below) or Tuning (the dials); the Race button is below both. Left/Right turn the selector or
    /// carousel (or move between options / turn a dial), Up/Down change row, Enter fits the part
    /// under the cursor or buys it, and the mouse does the same by hovering and clicking.
    fn update_shop(&mut self, keys: &ButtonInput<KeyCode>) {
        if self.buy_ask.is_some() {
            self.update_buy_dialog(keys); // nothing else reacts while it is open
            return;
        }
        let pressed = |k| keys.just_pressed(k);
        // Tab or the corner button hides the menu to look at the track; nothing else reacts then.
        let on_btn = self.click && self.pointer().is_some_and(crate::ui::on_menu_btn);
        if on_btn && self.saved_race.is_some() {
            self.resume_race();
            return;
        }
        if pressed(KeyCode::Tab) || on_btn {
            self.shop_hidden = !self.shop_hidden;
            return;
        }
        if self.shop_hidden {
            return;
        }
        let mut act = pressed(KeyCode::Enter) || pressed(KeyCode::Space);
        let mut go = false;
        let mut back = false;
        let can_back = self.shop_can_go_back();
        let tabs = SHOWN_TABS.len();
        let no_car = self.mode == Mode::Career && self.career.fleet.is_empty();
        if no_car {
            self.shop_tab = 2; // parts and dials need a car: the Cars tab is the only way on
        }
        if self.shop_tab == 2 && self.shop_row == 0 && !self.carousel_has_tabs() {
            self.shop_row = 6; // no tab buttons on this carousel
        }
        if self.shop_row == 5 && !can_back {
            self.shop_row = 4;
        }
        let dir = pressed(KeyCode::ArrowRight) as i32 - pressed(KeyCode::ArrowLeft) as i32;
        let (up, down) = (pressed(KeyCode::ArrowUp), pressed(KeyCode::ArrowDown));
        let cat = self.shop_cat;
        let mut step = down as i32 - up as i32;
        match self.shop_row {
            0 => {
                if dir != 0 {
                    let pos = SHOWN_TABS.iter().position(|&t| t == self.shop_tab).unwrap_or(0);
                    self.open_tab(SHOWN_TABS[(pos as i32 + dir).rem_euclid(tabs as i32) as usize]);
                }
                if act {
                    step = 1;
                }
            }
            1 => {
                if dir != 0 {
                    self.set_shop_cat(cat_at(cat, dir));
                }
                if act {
                    step = 1;
                }
            }
            2 => {
                let view = self.tune_view[cat] as i32 + dir;
                self.tune_view[cat] = view.clamp(0, OPTIONS as i32 - 1) as usize;
            }
            3 => {
                self.tune.turn_dial(self.shop_dial, dir);
                if up && self.shop_dial > 0 {
                    self.shop_dial -= 1;
                    step = 0;
                } else if down && self.shop_dial + 1 < DIALS {
                    self.shop_dial += 1;
                    step = 0;
                }
            }
            // The Paint tab: Up/Down pick a row, Left/Right change it.
            7 => {
                if dir != 0 {
                    self.paint_step(self.shop_paint, dir);
                }
                if up && self.shop_paint > 0 {
                    self.shop_paint -= 1;
                    step = 0;
                } else if down && self.shop_paint + 1 < PAINT_ROWS {
                    self.shop_paint += 1;
                    step = 0;
                }
            }
            // The Cars tab: Left/Right turn the carousel of designs.
            6 => {
                self.shop_car = (self.shop_car as i32 + dir).rem_euclid(KINDS as i32) as usize;
            }
            // Left of the Race button is Back (where there is one); Right returns.
            4 if dir < 0 && can_back => self.shop_row = 5,
            5 if dir > 0 => self.shop_row = 4,
            5 if step != 0 => self.shop_row = 4,
            _ => {}
        }
        if self.shop_row < 2 || self.shop_row == 3 {
            act = false;
        }
        if step != 0 {
            let rows: &[usize] = match self.shop_tab {
                0 => &[0, 1, 2, 4],
                2 if self.carousel_has_tabs() => &[0, 6, 4],
                2 => &[6, 4],
                3 => &[0, 7, 4],
                _ => &[0, 3, 4],
            };
            let pos = rows.iter().position(|&r| r == self.shop_row).unwrap_or(0);
            let to = (pos as i32 + step).clamp(0, rows.len() as i32 - 1) as usize;
            self.shop_row = rows[to];
            if self.shop_row == 3 {
                self.shop_dial = if step > 0 { 0 } else { DIALS - 1 };
            }
            if self.shop_row == 7 {
                self.shop_paint = if step > 0 { 0 } else { PAINT_ROWS - 1 };
            }
        }
        if let Some(hit) = self.pointer().and_then(|p| shop_hit(p, self.shop_tab)) {
            match hit {
                ShopHit::Tab(t) => {
                    // (A carousel without tab buttons ignores the pointer there.)
                    if self.shop_tab != 2 || self.carousel_has_tabs() {
                        self.shop_row = 0;
                        if self.click {
                            self.open_tab(t);
                        }
                    }
                    act = false;
                }
                ShopHit::Cat(off) => {
                    self.shop_row = 1;
                    if self.click && off != 0 {
                        self.set_shop_cat(cat_at(self.shop_cat, off));
                    }
                    act = false;
                }
                ShopHit::Option(o) => {
                    self.shop_row = 2;
                    self.tune_view[self.shop_cat] = o;
                    // A click fits or buys straight away.
                    act |= self.click;
                }
                ShopHit::Dial(d, v) => {
                    self.shop_row = 3;
                    self.shop_dial = d;
                    if let Some(v) = v.filter(|_| self.click) {
                        self.tune.dial[d] = v;
                    }
                    act = false;
                }
                ShopHit::Paint(r, j, d) => {
                    self.shop_row = 7;
                    self.shop_paint = r;
                    if self.click {
                        match j {
                            Some(j) if matches!(r, 0 | 2 | 4) => self.paint_set(r, j),
                            _ => self.paint_step(r, d),
                        }
                    }
                    act = false;
                }
                ShopHit::CarCard(off) => {
                    self.shop_row = 6;
                    if self.click && off != 0 {
                        self.shop_car = (self.shop_car as i32 + off).rem_euclid(KINDS as i32) as usize;
                    }
                    // Only a click on the middle card picks it.
                    act = if self.click { off == 0 } else { act };
                }
                ShopHit::Arrow(d) => {
                    let cars = self.shop_tab == 2;
                    self.shop_row = if cars { 6 } else { 1 };
                    if self.click {
                        if cars {
                            self.shop_car =
                                (self.shop_car as i32 + d).rem_euclid(KINDS as i32) as usize;
                        } else {
                            self.set_shop_cat(cat_at(self.shop_cat, d));
                        }
                        act = false;
                    }
                }
                ShopHit::Race => {
                    self.shop_row = 4;
                    go = self.click;
                }
                ShopHit::Back if can_back => {
                    self.shop_row = 5;
                    back = self.click;
                    act = false;
                }
                ShopHit::Back => {}
            }
        }
        if act && self.shop_row == 2 {
            let (s, o) = (self.shop_cat, self.tune_view[self.shop_cat]);
            self.choose_part(s, o);
        } else if act && self.shop_row == 6 {
            self.pick_car(self.shop_car);
        } else if act && self.shop_row == 4 {
            go = true;
        } else if act && self.shop_row == 5 {
            back = true;
        }
        if self.shop_row != 2 {
            // Only the options row tries a part on; elsewhere the car shows what is fitted.
            self.tune_view[self.shop_cat] = self.tune.fitted[self.shop_cat] as usize;
        }
        self.shop_sel = match (self.shop_row, self.shop_tab) {
            (7, _) | (0, 3) => TUNE_ROWS + 3,
            (6, _) | (0, 2) => TUNE_ROWS + 2,
            (5, _) => TUNE_ROWS + 1,
            (4, _) => TUNE_ROWS,
            (3, _) | (0, 1) => SLOTS + self.shop_dial,
            _ => self.shop_cat,
        };
        if back && self.mode == Mode::Quick {
            self.shop_tab = 2;
            self.shop_row = 6;
            self.shop_sel = TUNE_ROWS + 2;
        } else if back {
            // Keep the parts bought and the dials set, and return to the cup dashboard. The event
            // stays booked for today.
            self.career.unstart_event();
            self.career.active = None;
            self.shop_sel = 0;
            self.state = State::CupSelect;
            self.save_career();
        } else if go && self.shop_garage {
            // The garage's Back: to the dashboard.
            self.shop_garage = false;
            self.shop_sel = 0;
            self.state = State::CupSelect;
            self.save_career();
        } else if go && self.saved_race.is_some() {
            self.resume_race();
        } else if go && no_car {
            self.dash_msg = "Buy a car first - pick one on this tab".into();
        } else if go {
            self.race_no += 1;
            self.shop_sel = 0;
            self.save_career();
            self.start_race();
        }
    }

    /// Whether the car carousel shows the tab buttons: once the player has a car, as the other
    /// tabs need one.
    pub fn carousel_has_tabs(&self) -> bool {
        !self.career.fleet.is_empty()
    }

    /// Open tab `to` from its button. Going to the Cars carousel starts on the car being driven;
    /// leaving it drives the car in the middle if it is owned (else the one driven stays).
    fn open_tab(&mut self, to: usize) {
        if to == self.shop_tab {
            return;
        }
        if to == 2 {
            self.shop_car = self.livery.kind;
        } else if self.shop_tab == 2 && self.owns_design(self.shop_car) {
            self.pick_car(self.shop_car);
        }
        self.shop_tab = to;
    }

    /// The shop offers Back (to the cup dashboard) in a career before a cup's first race and before
    /// a single race; mid-cup it would throw the cup's points away, so there is none.
    pub fn shop_can_go_back(&self) -> bool {
        if self.mode == Mode::Quick {
            // Quick play's Back returns to the carousel of cars.
            return self.shop_tab != 2;
        }
        if self.shop_garage {
            return false; // the career garage's main button is its Back (the Cars tab has the cars)
        }
        self.mode == Mode::Career
            && !self.career.fleet.is_empty()
            && (self.career.active.is_none() || self.career.race == 0)
    }

    /// Change row `row` of the Paint tab (paint, stripes, stripe colour, logo, logo colour) by `dir`.
    fn paint_step(&mut self, row: usize, dir: i32) {
        self.livery.step(row + 1, dir);
        self.after_paint();
    }

    /// Set colour row `row` of the Paint tab to swatch `to`.
    fn paint_set(&mut self, row: usize, to: usize) {
        let mut a = self.livery.to_array();
        a[row + 1] = to as u32;
        self.livery = Livery::from_array(a);
        self.after_paint();
    }

    /// The car's new look goes to the fleet and the test car.
    fn after_paint(&mut self) {
        self.sync_fleet();
        if let Some(car) = self.cars.first_mut() {
            self.livery.apply(car);
        }
    }

    /// The car of design `kind` the player owns, with its parts: the live ones if it is the car
    /// being driven.
    pub fn fleet_car(&self, kind: usize) -> Option<(Livery, Tune)> {
        let i = self.career.fleet.iter().position(|c| c[0] as usize == kind)?;
        if i == self.career.current {
            return Some((self.livery, self.tune));
        }
        let c = self.career.fleet[i];
        Some((
            Livery::from_array(std::array::from_fn(|k| c[k])),
            Tune::from_array(std::array::from_fn(|k| c[LIVERY_FIELDS + k])),
        ))
    }

    /// The purchase confirmation dialog: Left/Right or the pointer pick a button and Enter or a click
    /// presses it; Backspace (or Escape) closes it.
    fn update_buy_dialog(&mut self, keys: &ButtonInput<KeyCode>) {
        let Some((item, mut yes)) = self.buy_ask else {
            return;
        };
        if keys.just_pressed(KeyCode::ArrowLeft) {
            yes = true;
        }
        if keys.just_pressed(KeyCode::ArrowRight) {
            yes = false;
        }
        let hit = self.pointer().and_then(buy_dlg_hit);
        yes = hit.unwrap_or(yes);
        let chosen = keys.just_pressed(KeyCode::Enter)
            || keys.just_pressed(KeyCode::Space)
            || self.click && hit.is_some();
        if keys.just_pressed(KeyCode::Backspace) || chosen && !yes {
            self.buy_ask = None;
        } else if chosen {
            self.buy_ask = None;
            match item {
                Purchase::Car(kind) => self.buy_design(kind),
                Purchase::Part(slot, option) => {
                    self.use_part(slot, option);
                    self.save_career();
                }
            }
        } else {
            self.buy_ask = Some((item, yes));
        }
    }

    /// Enter on the Cars carousel: drive an owned car (and go on to its upgrades) or ask whether
    /// to buy the design.
    fn pick_car(&mut self, kind: usize) {
        if self.owns_design(kind) {
            self.sync_fleet();
            if let Some(i) = self.career.fleet.iter().position(|c| c[0] as usize == kind) {
                self.load_car(i);
            }
            self.dash_msg.clear();
            self.place_test_car(0);
            self.shop_tab = 0;
            self.shop_row = 0;
            self.tune_view = self.tune.fitted.map(|f| f as usize);
        } else if self.money >= CAR_PRICES[kind] {
            // Cancel first: a second Enter spends nothing.
            self.buy_ask = Some((Purchase::Car(kind), false));
        } else {
            self.buy_design(kind); // says what it costs
        }
    }

    /// Buy a new car of design `kind` from the shop's Cars tab and drive it; it starts with stock
    /// parts and its own paint.
    fn buy_design(&mut self, kind: usize) {
        let price = CAR_PRICES[kind];
        if self.owns_design(kind) {
            self.dash_msg = format!("You already have a {}", KIND_NAMES[kind]);
            return;
        }
        if self.money < price {
            self.dash_msg = format!("A {} costs ${price} - you have ${}", KIND_NAMES[kind], self.money);
            return;
        }
        self.sync_fleet();
        let paint = self.career.fleet.len() % PAINTS.len();
        self.livery = Livery { kind, paint, ..Livery::default() };
        if self.buy_car() {
            self.dash_msg = format!("Bought a {} for ${price}", KIND_NAMES[kind]);
            self.save_career();
            self.place_test_car(0);
            // The new car is the one you drive: go on to its upgrades.
            self.shop_tab = 0;
            self.shop_row = 0;
            self.tune_view = self.tune.fitted.map(|f| f as usize);
        }
    }

    /// Turn the shop's carousel to slot `cat`; the options show what is fitted there.
    fn set_shop_cat(&mut self, cat: usize) {
        self.shop_cat = cat;
        self.tune_view[cat] = self.tune.fitted[cat] as usize;
    }

    /// The mouse position when it should pick what is under it: it moved or clicked this frame,
    /// so a cursor resting over a menu doesn't fight the arrow keys.
    pub fn pointer(&self) -> Option<Vec2> {
        self.mouse.filter(|_| self.mouse_moved || self.click)
    }

    /// How loud a sound at `at` is: full at the player's car, fading with distance.
    pub fn loudness(&self, at: Vec2) -> f32 {
        self.cars
            .first()
            .map_or(1.0, |c| 1.0 / (1.0 + c.pos.distance(at) / 150.0))
    }

    /// Top of the button on the results screen (lower in a career, to make room for the standings).
    pub fn next_btn_y(&self) -> f32 {
        // Pinned to the bottom of the screen, leaving room for the hint line beneath.
        UI_H - NEXT_BTN.2 - 60.0
    }

    /// E / Q (or the gamepad bumpers) zoom the race camera in and out.
    fn update_zoom(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) {
        #[cfg(feature = "bench")]
        if self.bench_preview {
            let z = crate::bench::BENCH_VIEW_ZOOM;
            self.zoom = z;
            self.view_zoom = z;
            return;
        }
        self.zoom = zoom_step(self.zoom, dt, keys);
    }

    /// Brake and nitro for human car `i` from its keys (the gas and steering are read in
    /// `update_race`).
    fn driver_aids(&mut self, i: usize, dt: f32, keys: &ButtonInput<KeyCode>) {
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let fresh = keys.just_pressed(KeyCode::ShiftLeft) || keys.just_pressed(KeyCode::ShiftRight);
        let down = keys.pressed(KeyCode::ArrowDown)
            || keys.pressed(KeyCode::ControlLeft)
            || keys.pressed(KeyCode::ControlRight);
        self.apply_aids(i, dt, shift, fresh, down);
    }

    /// The nitro (`shift`) and brake / reverse (`down`) buttons of human car `i`; `fresh` is a
    /// nitro press that just started (it makes the whoosh). Returns the controls actually used.
    fn apply_aids(&mut self, i: usize, dt: f32, shift: bool, fresh: bool, down: bool) -> net::Ctl {
        let mut used = net::Ctl::default();
        // Nitro burns only while Shift is held, so a quick tap spends just a little.
        if shift && self.menu.is_none() && self.cars[i].place.is_none() {
            if self.cars[i].burn_nitro(dt) {
                used.nitro = true;
                if fresh {
                    let vol = if i == 0 {
                        1.0
                    } else {
                        self.loudness(self.cars[i].pos)
                    };
                    let (pitch, loud) = self.cars[i].nitro_tone();
                    self.sfx.push(sfx::Sfx::Nitro { vol, pitch, loud });
                }
            }
        }
        self.cars[i].handbrake = false;
        if self.menu.is_none() && self.cars[i].place.is_none() && down {
            // Brake while rolling forward; once stopped, keep holding to back up. A stab of the
            // brake while steering flicks the car into a drift (`Car::handbrake`).
            if self.cars[i].speed > 0.0 {
                self.cars[i].brake(dt);
                self.cars[i].handbrake = true;
                used.brake = true;
            } else {
                self.cars[i].reverse(dt);
                used.reverse = true;
            }
        }
        used
    }

    pub fn update_race(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) {
        if self.net.is_some() && self.menu.is_none() {
            return self.update_race_online(dt, keys);
        }
        let throttle = if keys.pressed(KeyCode::ArrowUp) {
            1.0
        } else {
            0.0
        };
        let steer = ease_steer(&mut self.steer_input, keys, dt);
        let demo = self.menu.is_some();
        let split = self.mode == Mode::Split && !demo && self.cars.len() > 1;
        let keys2 = std::mem::take(&mut self.keys2);
        let throttle2 = if keys2.pressed(KeyCode::ArrowUp) {
            1.0
        } else {
            0.0
        };
        let steer2 = if split {
            ease_steer(&mut self.steer2, &keys2, dt)
        } else {
            0.0
        };
        self.update_zoom(dt, keys);
        #[cfg(feature = "bench")]
        let bench_auto = self.bench_preview && self.bench_autopilot;
        #[cfg(not(feature = "bench"))]
        let bench_auto = false;
        // The bench autopilot holds its own speed; brake and nitro would fight it.
        if !self.cars.is_empty() && !bench_auto {
            self.driver_aids(0, dt, keys);
        }
        if split {
            self.zoom2 = zoom_step(self.zoom2, dt, &keys2);
            self.driver_aids(1, dt, &keys2);
        }
        self.keys2 = keys2;

        for i in 0..self.cars.len() {
            let auto = self.cars[i].is_player && (demo || self.autopilot); // menu demo / debug autopilot
            #[cfg(feature = "bench")]
            let auto = auto && !self.bench_preview;
            if self.cars[i].place.is_some() {
                // Finished: roll to a stop.
                self.cars[i].update(dt, 0.0, 0.0, &self.track);
            } else {
                let bench_cruise = bench_auto && self.cars[i].is_player;
                let (t, s) = if bench_cruise {
                    (1.0, 0.0)
                } else if self.cars[i].is_player && !auto {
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
                        let (pitch, loud) = self.cars[i].nitro_tone();
                        self.sfx.push(sfx::Sfx::Nitro { vol, pitch, loud });
                    }
                    (ai.throttle, ai.steer)
                };
                self.cars[i].update(dt, t, s, &self.track);
                // Feature bench never ends: no finish, results, prize or shop.
                if self.cars[i].lap >= LAPS && !self.solo {
                    self.cars[i].place = Some(self.next_place);
                    self.next_place += 1;
                }
            }
        }
        self.race_effects(dt);
        self.race_after(demo, split);
    }

    /// Sounds, barrier wear, car-to-car knocks and particles after the cars have moved.
    fn race_effects(&mut self, dt: f32) {
        self.wall_cd -= dt;
        self.wall_scrape = (self.wall_scrape - dt * 4.0).max(0.0);
        for i in 0..self.cars.len() {
            if self.cars[i].landed {
                let (pitch, loud) = self.cars[i].landing_tone();
                let vol = self.loudness(self.cars[i].pos) * loud;
                self.sfx.push(sfx::Sfx::Land { vol, pitch });
            }
            // A race engine on the overrun pops out of the exhaust at irregular moments.
            if self.cars[i].burble > 0.0 {
                use crate::gfx::rng::gen_range;
                if self.cars[i].backfire(dt, gen_range(0.0, 1.0)) {
                    let vol = if self.cars[i].is_player {
                        1.0
                    } else {
                        self.loudness(self.cars[i].pos)
                    };
                    self.sfx.push(sfx::Sfx::Backfire {
                        vol,
                        variant: gen_range(0, sfx::BACKFIRES as u32) as usize,
                        pitch: gen_range(0.9, 1.1),
                    });
                }
            }
            // Rubbing along a barrier (no real impact) makes a continuous scuff that follows speed.
            let rub = self.cars[i].wall_rub;
            if rub > 20.0 && self.cars[i].wall_hit < 40.0 {
                let level = (rub / self.cars[i].top_speed()).clamp(0.0, 1.0)
                    * self.loudness(self.cars[i].pos);
                self.wall_scrape = self.wall_scrape.max(level);
            }
            // A light nudge into a barrier is a knock; a hard one (below) is a crash.
            let nudge = self.cars[i].wall_hit;
            if (15.0..=40.0).contains(&nudge) && self.wall_cd <= 0.0 {
                let vol = self.loudness(self.cars[i].pos);
                self.sfx.push(sfx::Sfx::Knock {
                    strength: nudge * 0.05,
                    vol,
                    pitch: self.cars[i].crash_tone(),
                });
                self.wall_cd = 0.15;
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
                    pitch: self.cars[i].crash_tone(),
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
                // Brushing contact is a light click; a proper hit is a deep bump.
                if strength < 30.0 {
                    self.sfx.push(sfx::Sfx::Tap { vol });
                } else {
                    self.sfx.push(sfx::Sfx::Bump { strength, vol });
                }
                self.knock_cd = 0.18;
            }
            self.scrape = self.scrape.max(vol * (0.5 + 0.2 * strength).min(1.0));
            let z = self.track.height_at(at);
            let col = Color::from_rgba(215, 205, 190, 255);
            self.fx.burst(at, z + 3.0, strength * 3.0, col);
        }
        self.fx.update(dt, &mut self.cars, &self.track);
    }

    /// The end of a quick, career, split-screen or demo race: results, prizes and points.
    fn race_after(&mut self, demo: bool, split: bool) {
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
        if let Some(place) = self.cars.first().and_then(|c| c.place) {
            // End once the player has finished; award cash by finish order.
            self.last_prize = career::base_prize(place);
            self.race_order = self.standings();
            // An event pays by the tier of the rivals in this race.
            let running = self.running_event();
            if let (Mode::Career, Some((e, k))) = (self.mode, running) {
                self.last_prize = e.race_prize(k, place);
            }
            if let (Mode::Career, Some(cup)) = (self.mode, self.career.active) {
                if running.is_none() {
                    self.last_prize = career::prize(cup, place);
                }
                // Championship points for everyone by their current race order.
                for (rank, &car) in self.race_order.clone().iter().enumerate() {
                    self.career.points[car] += career::POINTS[rank.min(career::POINTS.len() - 1)];
                }
                self.career.race += 1;
            }
            if self.mode == Mode::Career {
                // Every career race takes a day.
                self.career.advance_day();
            }
            self.money += self.last_prize;
            self.state = State::Results;
            self.update_drivers();
            if self.mode == Mode::Career {
                self.career.races += 1;
                self.career.wins += (place == 1) as u32;
            }
            if self.mode == Mode::Career {
                self.save_career();
            }
        }
    }

    /// A real race is over: the drivers in it bank their results, everyone else races off screen,
    /// and all of them learn and shop (see `Drivers::after_race`).
    fn update_drivers(&mut self) {
        if self.solo {
            return;
        }
        let results: Vec<(usize, usize)> = self
            .race_order
            .iter()
            .enumerate()
            .filter(|&(_, &car)| car >= 1)
            .map(|(rank, &car)| (self.field[car - 1], rank + 1))
            .collect();
        let paved = self.track.paved();
        self.drivers.after_race(&results, paved);
        self.save_drivers();
    }

    /// The career scoreboard: you and the 20 drivers, most wins first (then richest).
    pub fn scoreboard(&self) -> Vec<ScoreRow> {
        let mut rows: Vec<ScoreRow> = self
            .drivers
            .list
            .iter()
            .map(|d| ScoreRow {
                name: d.name,
                player: false,
                level: Some(d.level),
                races: d.races,
                wins: d.wins,
                money: d.money,
            })
            .collect();
        rows.push(ScoreRow {
            name: "You",
            player: true,
            level: None,
            races: self.career.races,
            wins: self.career.wins,
            money: self.money,
        });
        // Cash does not count: most wins first, then the better win rate (fewer races for them).
        rows.sort_by(|a, b| b.wins.cmp(&a.wins).then(a.races.cmp(&b.races)));
        rows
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
        let cars = if self.choosing_car() { &[] } else { &self.cars[..] };
        for car in cars {
            car.draw(&self.track, opaque, alpha);
        }
        self.fx.draw_ploughs(alpha);
        self.fx.draw_dust(alpha);
    }
}

// -------------------------------------------------------------------------------------------------
// Online play. The host runs the race exactly like a quick race, with remote people's cars driven
// by their received controls. Guests run the same physics on their own car (so it feels instant)
// and replay the host's controls for the others, then pull everything towards the host's
// snapshots. Whatever the host says about laps, places and results is final. See `net.rs`.
// -------------------------------------------------------------------------------------------------

/// Keys the Join page types, and what they type.
const ADDRESS_KEYS: [(KeyCode, char); 23] = [
    (KeyCode::Digit0, '0'),
    (KeyCode::Digit1, '1'),
    (KeyCode::Digit2, '2'),
    (KeyCode::Digit3, '3'),
    (KeyCode::Digit4, '4'),
    (KeyCode::Digit5, '5'),
    (KeyCode::Digit6, '6'),
    (KeyCode::Digit7, '7'),
    (KeyCode::Digit8, '8'),
    (KeyCode::Digit9, '9'),
    (KeyCode::Numpad0, '0'),
    (KeyCode::Numpad1, '1'),
    (KeyCode::Numpad2, '2'),
    (KeyCode::Numpad3, '3'),
    (KeyCode::Numpad4, '4'),
    (KeyCode::Numpad5, '5'),
    (KeyCode::Numpad6, '6'),
    (KeyCode::Numpad7, '7'),
    (KeyCode::Numpad8, '8'),
    (KeyCode::Numpad9, '9'),
    (KeyCode::Period, '.'),
    (KeyCode::NumpadDecimal, '.'),
    // (Shift + ; is the colon on most keyboards.)
    (KeyCode::Semicolon, ':'),
];

/// Longest address that can be typed (`255.255.255.255:65535`).
const ADDRESS_MAX: usize = 21;

/// Distance (px) beyond which a car is simply put where the host says.
const SNAP_DISTANCE: f32 = 250.0;
/// After the first human finishes, the race ends for everyone this many seconds later.
const ONLINE_FINISH_WAIT: f32 = 30.0;

/// Paints for the computer drivers of an online race: their usual colours, bumped off any a human has.
fn online_rival_paints(used: &[usize], n: usize) -> Vec<usize> {
    let mut used = used.to_vec();
    let mut out = vec![];
    for rival in RIVALS.iter().take(n) {
        let want = rival.1;
        let pick = if used.contains(&want) {
            (0..PAINTS.len())
                .find(|p| !used.contains(p))
                .unwrap_or(want)
        } else {
            want
        };
        used.push(pick);
        out.push(pick);
    }
    out
}

/// The signed shortest turn from angle `a` to angle `b`.
fn angle_diff(a: f32, b: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let d = (b - a) % TAU;
    if d > PI {
        d - TAU
    } else if d < -PI {
        d + TAU
    } else {
        d
    }
}

impl Game {
    /// Open a game others can join, and wait for them in the lobby.
    pub fn start_host(&mut self) {
        match net::Host::bind(net::livery_bytes(&self.livery)) {
            Ok(host) => self.enter_lobby(Net::Host(host)),
            Err(e) => self.net_msg = format!("Could not host a game: {e}"),
        }
    }

    /// Join the game at the address typed on the Join page.
    pub fn start_join(&mut self) {
        let Some(addr) = net::parse_addr(&self.join_text) else {
            self.net_msg = "Type the host's address, like 192.168.1.20".into();
            return;
        };
        match net::Client::connect(addr, net::livery_bytes(&self.livery)) {
            Ok(client) => self.enter_lobby(Net::Client(client)),
            Err(e) => self.net_msg = format!("Could not connect: {e}"),
        }
    }

    fn enter_lobby(&mut self, session: Net) {
        self.net = Some(session);
        self.net_msg.clear();
        self.mode = Mode::Online;
        self.menu = None;
        self.paused = false;
        self.pause_opts = None;
        self.tune = Tune::default(); // everyone races a stock car online
        self.money = 0;
        self.net_race = None;
        self.lobby_sel = 0;
        self.state = State::Lobby;
    }

    /// Leave the online game for the Multiplayer menu, saying why if there is something to say.
    pub fn leave_online(&mut self, why: String) {
        self.paused = false;
        self.pause_opts = None;
        self.open_menu(); // closes the session
        self.page = Page::Multiplayer;
        self.menu = Some(1);
        self.net_msg = why;
    }

    /// Type into the Join page's address (digits, `.` and `:`), Backspace to delete.
    fn type_address(&mut self, keys: &ButtonInput<KeyCode>) {
        for (key, ch) in ADDRESS_KEYS {
            if keys.just_pressed(key) && self.join_text.len() < ADDRESS_MAX {
                self.join_text.push(ch);
            }
        }
        if keys.just_pressed(KeyCode::Backspace) {
            self.join_text.pop();
        }
    }

    /// Who is in the lobby (the host first), as they will look on the grid (nobody shares a design
    /// or paint), and which of them is this player. This player's own row always shows the
    /// latest choice, without waiting for the host to echo it back.
    pub fn lobby_players(&self) -> (Vec<Livery>, usize) {
        let (mut list, you) = match &self.net {
            Some(Net::Host(h)) => (h.players(), 0),
            Some(Net::Client(c)) => c
                .lobby
                .as_ref()
                .map_or((vec![], 0), |l| (l.players.clone(), l.you as usize)),
            None => (vec![], 0),
        };
        if list.is_empty() {
            list.push(net::livery_bytes(&self.livery)); // not heard from the host yet
        }
        let you = you.min(list.len() - 1);
        list[you] = net::livery_bytes(&self.livery);
        net::make_distinct(&mut list);
        (list.into_iter().map(net::livery_from).collect(), you)
    }

    /// The hosting player's address on this network, for the lobby screen.
    pub fn host_address(&self) -> Option<String> {
        match &self.net {
            Some(Net::Host(h)) => Some(match h.lan {
                Some(ip) => format!("{ip}:{}", h.port),
                None => format!("port {}", h.port),
            }),
            _ => None,
        }
    }

    /// One line on what the guest's connection is doing (empty for the host).
    pub fn lobby_status(&self) -> String {
        match &self.net {
            Some(Net::Client(c)) => match (&c.link, &c.lobby) {
                (net::Link::Connecting, _) => format!("Connecting to {}...", c.host),
                (_, Some(l)) if l.racing => "A race is on: you join the next one".into(),
                _ => "Connected: waiting for the host to start the race".into(),
            },
            _ => String::new(),
        }
    }

    /// Lobby input, like the garage: Up / Down pick a row of the car panel, Left / Right (or
    /// clicking either half of a row) change it, and the host's start button (Enter or a click)
    /// begins the race. Guests have no start button; they wait for the host.
    fn update_lobby(&mut self, keys: &ButtonInput<KeyCode>) {
        let (mut dir, mut go) = (0, false);
        if let Some((row, d)) = self.pointer().and_then(lobby_hit) {
            self.lobby_sel = row;
            if self.click {
                go = row == LIVERY_ROWS;
                dir = d;
            }
        }
        let enter = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
        go |= enter && self.lobby_sel == LIVERY_ROWS;
        dir += enter as i32; // (Enter on a row steps it on, like clicking its right half)
        edit_livery(&mut self.lobby_sel, &mut self.livery, keys, dir);
        if go {
            self.host_start_race();
        }
    }

    /// Host: start a race (or the next one) with a new map for everyone connected.
    fn host_start_race(&mut self) {
        let hi = crate::gfx::rng::gen_range(0u32, u32::MAX) as u64;
        let lo = crate::gfx::rng::gen_range(0u32, u32::MAX) as u64;
        let seed = hi << 32 | lo;
        let Some(Net::Host(host)) = &mut self.net else {
            return; // only the host starts races
        };
        let liveries = host.begin_race(seed);
        let race_id = host.race_id;
        self.net_setup = Some(OnlineSetup {
            seed,
            me: 0,
            liveries,
            race_id,
        });
        self.start_race();
    }

    /// Put the cars of an online race on the grid. Cars are kept with this machine's own car
    /// first (so the camera, HUD and sounds, which follow `cars[0]`, work unchanged); `net_order`
    /// remembers the host's number for each one.
    fn build_online_cars(&mut self, o: &OnlineSetup, angle: f32, slot: &dyn Fn(usize) -> Vec2) {
        let humans = o.liveries.len().clamp(1, 4);
        let liveries: Vec<Livery> = o
            .liveries
            .iter()
            .take(humans)
            .map(|&l| net::livery_from(l))
            .collect();
        let me = o.me.min(3);
        let mut order = vec![me];
        order.extend((0..4).filter(|&h| h != me));
        let paints: Vec<usize> = liveries.iter().map(|l| l.paint).collect();
        // Computer drivers get designs and paints no human has.
        let free_kinds: Vec<usize> = (0..KINDS)
            .filter(|k| liveries.iter().all(|l| l.kind != *k))
            .collect();
        let rival_paints = online_rival_paints(&paints, 4 - humans);
        let base_skill = [0.0, 0.5, 0.9][self.difficulty.min(2)];
        self.cars.clear();
        for &h in &order {
            let car = if h < humans {
                // People line up at the back, the first player furthest back.
                let l = &liveries[h];
                let mut car = Car::new(slot(3 - h), angle, l.color(), true);
                l.apply(&mut car);
                Tune::default().apply(&mut car);
                car
            } else {
                let j = h - humans;
                let paint = rival_paints[j];
                let mut rival = Car::new(slot(j), angle, PAINTS[paint].1, false);
                rival.stripe = RIVAL_STRIPES[j];
                rival.stripe_color = PAINTS[contrast_paint(paint)].1;
                rival.logo = RIVAL_LOGOS[j];
                rival.logo_color = rival.stripe_color;
                rival.personality = RIVALS[j].2;
                rival.skill = (base_skill + 0.03 * j as f32).min(1.0);
                rival.kind = free_kinds[j % free_kinds.len().max(1)];
                rival
            };
            self.cars.push(car);
        }
        self.net_names = std::array::from_fn(|l| {
            let h = order[l];
            if l == 0 {
                "You"
            } else if h < humans {
                PLAYER_NAMES[h]
            } else {
                RIVALS[h - humans].0
            }
        });
        self.net_order = order;
        self.net_ctl = vec![net::Ctl::default(); self.cars.len()];
        self.net_end_t = 0.0;
        self.net_over = false;
        self.net_race = Some(o.race_id);
        self.next_place = 1;
        self.steer_input = 0.0;
        self.mode = Mode::Online;
        self.state = State::Countdown(3.0);
    }

    /// Once a frame: talk to the other machines. The host sends snapshots; a guest takes the
    /// newest one and follows it, and either side leaves if the connection fails.
    fn net_tick(&mut self, dt: f32) {
        let Some(mut session) = self.net.take() else {
            return;
        };
        let (mut failed, mut snap) = (None, None);
        match &mut session {
            Net::Host(host) => {
                host.own = net::livery_bytes(&self.livery);
                for event in host.poll(dt) {
                    let net::Event::Dropped(car) = event;
                    // The computer takes over a car whose driver left.
                    if let Some(c) = self.cars.get_mut(car) {
                        c.is_player = false;
                        c.skill = 0.6;
                    }
                }
            }
            Net::Client(client) => {
                client.livery = net::livery_bytes(&self.livery);
                client.sending = matches!(self.state, State::Race);
                client.poll(dt);
                if let net::Link::Failed(msg) = &client.link {
                    failed = Some(msg.clone());
                }
                snap = client.take_snap();
            }
        }
        self.net = Some(session);
        if let Some(msg) = failed {
            return self.leave_online(msg);
        }
        if let Some(s) = snap {
            self.net_apply(&s);
        }
        self.net_send(dt);
    }

    /// Host: send the guests the state of the race when a snapshot is due.
    fn net_send(&mut self, dt: f32) {
        let (phase, timer) = match self.state {
            State::Countdown(t) => (net::Phase::Countdown, t),
            State::Race => (net::Phase::Race, 0.0),
            // While some players are still racing the guests are told the race goes on.
            State::Results if self.net_over => (net::Phase::Results, 0.0),
            State::Results => (net::Phase::Race, 0.0),
            _ => return,
        };
        let Some(Net::Host(host)) = &mut self.net else {
            return;
        };
        if !host.snap_due(dt) {
            return;
        }
        let mut order = [0u8, 1, 2, 3];
        if phase == net::Phase::Results {
            for (slot, &car) in order.iter_mut().zip(&self.race_order) {
                *slot = car as u8;
            }
        }
        let cars: Vec<net::CarSnap> = self
            .cars
            .iter()
            .enumerate()
            .map(|(i, c)| net::CarSnap {
                pos: [c.pos.x, c.pos.y],
                angle: c.angle,
                speed: c.speed,
                knock: [c.knock.x, c.knock.y],
                spin: c.spin,
                z: c.z,
                vz: c.vz,
                air: c.air,
                reversing: c.reversing,
                lap: c.lap.min(255) as u8,
                wp: c.next_wp as u16,
                place: c.place.map_or(0, |p| p.min(255) as u8),
                fuel: c.nitro_fuel,
                ctl: self.net_ctl.get(i).copied().unwrap_or_default(),
            })
            .collect();
        host.send_snaps(phase, timer, order, &cars);
    }

    /// Guest: take a snapshot from the host. A race we have not seen yet is built from it.
    fn net_apply(&mut self, s: &net::Snapshot) {
        if self.net_race != Some(s.race_id) {
            let humans = (s.humans as usize).clamp(1, 4);
            self.net_setup = Some(OnlineSetup {
                seed: s.seed,
                me: s.you as usize,
                liveries: s.liveries[..humans].to_vec(),
                race_id: s.race_id,
            });
            self.menu = None;
            self.start_race();
        }
        if s.cars.len() != self.cars.len() {
            return;
        }
        match s.phase {
            net::Phase::Countdown => {
                if let State::Countdown(_) = self.state {
                    self.state = State::Countdown(s.timer.max(0.0));
                }
            }
            net::Phase::Race => {
                if matches!(self.state, State::Countdown(_)) {
                    self.state = State::Race;
                }
            }
            net::Phase::Results => {
                if !self.net_over
                    && matches!(
                        self.state,
                        State::Countdown(_) | State::Race | State::Results
                    )
                {
                    self.net_over = true;
                    self.race_order = s
                        .order
                        .iter()
                        .filter_map(|&h| self.net_order.iter().position(|&x| x == h as usize))
                        .collect();
                    self.last_prize = 0;
                    self.state = State::Results;
                }
            }
        }
        for (h, snap) in s.cars.iter().enumerate() {
            if let Some(i) = self.net_order.iter().position(|&x| x == h) {
                self.follow_host(i, snap);
            }
        }
    }

    /// Pull car `i` towards the host's version of it.
    fn follow_host(&mut self, i: usize, s: &net::CarSnap) {
        if self.net_ctl.len() != self.cars.len() {
            self.net_ctl = vec![net::Ctl::default(); self.cars.len()];
        }
        self.net_ctl[i] = s.ctl;
        let n = self.track.points.len().max(1);
        let car = &mut self.cars[i];
        let own = i == 0;
        let target = Vec2::new(s.pos[0], s.pos[1]);
        let err = target - car.pos;
        let dist = err.length();
        // This machine's own car is never pulled back: the host takes its state from us, so what
        // comes back is only an old copy and correcting towards it would make a slow connection
        // jerk the player's car. Every other car follows the host closely.
        if own {
            // (nothing to correct)
        } else if dist > SNAP_DISTANCE {
            car.pos = target;
            car.angle = s.angle;
            car.speed = s.speed;
            car.knock = Vec2::new(s.knock[0], s.knock[1]);
            car.spin = s.spin;
        } else {
            car.pos += err * 0.4;
        }
        if !own {
            let ease = |now: f32, to: f32| now + (to - now) * 0.5;
            car.angle += angle_diff(car.angle, s.angle) * 0.4;
            car.speed = ease(car.speed, s.speed);
            car.knock = Vec2::new(ease(car.knock.x, s.knock[0]), ease(car.knock.y, s.knock[1]));
            car.spin = ease(car.spin, s.spin);
            car.z = ease(car.z, s.z);
            car.vz = ease(car.vz, s.vz);
            car.air = s.air;
            car.reversing = s.reversing;
            car.nitro_fuel = s.fuel;
        }
        // Laps and places are the host's word. A guest's own car may be a little ahead of the
        // host's count (the delay), so it only takes the host's progress when that is further on
        // or the two disagree a lot.
        let lap = n as i32;
        let progress = |lap_no: i32, wp: i32| lap_no * lap + if wp == 0 { lap } else { wp };
        let mine = progress(car.lap as i32, car.next_wp as i32);
        let theirs = progress(s.lap as i32, s.wp as i32);
        if !own || theirs > mine || (theirs - mine).abs() > 3 {
            car.lap = s.lap as u32;
            car.next_wp = s.wp as usize % n;
        }
        car.place = (s.place > 0).then_some(s.place as usize);
    }

    /// The controls of the guest driving car `i`, if a guest is (host only).
    fn guest_input(&self, i: usize) -> Option<net::Input> {
        match &self.net {
            Some(Net::Host(h)) => h.input_for(i),
            _ => None,
        }
    }

    /// One frame of an online race, for the host and the guests alike.
    fn update_race_online(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) {
        let host = matches!(self.net, Some(Net::Host(_)));
        let throttle = if keys.pressed(KeyCode::ArrowUp) {
            1.0
        } else {
            0.0
        };
        let steer = ease_steer(&mut self.steer_input, keys, dt);
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let fresh = keys.just_pressed(KeyCode::ShiftLeft) || keys.just_pressed(KeyCode::ShiftRight);
        let down = keys.pressed(KeyCode::ArrowDown)
            || keys.pressed(KeyCode::ControlLeft)
            || keys.pressed(KeyCode::ControlRight);
        self.update_zoom(dt, keys);
        if let Some(Net::Client(client)) = &mut self.net {
            client.input = net::Input {
                throttle,
                steer,
                nitro: shift,
                down,
            };
            let c = &self.cars[0];
            client.state = net::CarSnap {
                pos: [c.pos.x, c.pos.y],
                angle: c.angle,
                speed: c.speed,
                knock: [c.knock.x, c.knock.y],
                spin: c.spin,
                z: c.z,
                vz: c.vz,
                air: c.air,
                reversing: c.reversing,
                fuel: c.nitro_fuel,
                ..Default::default()
            };
        }
        if self.net_ctl.len() != self.cars.len() {
            self.net_ctl = vec![net::Ctl::default(); self.cars.len()];
        }

        for i in 0..self.cars.len() {
            if self.cars[i].place.is_some() {
                // Finished: roll to a stop.
                self.cars[i].update(dt, 0.0, 0.0, &self.track);
                self.net_ctl[i] = net::Ctl::default();
                continue;
            }
            let (t, s) = if i == 0 {
                let mut used = self.apply_aids(0, dt, shift, fresh, down);
                (used.throttle, used.steer) = (throttle, steer);
                self.net_ctl[0] = used;
                (throttle, steer)
            } else if let (true, Some(input)) = (host, self.guest_input(i)) {
                // A person on another machine. It drives its own car on its own screen, so the
                // car is put where the guest says it is whenever a report arrives; a slow
                // connection then shows up as a stuttering car here, not as trouble for the guest.
                if let Some(Net::Host(h)) = &mut self.net {
                    if let Some(st) = h.take_state(i) {
                        let car = &mut self.cars[i];
                        car.pos = Vec2::new(st.pos[0], st.pos[1]);
                        car.angle = st.angle;
                        car.speed = st.speed;
                        car.knock = Vec2::new(st.knock[0], st.knock[1]);
                        car.spin = st.spin;
                        car.z = st.z;
                        car.vz = st.vz;
                        car.air = st.air;
                        car.reversing = st.reversing;
                        car.nitro_fuel = st.fuel;
                    }
                }
                let mut used = self.apply_aids(i, dt, input.nitro, false, input.down);
                (used.throttle, used.steer) = (input.throttle, input.steer);
                self.net_ctl[i] = used;
                (input.throttle, input.steer)
            } else if host {
                // A computer driver (or a car whose driver left).
                let ai = self.cars[i].ai_controls(&self.track, &self.cars);
                let car = &mut self.cars[i];
                let mut used = net::Ctl {
                    throttle: ai.throttle,
                    steer: ai.steer,
                    ..Default::default()
                };
                if ai.brake {
                    car.brake(dt);
                    used.brake = true;
                }
                let fresh = !car.boosting;
                if ai.nitro && car.burn_nitro(dt) {
                    used.nitro = true;
                    if fresh {
                        let vol = self.loudness(self.cars[i].pos);
                        let (pitch, loud) = self.cars[i].nitro_tone();
                        self.sfx.push(sfx::Sfx::Nitro { vol, pitch, loud });
                    }
                }
                self.net_ctl[i] = used;
                (ai.throttle, ai.steer)
            } else {
                // Guest: every other car does what the host last saw its driver do.
                let used = self.net_ctl[i];
                let car = &mut self.cars[i];
                if used.brake {
                    car.brake(dt);
                }
                if used.reverse {
                    car.reverse(dt);
                }
                if used.nitro {
                    car.burn_nitro(dt);
                }
                (used.throttle, used.steer)
            };
            self.cars[i].update(dt, t, s, &self.track);
            if host && self.cars[i].lap >= LAPS {
                self.cars[i].place = Some(self.next_place);
                self.next_place += 1;
            }
        }
        self.race_effects(dt);

        if host {
            // The race is over once every human has finished (or, after the first has, when the
            // others have had long enough). Guests are told in the next snapshot.
            let humans = || self.cars.iter().filter(|c| c.is_player);
            let all_done = humans().all(|c| c.place.is_some());
            if humans().any(|c| c.place.is_some()) {
                self.net_end_t += dt;
            }
            if all_done || self.net_end_t > ONLINE_FINISH_WAIT {
                self.net_over = true;
                self.race_order = self.standings();
                self.last_prize = 0;
                self.state = State::Results;
            }
        }
        // Whoever has finished sees the results at once; the table fills in as others come in.
        if self.cars[0].place.is_some() && matches!(self.state, State::Race) {
            self.last_prize = 0;
            self.state = State::Results;
        }
        if matches!(self.state, State::Results) && !self.net_over {
            self.race_order = self.standings();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_cars_share_a_paint() {
        for player in 0..PAINTS.len() {
            let r = rival_paints(player, [1, 2, 3]);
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
                let r = split_rival_paints(a, b, [1, 2, 3]);
                let mut all = vec![a, b, r[0], r[1]];
                all.sort();
                all.dedup();
                assert_eq!(all.len(), 4, "players {a},{b} clash: {r:?}");
            }
        }
    }

    #[test]
    fn rivals_keep_their_colours_when_free() {
        assert_eq!(rival_paints(0, [1, 2, 3]), [1, 2, 3]);
    }
}
