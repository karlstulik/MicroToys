//! Map generator tuner (`cargo tune -- mapgen`).
//!
//! Two windows: the game itself, driven by its autopilot round a whole random map, and a tuner of
//! sliders for the generator's rules and limits (the "Map generator" rows of `tuning.rs`: how
//! often a map crosses itself, how many detours the loop gets, how many hills, woods, puddles ...).
//! Every slider is baked into the map, so a change rebuilds the same seed. "New seed" draws a
//! different map and "Sample maps" generates a batch of layouts and averages them, which shows what
//! the rules produce overall rather than on one map.

use super::bench::{apply_theme, card_frame, info, row, ui_camera_base, ACCENT, OK, PANEL, STAGED, WARN};
use super::Frame as FrameSet;
use crate::bench::{self, BenchConfig};
use crate::game::Game;
use crate::track::spec::{self, CrossPick, FEATURES, THEME_NAMES};
use crate::track::{self, MapSample};
use crate::tuning;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowCloseRequested, WindowPosition, WindowResolution};
use bevy_egui::egui::{self, Frame, Margin};
use bevy_egui::{EguiContext, EguiPlugin, EguiPrimaryContextPass};

/// Draws the tuner window.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct GenPass;

/// The tuner window.
#[derive(Component)]
struct GenWindow;

/// Camera whose only job is to host egui for [`GenWindow`].
#[derive(Component)]
struct GenCamera(Entity);

/// How many layouts "Sample maps" generates.
const SAMPLES: usize = 24;

/// Features the layout stage decides, so a sample of layouts has fresh numbers for them (the
/// scenery ones are only known once a whole map is built).
fn layout_feature(f: usize) -> bool {
    spec::feature_on_track(f) || matches!(f, spec::HILLS | spec::DIPS | spec::LAKES | spec::ZIGZAG)
}

/// Averages over a batch of sampled layouts.
struct Stats {
    n: usize,
    themes: [usize; THEME_NAMES.len()],
    parts: f32,
    /// Average count of each road element, for the ones that ever appear.
    elements: Vec<(String, f32)>,
    /// Average of each layout-stage feature (a 0/1 feature averages to its share of maps).
    features: Vec<(&'static str, f32)>,
}

fn summarise(samples: &[MapSample]) -> Stats {
    let n = samples.len().max(1) as f32;
    let mut themes = [0; THEME_NAMES.len()];
    for s in samples {
        themes[s.theme.min(THEME_NAMES.len() - 1)] += 1;
    }
    let names = track::element_names();
    let elements = names
        .iter()
        .enumerate()
        .map(|(e, name)| {
            let sum: usize = samples
                .iter()
                .map(|s| s.counts.get(e).copied().unwrap_or(0))
                .sum();
            (name.to_string(), sum as f32 / n)
        })
        .filter(|(_, avg)| *avg > 0.0)
        .collect();
    let features = (0..FEATURES.len())
        .filter(|&f| layout_feature(f))
        .map(|f| {
            let sum: usize = samples
                .iter()
                .map(|s| s.features.get(f).copied().unwrap_or(0))
                .sum();
            (FEATURES[f], sum as f32 / n)
        })
        .filter(|(_, avg)| *avg > 0.0)
        .collect();
    Stats {
        n: samples.len(),
        themes,
        parts: samples.iter().map(|s| s.parts).sum::<usize>() as f32 / n,
        elements,
        features,
    }
}

#[derive(Resource)]
struct GenState {
    rows: Vec<usize>,
    auto: bool,
    draft: Vec<Option<f32>>,
    pending: Option<f32>,
    seen_rebuild: u32,
    started: bool,
    status: String,
    stats: Option<Stats>,
    /// Selected tab: the fixed ones, then one per slider group.
    tab: usize,
    /// The car shown in the Cars tab.
    car: usize,
    /// Selected sub-tab within the tab (for tabs whose groups have sub-groups).
    sub: usize,
    /// A save waiting for the user's yes.
    confirm: Option<SaveKind>,
    /// The values as last saved to `tuning.txt` (or loaded from it at start-up), to tell which
    /// tabs hold unsaved changes.
    saved: Vec<f32>,
    /// Theme, crossing or element changes waiting for Apply (when Live apply is off).
    spec_draft: Option<spec::MapSpec>,
    /// A mouse button was down last frame: with Live apply on, changes wait for its release.
    holding: bool,
    /// Theme card pictures, painted on first use.
    previews: Vec<Option<(egui::TextureHandle, String)>>,
}

/// Where the changed values can be saved to.
#[derive(Clone, Copy, PartialEq)]
enum SaveKind {
    /// `tuning.txt`, read at the next start.
    Txt,
    /// Rows for the `tunables!` table, copied to the clipboard.
    Rust,
}

pub struct MapGenPlugin;

impl Plugin for MapGenPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default())
            .insert_resource(bevy_egui::EguiGlobalSettings {
                enable_absorb_bevy_input_system: true,
                ..default()
            })
            .insert_resource(GenState {
                rows: bench::mapgen_rows(),
                auto: false,
                draft: vec![None; tuning::DEFS.len()],
                pending: None,
                seen_rebuild: tuning::rebuild_revision(),
                started: false,
                status: String::new(),
                stats: None,
                tab: 0,
                car: 0,
                sub: 0,
                confirm: None,
                spec_draft: None,
                holding: false,
                previews: (0..THEME_NAMES.len()).map(|_| None).collect(),
                saved: (0..tuning::DEFS.len()).map(tuning::value).collect(),
            })
            .add_systems(Startup, open_tuner)
            .add_systems(
                Update,
                (place_windows, drop_closed_camera, quit_with_either_window).chain(),
            )
            .add_systems(
                Update,
                (gen_init, rebuild_when_due)
                    .chain()
                    .in_set(FrameSet::View)
                    .before(FrameSet::Track),
            )
            // bevy_egui wants a system on the primary context pass even though the sliders are
            // drawn on `GenPass`.
            .add_systems(EguiPrimaryContextPass, || {})
            .add_systems(GenPass, panel);
    }
}

fn open_tuner(mut commands: Commands) {
    let tuner = commands
        .spawn((
            Window {
                title: "MicroToys map generator".into(),
                resolution: WindowResolution::new(580, 900),
                ..default()
            },
            GenWindow,
        ))
        .id();
    commands.spawn((ui_camera_base(tuner, GenPass), GenCamera(tuner)));
}

/// Closing the tuner leaves its camera behind, and egui would warn about it every frame.
fn drop_closed_camera(
    mut commands: Commands,
    cams: Query<(Entity, &GenCamera)>,
    windows: Query<(), With<Window>>,
) {
    for (cam, GenCamera(window)) in &cams {
        if windows.get(*window).is_err() {
            commands.entity(cam).despawn();
        }
    }
}

/// Puts the game window at the top-left and the tuner right beside it, once a few frames in,
/// when the windows and their scale factors exist.
fn place_windows(
    mut frames: Local<u32>,
    mut done: Local<bool>,
    mut game: Query<&mut Window, With<PrimaryWindow>>,
    mut tuner: Query<&mut Window, (With<GenWindow>, Without<PrimaryWindow>)>,
) {
    if *done {
        return;
    }
    *frames += 1;
    if *frames < 5 {
        return;
    }
    let (Ok(mut g), Ok(mut t)) = (game.single_mut(), tuner.single_mut()) else {
        return;
    };
    g.position = WindowPosition::At(IVec2::ZERO);
    t.position = WindowPosition::At(IVec2::new(g.physical_width() as i32 + 16, 0));
    *done = true;
}

/// Closing either window quits, or the other would stay open on its own.
fn quit_with_either_window(
    mut closing: MessageReader<WindowCloseRequested>,
    mut exit: MessageWriter<AppExit>,
) {
    if closing.read().count() > 0 {
        exit.write(AppExit::Success);
    }
}

/// Starts the autopilot on the first map of the seed.
fn gen_init(
    mut st: ResMut<GenState>,
    mut game: ResMut<Game>,
    mut cfg: ResMut<BenchConfig>,
    time: Res<Time>,
) {
    if st.started {
        return;
    }
    st.started = true;
    st.pending = Some(time.elapsed_secs());
    cfg.seed = four_digits(cfg.seed);
    game.fixed_seed = Some(cfg.seed);
    game.solo = true;
    // No cars until "Add car" is pressed.
    game.solo_cars = 0;
    game.autopilot = true;
    game.zoom_out_only = true;
    game.splash = false;
    game.menu = None;
    game.menu_open = false;
    game.paused = false;
    game.pause_opts = None;
    game.track_ready = false;
    game.start_race();
}

fn rebuild_when_due(
    mut st: ResMut<GenState>,
    mut game: ResMut<Game>,
    cfg: Res<BenchConfig>,
    time: Res<Time>,
) {
    let now = time.elapsed_secs();
    let rev = tuning::rebuild_revision();
    if rev != st.seen_rebuild {
        st.seen_rebuild = rev;
        if st.auto {
            st.pending = Some(now);
        }
    }
    if st.pending.is_some_and(|t| now >= t) {
        st.pending = None;
        game.rebuild_track(cfg.seed);
    }
}

/// Whether row `i` is an on/off rule (drawn as a checkbox) rather than a slider.
fn is_rule(i: usize) -> bool {
    tuning::DEFS[i].name.starts_with("gen_rule_")
}

/// Seeds are always four digits (1000..=9999), short enough to type back in.
fn four_digits(seed: u64) -> u64 {
    seed % 9000 + 1000
}

/// A four-digit seed from the clock.
fn fresh_seed() -> u64 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    four_digits(t / 1000)
}

/// Slider change: live, it goes straight into the table; otherwise it is staged for Apply.
fn put(st: &mut GenState, i: usize, v: f32) {
    let d = &tuning::DEFS[i];
    let v = v.clamp(d.min, d.max);
    if st.auto && !st.holding {
        tuning::set(i, v);
        st.draft[i] = None;
    } else {
        st.draft[i] = (v != tuning::value(i)).then_some(v);
    }
}

/// Larger type than the strip bench uses: absolute sizes, so it is safe to set every frame.
fn bigger_text(ctx: &egui::Context) {
    use egui::TextStyle::*;
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        for (ts, size) in [
            (Small, 14.0),
            (Body, 17.0),
            (Button, 17.0),
            (Monospace, 16.0),
            (Heading, 24.0),
        ] {
            if let Some(f) = style.text_styles.get_mut(&ts) {
                f.size = size;
            }
        }
    });
}

fn small(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into())
        .small()
        .color(egui::Color32::from_gray(160))
}

/// Tabs that come before the slider groups.
const FIXED_TABS: [&str; 4] = ["Overview", "Themes", "Elements", "Cars"];

/// The slider groups (the part of each group name after the root) with their rows, in table
/// order. Each one is a tab.
fn groups(rows: &[usize]) -> Vec<(&'static str, Vec<usize>)> {
    let mut groups: Vec<(&'static str, Vec<usize>)> = Vec::new();
    for &i in rows {
        let g = tuning::DEFS[i]
            .group
            .strip_prefix(bench::MAPGEN_GROUP)
            .map_or("General", |g| g.trim_start_matches('/'));
        match groups.iter_mut().find(|(name, _)| *name == g) {
            Some((_, rows)) => rows.push(i),
            None => groups.push((g, vec![i])),
        }
    }
    groups
}

/// One tab: its name and its sub-tabs (name and rows each; the name is empty for rows that sit
/// directly in the tab).
type Tab = (&'static str, Vec<(&'static str, Vec<usize>)>);

/// Sub-tabs shown in this order (others follow in table order): the road itself first, then what
/// lies on it, then what lifts it.
const SUB_ORDER: &[&str] = &["Shape", "Surfaces", "Hazards", "Tracks", "Ramps", "Rolling", "Mounds"];

/// Folds groups named `Tab/Sub` into one tab with sub-tabs; a group without a `/` is a tab of its own.
fn tabs_of(groups: &[(&'static str, Vec<usize>)]) -> Vec<Tab> {
    let mut tabs: Vec<Tab> = Vec::new();
    for (name, rows) in groups {
        let (top, sub) = name.split_once('/').unwrap_or((*name, ""));
        match tabs.iter_mut().find(|(t, _)| *t == top) {
            Some((_, subs)) => subs.push((sub, rows.clone())),
            None => tabs.push((top, vec![(sub, rows.clone())])),
        }
    }
    for (_, subs) in &mut tabs {
        subs.sort_by_key(|(sub, _)| SUB_ORDER.iter().position(|o| o == sub).unwrap_or(SUB_ORDER.len()));
    }
    tabs
}

/// Orange / green marking for a set of rows: unsaved changes, or changed from the default and saved.
fn mark_colour(st: &GenState, rows: impl Iterator<Item = usize> + Clone) -> Option<egui::Color32> {
    if rows.clone().any(|i| st.draft[i].is_some() || tuning::value(i) != st.saved[i]) {
        Some(WARN)
    } else if rows.clone().any(tuning::changed) {
        Some(OK)
    } else {
        None
    }
}

fn panel(
    ctx: Option<Single<&mut EguiContext, With<GenCamera>>>,
    mut st: ResMut<GenState>,
    mut cfg: ResMut<BenchConfig>,
    mut game: ResMut<Game>,
    time: Res<Time>,
) {
    let Some(mut ctx) = ctx else {
        return;
    };
    let ctx = ctx.get_mut();
    apply_theme(ctx);
    bigger_text(ctx);
    let now = time.elapsed_secs();
    // Live apply waits for the mouse button to come up, so a drag rebuilds the map once.
    let down = ctx.input(|i| i.pointer.any_down());
    if st.holding && !down && st.auto {
        let mut any = false;
        for (i, d) in st.draft.iter_mut().enumerate() {
            if let Some(v) = d.take() {
                tuning::set(i, v);
                any = true;
            }
        }
        if let Some(sp) = st.spec_draft.take() {
            spec::set(sp);
            any = true;
        }
        if any {
            st.pending = Some(now);
        }
    }
    st.holding = down;
    let mut groups = groups(&st.rows);
    // The theme weights live on the theme cards, so they get no tab of their own.
    if let Some(k) = groups.iter().position(|(n, _)| *n == "Themes") {
        groups.remove(k);
    }
    let tabs = tabs_of(&groups);
    let rect = ctx.content_rect();
    egui::Window::new("generator")
        .title_bar(false)
        .movable(false)
        .resizable(false)
        .collapsible(false)
        .fixed_pos(rect.min)
        .fixed_size(rect.size())
        .frame(
            Frame::new()
                .inner_margin(Margin::symmetric(12, 10))
                .fill(PANEL),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Map generator")
                        .strong()
                        .size(22.0)
                        .color(ACCENT),
                );
                info(
                    ui,
                    "The rules and limits the map generator follows. Each slider changes how maps are drawn; the same seed is rebuilt with the new rules so you can compare.",
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    save_menu(ui, &mut st);
                });
            });
            // Controls that apply to everything stay above the tabs.
            header(ui, &mut st, &mut cfg, &mut game, now);
            ui.add_space(2.0);
            // One tab per section: the fixed ones, then one per group of sliders.
            let names: Vec<&str> = FIXED_TABS
                .iter()
                .copied()
                .chain(tabs.iter().map(|(n, _)| *n))
                .collect();
            st.tab = st.tab.min(names.len() - 1);
            ui.horizontal_wrapped(|ui| {
                for (k, name) in names.iter().enumerate() {
                    let mut text = egui::RichText::new(*name);
                    if let Some((_, subs)) = tabs.get(k.wrapping_sub(FIXED_TABS.len())) {
                        // Orange: changes not yet saved to tuning.txt. Green: changed from the
                        // default but already saved.
                        if let Some(c) = mark_colour(&st, subs.iter().flat_map(|(_, r)| r.iter().copied())) {
                            text = text.color(c);
                        }
                    }
                    if ui.selectable_label(st.tab == k, text).clicked() {
                        st.tab = k;
                        st.sub = 0;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("orange: unsaved").small().color(WARN));
                ui.label(egui::RichText::new("green: saved").small().color(OK));
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match st.tab {
                    0 => overview(ui, &mut st, &groups, cfg.seed, now),
                    1 => theme_picker(ui, &mut st, now),
                    2 => elements_tab(ui, &mut st, now),
                    3 => cars_tab(ui, &mut st, &mut game),
                    k => {
                        let (name, subs) = &tabs[k - FIXED_TABS.len()];
                        // Sub-tabs, when the tab has more than one group of sliders.
                        st.sub = st.sub.min(subs.len() - 1);
                        if subs.len() > 1 {
                            ui.horizontal_wrapped(|ui| {
                                for (j, (sub, rows)) in subs.iter().enumerate() {
                                    let label = if sub.is_empty() { "General" } else { *sub };
                                    let mut text = egui::RichText::new(label).small();
                                    if let Some(c) = mark_colour(&st, rows.iter().copied()) {
                                        text = text.color(c);
                                    }
                                    if ui.selectable_label(st.sub == j, text).clicked() {
                                        st.sub = j;
                                    }
                                }
                            });
                            ui.separator();
                        }
                        // The crossing kind belongs with the other crossing settings.
                        if *name == "Crossings" {
                            crossing_picker(ui, &mut st, now);
                            ui.add_space(4.0);
                        }
                        let sub = st.sub;
                        sections(ui, &mut st, &subs[sub].1);
                    }
                });
        });
    confirm_save(ctx, &mut st);
}

/// Everything that applies to the whole tuner, above the tabs: seed, cars, theme, and the
/// buttons that act on the slider values.
fn header(ui: &mut egui::Ui, st: &mut GenState, cfg: &mut BenchConfig, game: &mut Game, now: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.label(small(format!("seed {}", cfg.seed)));
        if ui.button("New seed").clicked() {
            cfg.seed = fresh_seed();
            game.fixed_seed = Some(cfg.seed);
            st.pending = Some(now);
        }
        if ui.button("Rebuild").clicked() {
            st.pending = Some(now);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut game.autopilot, "Autopilot")
            .on_hover_text("The first car drives itself round the map.");
    });
    value_buttons(ui, st, now);
}

/// The cars on the grid: add and clear them, and fit each one with parts and dial settings as in
/// the shop. Changes reach the car at once and are kept when the map is rebuilt.
fn cars_tab(ui: &mut egui::Ui, st: &mut GenState, game: &mut Game) {
    use crate::car::{DIALS, DIAL_ENDS, DIAL_MAX, DIAL_NAMES, OPTIONS, PARTS, SLOTS, SLOT_COLORS, SLOT_NAMES, STAT_NAMES};
    ui.horizontal_wrapped(|ui| {
        let full = game.cars.len() > crate::game::RIVALS.len();
        if ui
            .add_enabled(!full, egui::Button::new("Add car"))
            .on_hover_text("Puts another car on the start grid. The first is the player (autopilot); the rest are rivals.")
            .clicked()
        {
            game.add_solo_car();
            st.car = game.cars.len() - 1;
        }
        if ui
            .add_enabled(!game.cars.is_empty(), egui::Button::new("Clear cars"))
            .on_hover_text("Takes every car off the map.")
            .clicked()
        {
            game.clear_solo_cars();
        }
        ui.label(small(format!("{} cars", game.cars.len())));
    });
    if game.cars.is_empty() {
        ui.add_space(6.0);
        ui.label(small("No cars yet: press Add car."));
        return;
    }
    st.car = st.car.min(game.cars.len() - 1);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for i in 0..game.cars.len() {
            let name = if i == 0 { "Player".to_string() } else { format!("Rival {i}") };
            if ui.selectable_label(st.car == i, name).clicked() {
                st.car = i;
            }
        }
    });
    ui.separator();
    let i = st.car;
    let mut tune = game.solo_tunes[i];
    let before = tune;
    if ui.button("Back to stock").clicked() {
        tune = crate::car::Tune::default();
    }
    ui.add_space(4.0);
    for s in 0..SLOTS {
        let c = SLOT_COLORS[s];
        let colour = egui::Color32::from_rgb((c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8);
        ui.label(egui::RichText::new(SLOT_NAMES[s]).strong().color(colour));
        ui.horizontal_wrapped(|ui| {
            for o in 0..OPTIONS {
                let part = &PARTS[s][o];
                if ui
                    .selectable_label(tune.fitted[s] as usize == o, part.name)
                    .on_hover_text(part.hint)
                    .clicked()
                {
                    // The tuner has no money: any part can be fitted.
                    tune.buy(s, o);
                }
            }
        });
        ui.label(small(PARTS[s][tune.fitted[s] as usize].hint));
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Tuning").strong());
    for d in 0..DIALS {
        let mut v = tune.dial[d];
        ui.horizontal(|ui| {
            ui.label(small(DIAL_ENDS[d].0));
            ui.add(egui::Slider::new(&mut v, 0..=DIAL_MAX).text(DIAL_NAMES[d]));
            ui.label(small(DIAL_ENDS[d].1));
        });
        tune.dial[d] = v;
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Result").strong());
    for (name, v) in STAT_NAMES.iter().zip(tune.mods().stats()) {
        ui.add(egui::ProgressBar::new(v).desired_width(260.0).text(*name));
    }
    if tune != before {
        game.solo_tunes[i] = tune;
        if let Some(car) = game.cars.get_mut(i) {
            tune.retune(car);
        }
    }
}

/// Dropdown at the top right: keep the changed values as `tuning.txt` or as Rust table rows.
fn save_menu(ui: &mut egui::Ui, st: &mut GenState) {
    ui.menu_button("Save ▾", |ui| {
        if ui.button("Save to tuning.txt").clicked() {
            st.confirm = Some(SaveKind::Txt);
        }
        if ui.button("Save as Rust").clicked() {
            st.confirm = Some(SaveKind::Rust);
        }
    });
}

/// Asks before a save goes ahead, and does it on "Save".
fn confirm_save(ctx: &egui::Context, st: &mut GenState) {
    let Some(kind) = st.confirm else {
        return;
    };
    let question = match kind {
        SaveKind::Txt => format!("Overwrite {} with the changed values?", tuning::FILE),
        SaveKind::Rust => "Copy the changed values as Rust rows to the clipboard?".to_string(),
    };
    let mut answer = None;
    egui::Window::new("Confirm save")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(question);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
    let Some(yes) = answer else {
        return;
    };
    st.confirm = None;
    if !yes {
        return;
    }
    match kind {
        SaveKind::Txt => {
            st.status = match tuning::save() {
                Ok(()) => {
                    st.saved = (0..tuning::DEFS.len()).map(tuning::value).collect();
                    format!("Saved to {}", tuning::FILE)
                }
                Err(e) => format!("Save failed: {e}"),
            };
        }
        SaveKind::Rust => {
            let text = tuning::rust_text();
            st.status = if text.is_empty() {
                "Nothing changed".into()
            } else {
                ctx.copy_text(text);
                "Copied rows for the tunables! table".into()
            };
        }
    }
}

/// Live apply and the buttons that act on the slider values: apply, save, reset, copy.
fn value_buttons(ui: &mut egui::Ui, st: &mut GenState, now: f32) {
    let staged = st.draft.iter().flatten().count() + usize::from(st.spec_draft.is_some());
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.auto, "Live apply");
        if !st.auto && staged > 0 {
            ui.label(
                egui::RichText::new(format!("{staged} staged"))
                    .small()
                    .color(STAGED),
            );
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button("Apply").clicked() {
            for (i, d) in st.draft.iter_mut().enumerate() {
                if let Some(v) = d.take() {
                    tuning::set(i, v);
                }
            }
            if let Some(sp) = st.spec_draft.take() {
                spec::set(sp);
            }
            st.pending = Some(now);
        }
        if ui.button("Reset").clicked() {
            for i in st.rows.clone() {
                if st.auto {
                    tuning::reset(i);
                    st.draft[i] = None;
                } else {
                    let d = tuning::DEFS[i].default;
                    st.draft[i] = (d != tuning::value(i)).then_some(d);
                }
            }
            if st.auto {
                st.pending = Some(now);
            }
            st.status = "Generator values back to defaults".into();
        }
    });
    if !st.status.is_empty() {
        ui.label(
            egui::RichText::new(&st.status)
                .italics()
                .small()
                .color(egui::Color32::from_gray(180)),
        );
    }
}

/// The theme, crossing and element request as the tuner shows it (staged changes included).
fn current_spec(st: &GenState) -> spec::MapSpec {
    st.spec_draft.clone().unwrap_or_else(spec::get)
}

/// A changed request: live, it is used at once; otherwise it waits for Apply.
fn stage_spec(st: &mut GenState, s: spec::MapSpec, now: f32) {
    if st.auto && !st.holding {
        spec::set(s);
        st.spec_draft = None;
        st.pending = Some(now);
    } else {
        st.spec_draft = (s != spec::get()).then_some(s);
    }
}

/// Narrowest a theme card gets; more cards fit per row as the window widens.
const CARD_MIN_W: f32 = 170.0;
/// Space between theme cards.
const CARD_GAP: f32 = 10.0;
/// Widest a theme card gets, frame included.
const CARD_MAX_W: f32 = 300.0;
/// Height of the text block above a theme card's picture.
const TEXT_H: f32 = 78.0;
/// Room under a card's picture for its chance slider.
const WEIGHT_H: f32 = 52.0;

/// Pins the theme while tuning the rest: a grid of equal cards, one per theme with a picture of
/// it. The number of cards per row follows the window width.
fn theme_picker(ui: &mut egui::Ui, st: &mut GenState, now: f32) {
    let mut s = current_spec(st);
    let before = s.clone();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Theme").strong());
        info(ui, spec::THEME_HELP);
    });
    ui.add_space(4.0);
    for i in 0..THEME_NAMES.len() {
        if st.previews[i].is_none() {
            let image = theme_picture(i);
            let tex = ui
                .ctx()
                .load_texture(format!("theme{i}"), image, egui::TextureOptions::LINEAR);
            st.previews[i] = Some((tex, track::theme_blurb(i)));
        }
    }
    let avail = ui.available_width();
    let cols = (((avail + CARD_GAP) / (CARD_MIN_W + CARD_GAP)).floor() as usize).clamp(1, 6);
    // Every card is the same width, sharing the row.
    let cell = (((avail - CARD_GAP * (cols - 1) as f32) / cols as f32).floor() - 1.0).min(CARD_MAX_W);
    let inner = cell.max(100.0);
    // Index 0 is "Random", then the themes.
    let all: Vec<usize> = (0..=THEME_NAMES.len()).collect();
    // Each theme's chance row (in `THEME_NAMES` order), staged like any other slider.
    let weight_rows: Vec<usize> = ["meadow", "racetrack", "desert", "snow", "autumn"]
        .iter()
        .filter_map(|n| {
            let name = format!("gen_theme_{n}");
            tuning::DEFS.iter().position(|d| d.name == name)
        })
        .collect();
    let weight_now = |st: &GenState, r: usize| st.draft[r].unwrap_or_else(|| tuning::value(r));
    let total: f32 = weight_rows.iter().map(|&r| weight_now(st, r)).sum::<f32>().max(0.001);
    let mut new_weights: Vec<(usize, f32)> = vec![];
    for row in all.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = CARD_GAP;
            for &k in row {
                let picked;
                let clicked;
                if k == 0 {
                    picked = s.theme.is_none();
                    clicked = theme_card(
                        ui,
                        inner,
                        picked,
                        "Random",
                        "A different theme every map.",
                        CardArt::Mix(st.previews.iter().flatten().map(|(t, _)| t).collect()),
                        None,
                    )
                    .0;
                    if clicked {
                        s.theme = None;
                    }
                } else {
                    let i = k - 1;
                    picked = s.theme == Some(i);
                    let (tex, blurb) = st.previews[i].as_ref().expect("painted above");
                    let weight = weight_rows.get(i).map(|&r| {
                        let d = &tuning::DEFS[r];
                        WeightArg {
                            value: weight_now(st, r),
                            share: weight_now(st, r) / total,
                            min: d.min,
                            max: d.max,
                            default: d.default,
                            changed: st.draft[r].is_some() || tuning::changed(r),
                        }
                    });
                    let (c, w) = theme_card(
                        ui,
                        inner,
                        picked,
                        THEME_NAMES[i],
                        blurb,
                        CardArt::Picture(tex),
                        weight,
                    );
                    clicked = c;
                    if let (Some(v), Some(&r)) = (w, weight_rows.get(i)) {
                        new_weights.push((r, v));
                    }
                    if clicked {
                        s.theme = Some(i);
                    }
                }
            }
        });
        ui.add_space(CARD_GAP);
    }
    for (r, v) in new_weights {
        put(st, r, v);
    }
    if s != before {
        stage_spec(st, s, now);
    }
}

/// Real screenshots of each theme in the game (see `screenshots/theme-*.png`), shrunk to card
/// size and put in the order of `THEME_NAMES`.
const THEME_PICTURES: [&[u8]; 5] = [
    include_bytes!("../../screenshots/theme-cards/meadow.png"),
    include_bytes!("../../screenshots/theme-cards/racetrack.png"),
    include_bytes!("../../screenshots/theme-cards/desert.png"),
    include_bytes!("../../screenshots/theme-cards/snow.png"),
    include_bytes!("../../screenshots/theme-cards/autumn.png"),
];

/// Picture ratio (height over width) of the theme screenshots.
const PICTURE_RATIO: f32 = 368.0 / 420.0;

/// Decodes the screenshot of theme `i`; a flat grey picture if it cannot be read.
fn theme_picture(i: usize) -> egui::ColorImage {
    let decode = || -> Option<egui::ColorImage> {
        let decoder = png::Decoder::new(std::io::Cursor::new(THEME_PICTURES[i]));
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        let size = [info.width as usize, info.height as usize];
        let bytes = &buf[..info.buffer_size()];
        match info.color_type {
            png::ColorType::Rgba => Some(egui::ColorImage::from_rgba_unmultiplied(size, bytes)),
            png::ColorType::Rgb => Some(egui::ColorImage::from_rgb(size, bytes)),
            _ => None,
        }
    };
    decode().unwrap_or_else(|| egui::ColorImage::filled([8, 7], egui::Color32::from_gray(60)))
}

/// What a theme card shows under its text.
enum CardArt<'a> {
    /// One theme's picture.
    Picture(&'a egui::TextureHandle),
    /// Slices of every theme's picture side by side (the "Random" card).
    Mix(Vec<&'a egui::TextureHandle>),
}

/// One theme card: a single button, `width` wide, with the name and a line about the theme above
/// its picture. All cards share a size. True if clicked.
fn theme_card(
    ui: &mut egui::Ui,
    width: f32,
    selected: bool,
    name: &str,
    blurb: &str,
    art: CardArt,
    weight: Option<WeightArg>,
) -> (bool, Option<f32>) {
    const PAD: f32 = 10.0;
    const RADIUS: f32 = 8.0;
    let img = egui::vec2(width - 2.0 * PAD, ((width - 2.0 * PAD) * PICTURE_RATIO).round());
    let size = egui::vec2(width, PAD + TEXT_H + img.y + WEIGHT_H + PAD);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter_at(rect);
    let fill = if selected {
        ACCENT.gamma_multiply(0.22)
    } else if resp.hovered() {
        egui::Color32::from_gray(58)
    } else {
        egui::Color32::from_gray(40)
    };
    painter.rect_filled(rect, RADIUS, fill);
    let text_color = egui::Color32::from_gray(225);
    let title = painter.layout_no_wrap(
        name.to_string(),
        egui::FontId::proportional(18.0),
        if selected { ACCENT } else { text_color },
    );
    let title_h = title.size().y;
    painter.galley(rect.min + egui::vec2(PAD, PAD), title, text_color);
    if selected {
        painter.text(
            rect.right_top() + egui::vec2(-PAD, PAD + 2.0),
            egui::Align2::RIGHT_TOP,
            "Selected",
            egui::FontId::proportional(12.0),
            ACCENT,
        );
    }
    let blurb = painter.layout(
        blurb.to_string(),
        egui::FontId::proportional(13.0),
        egui::Color32::from_gray(165),
        width - 2.0 * PAD,
    );
    painter.galley(
        rect.min + egui::vec2(PAD, PAD + title_h + 4.0),
        blurb,
        text_color,
    );
    let pic = egui::Rect::from_min_size(rect.min + egui::vec2(PAD, PAD + TEXT_H), img);
    match art {
        CardArt::Picture(t) => {
            egui::Image::new((t.id(), img))
                .corner_radius(6.0)
                .paint_at(ui, pic);
        }
        CardArt::Mix(texs) => {
            let n = texs.len().max(1) as f32;
            for (k, t) in texs.iter().enumerate() {
                let (x0, x1) = (k as f32 / n, (k as f32 + 1.0) / n);
                let slice = egui::Rect::from_min_max(
                    egui::pos2(pic.left() + pic.width() * x0, pic.top()),
                    egui::pos2(pic.left() + pic.width() * x1, pic.bottom()),
                );
                let uv = egui::Rect::from_min_max(egui::pos2(x0, 0.0), egui::pos2(x1, 1.0));
                painter.image(t.id(), slice, uv, egui::Color32::WHITE);
            }
            painter.rect_stroke(
                pic,
                0.0,
                egui::Stroke::new(1.0, egui::Color32::from_gray(20)),
                egui::StrokeKind::Inside,
            );
        }
    }
    // Under the picture: how likely a random map is to get this theme.
    let area = egui::Rect::from_min_size(
        egui::pos2(pic.left(), pic.bottom() + 8.0),
        egui::vec2(pic.width(), WEIGHT_H - 8.0),
    );
    let mut new_weight = None;
    match weight {
        Some(w) => {
            painter.text(
                area.left_top(),
                egui::Align2::LEFT_TOP,
                "Chance",
                egui::FontId::proportional(13.0),
                egui::Color32::from_gray(165),
            );
            painter.text(
                area.right_top(),
                egui::Align2::RIGHT_TOP,
                format!("{:.0}% of maps", w.share * 100.0),
                egui::FontId::proportional(14.0),
                if w.changed { OK } else { text_color },
            );
            let hit = egui::Rect::from_min_size(
                egui::pos2(area.left(), area.top() + 20.0),
                egui::vec2(area.width(), 26.0),
            );
            let r = ui.interact(
                hit,
                ui.id().with(("theme-chance", name)),
                egui::Sense::click_and_drag(),
            );
            let (left, span) = (hit.left() + 8.0, hit.width() - 16.0);
            let x_of = |v: f32| left + (v - w.min) / (w.max - w.min).max(1e-6) * span;
            if r.double_clicked() {
                new_weight = Some(w.default);
            } else if r.dragged() || r.clicked() {
                if let Some(p) = r.interact_pointer_pos() {
                    new_weight = Some(
                        ((p.x - left) / span * (w.max - w.min) + w.min)
                            .round()
                            .clamp(w.min, w.max),
                    );
                }
            }
            let shown = new_weight.unwrap_or(w.value);
            let y = hit.center().y;
            painter.line_segment(
                [egui::pos2(left, y), egui::pos2(left + span, y)],
                egui::Stroke::new(4.0, egui::Color32::from_gray(70)),
            );
            painter.line_segment(
                [egui::pos2(left, y), egui::pos2(x_of(shown), y)],
                egui::Stroke::new(4.0, ACCENT),
            );
            painter.circle_filled(
                egui::pos2(x_of(shown), y),
                if r.hovered() || r.dragged() { 9.0 } else { 8.0 },
                egui::Color32::from_gray(235),
            );
            r.on_hover_text(
                "Drag to change how often random maps use this theme. Double-click to reset.",
            );
        }
        None => {
            let note = painter.layout(
                "Each random map picks a theme by the chances on the cards.".to_string(),
                egui::FontId::proportional(13.0),
                egui::Color32::from_gray(150),
                area.width(),
            );
            painter.galley(area.left_top(), note, text_color);
        }
    }
    painter.rect_stroke(
        rect,
        RADIUS,
        if selected {
            egui::Stroke::new(2.5, ACCENT)
        } else {
            egui::Stroke::new(1.0, egui::Color32::from_gray(75))
        },
        egui::StrokeKind::Inside,
    );
    (resp.clicked() && new_weight.is_none(), new_weight)
}

/// What a theme card needs to draw its chance slider.
struct WeightArg {
    value: f32,
    /// This theme's share of all the weights (0..1).
    share: f32,
    min: f32,
    max: f32,
    default: f32,
    changed: bool,
}

/// Pins the kind of crossing (shown with the other crossing settings).
fn crossing_picker(ui: &mut egui::Ui, st: &mut GenState, now: f32) {
    let mut s = current_spec(st);
    let before = s.clone();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Crossing kind").strong());
        info(
            ui,
            "Pins the kind of crossing instead of leaving it to the chances below.",
        );
    });
    ui.horizontal_wrapped(|ui| {
        for pick in CrossPick::ALL {
            if ui.selectable_label(s.cross == pick, pick.label()).clicked() {
                s.cross = pick;
            }
        }
    });
    if s != before {
        stage_spec(st, s, now);
    }
}

/// First tab: what the map on screen got, what is set and what is unsaved, and the sampler.
fn overview(
    ui: &mut egui::Ui,
    st: &mut GenState,
    groups: &[(&'static str, Vec<usize>)],
    seed: u64,
    now: f32,
) {
    this_map(ui);
    card_frame().show(ui, |ui| {
        ui.label(egui::RichText::new("Settings").strong());
        let sp = current_spec(st);
        let cross = sp.cross.label();
        let theme = sp.theme.map_or("Random", |t| spec::THEME_NAMES[t]);
        let pinned = sp.counts.iter().flatten().count();
        ui.label(small(format!(
            "Seed {seed}   Theme: {theme}   Crossing: {cross}   Pinned elements: {pinned}"
        )));
        ui.add_space(2.0);
        for (name, rows) in groups {
            let changed = rows.iter().filter(|&&i| tuning::changed(i)).count();
            let unsaved = rows
                .iter()
                .filter(|&&i| st.draft[i].is_some() || tuning::value(i) != st.saved[i])
                .count();
            let mut line = format!("{name}: {changed} of {} changed", rows.len());
            if unsaved > 0 {
                line.push_str(&format!(", {unsaved} unsaved"));
            }
            let color = if unsaved > 0 {
                WARN
            } else if changed > 0 {
                OK
            } else {
                egui::Color32::from_gray(160)
            };
            ui.label(egui::RichText::new(line).small().color(color));
        }
        if st.spec_draft.is_some() {
            ui.label(
                egui::RichText::new("Theme, crossing or element changes waiting for Apply")
                    .small()
                    .color(STAGED),
            );
        }
    });
    ui.add_space(4.0);
    sampler(ui, st, seed, now);
}

/// Asks for a number of each road element (straights, corners, hairpins, ...). The generator
/// tries many loops and keeps the closest, so a count is a best effort; "This map" in the Stats
/// tab shows what it really got.
fn elements_tab(ui: &mut egui::Ui, st: &mut GenState, now: f32) {
    let names = track::element_names();
    let mut s = current_spec(st);
    let before = s.clone();
    ui.label(small(
        "Tick an element to ask for an exact count; unticked ones are left to chance. Best effort: the closest of many loops is kept.",
    ));
    ui.add_space(4.0);
    let last = spec::last_counts();
    for (e, name) in names.iter().enumerate() {
        let mut wanted = s.count(e);
        let mut on = wanted.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut on, *name).changed() {
                wanted = on.then(|| last.get(e).copied().unwrap_or(0));
            }
            if let Some(n) = wanted.as_mut() {
                ui.add(egui::Slider::new(n, 0..=20));
            }
            info(ui, spec::element_help(name));
        });
        s.set_count(e, wanted);
    }
    ui.add_space(4.0);
    if ui.button("Clear all").clicked() {
        s.counts.clear();
    }
    if s != before {
        stage_spec(st, s, now);
    }
}

/// What the map on screen got.
fn this_map(ui: &mut egui::Ui) {
    card_frame().show(ui, |ui| {
        ui.label(egui::RichText::new("This map").strong());
        let names = track::element_names();
        let shapes: Vec<String> = spec::last_counts()
            .iter()
            .enumerate()
            .filter(|(_, &c)| c > 0)
            .map(|(e, c)| format!("{} {c}", names.get(e).copied().unwrap_or("?")))
            .collect();
        ui.label(small(format!("Shapes: {}", shapes.join(", "))));
        let feats: Vec<String> = spec::last_features()
            .iter()
            .enumerate()
            .filter(|(f, &c)| c > 0 && *f < FEATURES.len())
            .map(|(f, c)| format!("{} {c}", FEATURES[f]))
            .collect();
        ui.label(small(format!("Features: {}", feats.join(", "))));
    });
    ui.add_space(4.0);
}

/// Generates a batch of layouts and shows their averages.
fn sampler(ui: &mut egui::Ui, st: &mut GenState, seed: u64, now: f32) {
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Sample maps").strong());
            info(
                ui,
                "Generates a batch of layouts from different seeds with the current rules and averages them. Shows what the rules give overall; scenery (woods, rocks, boulders) is only known for the map on screen.",
            );
            if ui.button(format!("Sample {SAMPLES}")).clicked() {
                let samples = track::sample_layouts(SAMPLES, seed);
                st.stats = Some(summarise(&samples));
                // Sampling used up the random numbers and the 'last map' figures; build the
                // map on screen again so both are right.
                st.pending = Some(now);
            }
        });
        let Some(stats) = &st.stats else {
            ui.label(small("No sample yet."));
            return;
        };
        let themes: Vec<String> = THEME_NAMES
            .iter()
            .zip(stats.themes)
            .map(|(n, c)| format!("{n} {c}"))
            .collect();
        ui.label(small(format!(
            "{} maps, {:.1} shapes each. Themes: {}",
            stats.n,
            stats.parts,
            themes.join(", ")
        )));
        let elements: Vec<String> = stats
            .elements
            .iter()
            .map(|(n, a)| format!("{n} {a:.1}"))
            .collect();
        ui.label(small(format!("Per map: {}", elements.join(", "))));
        let features: Vec<String> = stats
            .features
            .iter()
            .map(|(n, a)| format!("{n} {a:.2}"))
            .collect();
        ui.label(small(format!("Features: {}", features.join(", "))));
    });
}

/// Related rows share a heading inside a sub-tab: each entry is a section title and the row
/// names (after `gen_`) it takes. A name matches by prefix, or exactly when it starts with `=`.
/// The first matching entry wins; rows nothing matches go under "Other". Sections show in this order.
const SECTIONS: &[(&str, &[&str])] = &[
    ("Traffic on the road", &["history_", "rule_track_ramps", "rule_track_puddles", "rule_track_tarmac"]),
    ("Racing line", &["rule_track_racing", "track_racing"]),
    ("Other lines", &["track_other", "track_cut", "track_wander"]),
    ("Line look", &["track_sep", "track_width", "track_opacity"]),
    ("Big shapes", &["rule_shapes", "rule_zigzag", "shape_chance", "zigzag"]),
    ("Lap size", &["rule_min_length", "lap_length", "lap_slack"]),
    ("Width", &["road_width", "inner_radius"]),
    ("Bends", &["join_", "brake_zone"]),
    ("Detours", &["wiggle", "tries"]),
    ("Open land", &["rule_open", "open_", "loop_inset"]),
    ("Whether to cross", &["rule_crossings", "fig8", "rule_crossing_dirt"]),
    ("Kinds of crossing", &["cross_"]),
    ("Sections", &["rule_sections", "sections_"]),
    ("Dirt and mud road", &["pure_dirt", "mud_share", "rule_sand", "rule_paved"]),
    ("Snow", &["rule_snow", "snow_"]),
    ("Berms", &["berm"]),
    ("Hills and hollows", &["hills", "dips"]),
    ("Lakes", &["lakes"]),
    ("Trees and patches", &["woods", "patches", "lone"]),
    ("Boulders and rocks", &["rock", "peaks", "clumps", "rings", "singles"]),
    ("Limits", &["=puddles", "=mud", "=stones"]),
    ("Wetness", &["wet_"]),
    ("Settling", &["rule_fluid", "fluid"]),
    ("Puddles", &["puddle"]),
    ("Mud patches", &["mud_gap", "mud_lump_gap"]),
    ("Rules", &["rule_ramps", "rule_roll"]),
    ("Placement", &["=ramps", "ramp_gap", "ramp_roll_gap", "ramp_runway", "ramp_skip", "clearance"]),
    ("Ramp shape", &["ramp_dirt_scale", "ramp_climb", "ramp_height", "ramp_top", "ramp_drop"]),
    ("Stretches", &["=rolling", "roll_skip", "roll_dirt", "roll_margin"]),
    ("Rolling mounds", &["roll_mounds", "roll_amp", "roll_wave"]),
    (
        "Lump chains",
        &[
            "lump_starts", "lump_curve", "lump_straight", "lump_horizontal", "lump_stride",
            "lump_apart", "lump_gap", "lump_jitter", "lump_links", "mud_lump_skip",
        ],
    ),
    ("Lump shape", &["lump_width", "lump_full"]),
    ("Clusters", &["cluster"]),
    ("Rally fields", &["field"]),
    ("Mud mounds", &["mud_mound"]),
    ("Small mounds", &["small_mound"]),
];

/// The section a row belongs to (index into `SECTIONS`; one past the end for "Other").
fn section_of(i: usize) -> usize {
    let name = tuning::DEFS[i].name.strip_prefix("gen_").unwrap_or(tuning::DEFS[i].name);
    SECTIONS
        .iter()
        .position(|(_, keys)| {
            keys.iter().any(|k| match k.strip_prefix('=') {
                Some(exact) => name == exact,
                None => name.starts_with(k),
            })
        })
        .unwrap_or(SECTIONS.len())
}

/// The sliders of one sub-tab, under a collapsible heading per section when there are several.
fn sections(ui: &mut egui::Ui, st: &mut GenState, rows: &[usize]) {
    let mut by: Vec<(usize, Vec<usize>)> = Vec::new();
    for &i in rows {
        let s = section_of(i);
        match by.iter_mut().find(|(k, _)| *k == s) {
            Some((_, v)) => v.push(i),
            None => by.push((s, vec![i])),
        }
    }
    by.sort_by_key(|(k, _)| *k);
    if by.len() < 2 {
        sliders(ui, st, rows);
        return;
    }
    for (s, rs) in by {
        let title = SECTIONS.get(s).map_or("Other", |(t, _)| *t);
        let mut text = egui::RichText::new(title).strong();
        if let Some(c) = mark_colour(st, rs.iter().copied()) {
            text = text.color(c);
        }
        egui::CollapsingHeader::new(text)
            .id_salt((title, rs[0]))
            .default_open(false)
            .show(ui, |ui| sliders(ui, st, &rs));
    }
}

/// The sliders of one group (rules as checkboxes).
fn sliders(ui: &mut egui::Ui, st: &mut GenState, rows: &[usize]) {
    let live = st.auto;
    for (k, &i) in rows.iter().enumerate() {
        // The "max" row of a pair is drawn together with its "min" row.
        if rows[..k].iter().any(|&p| pair_of(p) == Some(i)) {
            continue;
        }
        if let Some(hi) = pair_of(i) {
            range_row(ui, st, i, hi);
        } else if is_rule(i) {
            let mut on = tuning::on(st.draft[i].unwrap_or_else(|| tuning::value(i)));
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, tuning::DEFS[i].label).changed() {
                    put(st, i, if on { 1.0 } else { 0.0 });
                }
                info(ui, tuning::help(tuning::DEFS[i].name));
            });
        } else if let Some(v) = row(ui, i, &mut st.draft[i], live) {
            put(st, i, v);
        }
    }
}

/// For a `..._min` row, the `..._max` row that goes with it (they share one range slider).
fn pair_of(i: usize) -> Option<usize> {
    let stem = tuning::DEFS[i].name.strip_suffix("_min")?;
    let hi = format!("{stem}_max");
    tuning::DEFS.iter().position(|d| d.name == hi)
}

/// One slider with two handles for a least/most pair.
fn range_row(ui: &mut egui::Ui, st: &mut GenState, lo_i: usize, hi_i: usize) {
    let (dl, dh) = (&tuning::DEFS[lo_i], &tuning::DEFS[hi_i]);
    let lo = st.draft[lo_i].unwrap_or_else(|| tuning::value(lo_i));
    let hi = st.draft[hi_i].unwrap_or_else(|| tuning::value(hi_i));
    let (min, max) = (dl.min.min(dh.min), dl.max.max(dh.max));
    let staged = st.draft[lo_i].is_some() || st.draft[hi_i].is_some();
    let changed = tuning::changed(lo_i) || tuning::changed(hi_i);
    let (mut new_lo, mut new_hi) = (None, None);
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            if staged || changed {
                ui.label(egui::RichText::new("•").color(if staged { STAGED } else { OK }));
            }
            let title = dl.label.trim_end_matches(", least").trim_end_matches(" least");
            ui.label(egui::RichText::new(title).strong().color(WARN));
            info(
                ui,
                &format!("{} {}", tuning::help(dl.name), tuning::help(dh.name)),
            );
        });
        ui.horizontal(|ui| {
            if ui.small_button("R").clicked() {
                new_lo = Some(dl.default);
                new_hi = Some(dh.default);
            }
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(260.0, 24.0), egui::Sense::click_and_drag());
            let (left, width) = (rect.left() + 9.0, rect.width() - 18.0);
            let x_of = |v: f32| left + (v - min) / (max - min).max(1e-6) * width;
            let id = resp.id;
            if resp.drag_started() || resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let hi_nearer = (p.x - x_of(hi)).abs() < (p.x - x_of(lo)).abs()
                        || (p.x >= x_of(hi) && lo == hi);
                    ui.memory_mut(|m| m.data.insert_temp(id, hi_nearer));
                }
            }
            if resp.dragged() || resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let v = ((p.x - left) / width * (max - min) + min)
                        .round()
                        .clamp(min, max);
                    let hi_handle = ui.memory(|m| m.data.get_temp::<bool>(id)).unwrap_or(false);
                    if hi_handle {
                        new_hi = Some(v.max(lo));
                    } else {
                        new_lo = Some(v.min(hi));
                    }
                }
            }
            let y = rect.center().y;
            let p = ui.painter();
            p.line_segment(
                [egui::pos2(left, y), egui::pos2(left + width, y)],
                egui::Stroke::new(4.0, egui::Color32::from_gray(70)),
            );
            p.line_segment(
                [egui::pos2(x_of(lo), y), egui::pos2(x_of(hi), y)],
                egui::Stroke::new(4.0, ACCENT),
            );
            for v in [lo, hi] {
                p.circle_filled(egui::pos2(x_of(v), y), 8.0, egui::Color32::from_gray(230));
            }
            ui.monospace(format!("{} – {}", lo.round(), hi.round()));
        });
    });
    ui.add_space(4.0);
    if let Some(v) = new_lo {
        put(st, lo_i, v);
    }
    if let Some(v) = new_hi {
        put(st, hi_i, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_are_four_digits() {
        for t in [0, 1, 42, 9999, 123_456_789, u64::MAX] {
            assert!((1000..=9999).contains(&four_digits(t)));
        }
        assert_eq!(four_digits(4321), 4321);
    }

    #[test]
    fn summary_averages_counts_and_themes() {
        let a = MapSample {
            theme: 0,
            parts: 10,
            counts: vec![2, 0],
            features: vec![],
        };
        let b = MapSample {
            theme: 3,
            parts: 20,
            counts: vec![4, 0],
            features: vec![],
        };
        let s = summarise(&[a, b]);
        assert_eq!((s.n, s.themes[0], s.themes[3]), (2, 1, 1));
        assert!((s.parts - 15.0).abs() < 1e-4);
        assert!((s.elements[0].1 - 3.0).abs() < 1e-4);
    }
}
