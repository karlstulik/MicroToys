//! Second window with live sliders for every value in `tuning.rs` (cargo feature `tuner`, run with
//! `cargo tune`). Values that only the physics reads apply at once; values baked into the track
//! (ramps, bridges, lumps) rebuild the map from the seed shown in the panel and restart the race.

use crate::game::Game;
use crate::track::{element_names, element_ranges, spec, CROSSING_REACH};
use crate::tuning;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::RenderTarget;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowCloseRequested, WindowPosition, WindowRef, WindowResolution};
use bevy_egui::egui;
use bevy_egui::{EguiContext, EguiPlugin, EguiPrimaryContextPass, EguiSchedule, PrimaryEguiContext};

/// Seed of the map the game started with (`cargo run -- <seed>` / `MICROTOYS_SEED`).
#[derive(Resource)]
pub struct MapSeed(pub u64);

/// Schedule that draws the tuner window's UI.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct TunerPass;

/// Closing either window quits the whole game (otherwise the other one would stay open).
fn quit_with_either_window(
    mut closing: MessageReader<WindowCloseRequested>,
    mut exit: MessageWriter<AppExit>,
) {
    if closing.read().count() > 0 {
        exit.write(AppExit::Success);
    }
}

/// The plainest map there is: every road shape, crossing, feature and scenery counter at its
/// minimum (a bare rectangle of four corners, one surface, no extras). The theme stays random.
fn minimum_map() -> spec::MapSpec {
    let mut m = spec::MapSpec::new();
    for (e, (lo, _)) in element_ranges().into_iter().enumerate() {
        m.set_count(e, Some(lo));
    }
    for (f, (lo, _)) in spec::FEATURE_RANGES.into_iter().enumerate() {
        m.set_feature(f, Some(lo));
    }
    m
}

/// Marks the tuner window.
#[derive(Component)]
struct TunerWindow;

/// Marks the tuner window's camera and remembers which window it draws to.
#[derive(Component)]
struct TunerCamera(Entity);

/// The top-level group of a (possibly nested) group name: "Bridge crossing/Deck" -> "Bridge crossing".
fn top(group: &str) -> &str {
    group.split('/').next().unwrap_or(group)
}

/// The value groups that open as a drop-down under a feature's counter (so they are not tabs of
/// their own). Everything left over is a tab: the car handling.
fn feature_groups(f: usize) -> &'static [&'static str] {
    match f {
        spec::LUMP_CHAINS | spec::FIELDS => &["Dirt mounds"],
        spec::PUDDLES => &["Puddles"],
        spec::MUD => &["Mud"],
        spec::ROLLING => &["Rolling road"],
        spec::RAMPS => &["Crest jumps"],
        spec::STONES => &["Stones"],
        spec::BRIDGES => &["Bridge crossing"],
        spec::JUMPS => &["Jump crossing"],
        spec::HILLS => &["Hills"],
        spec::DIPS => &["Hollows"],
        spec::LAKES => &["Lakes"],
        spec::WOODS => &["Woods"],
        spec::ROCKS => &["Loose rocks"],
        spec::PEAKS | spec::CLUMPS | spec::RINGS | spec::SINGLES => &["Boulders"],
        spec::PATCHES => &["Patches"],
        _ => &[],
    }
}

/// The features that shape the road itself (rolling stretches, road ramps, surface sections and
/// the crossings), shown on the Track tab's "Road shape" part rather than under Track items.
fn is_road_shape(f: usize) -> bool {
    matches!(f, spec::ROLLING | spec::RAMPS | spec::SECTIONS | spec::BRIDGES..=spec::FLATS)
}

/// Every value group attached to a track feature (`track` true) or a landscape feature.
fn attached_groups(track: bool) -> Vec<&'static str> {
    (0..spec::FEATURES.len())
        .filter(|&f| spec::feature_on_track(f) == track)
        .flat_map(|f| feature_groups(f).iter().copied())
        .collect()
}

/// Seconds to wait after the last slider move before rebuilding the track.
const REBUILD_DELAY: f32 = 0.15;

/// Panel state.
#[derive(Resource)]
struct TunerState {
    search: String,
    /// Map seed used by rebuilds.
    seed: u64,
    /// Apply every change as it is made (otherwise changes wait for the Apply button).
    auto: bool,
    /// Changes not applied yet (`None`: the row shows the game's current value).
    draft: Vec<Option<f32>>,
    /// The map request being edited, and whether it differs from what the game uses.
    map: spec::MapSpec,
    map_dirty: bool,
    /// Moving a ramp's height or length moves the other to keep its slope.
    keep_ratio: bool,
    /// Which part of the Track tab is open: 0 track items, 1 road shape.
    track_sub: usize,
    /// Selected tab: 0 is the map, then one per group of values.
    tab: usize,
    /// Time (s) at which a pending rebuild is due.
    pending: Option<f32>,
    /// Last `tuning::rebuild_revision` handled.
    seen_rebuild: u32,
    /// Revision that was last saved to `tuning.txt`.
    saved_rev: u32,
    status: String,
    /// The start-up map has been replaced by the seed's map.
    started: bool,
}

pub struct TunerPlugin;

impl Plugin for TunerPlugin {
    fn build(&self, app: &mut App) {
        let seed = app.world().get_resource::<MapSeed>().map_or(1, |s| s.0);
        // The tuner starts from the plainest map, so each thing you turn up is easy to see (a
        // MICROTOYS_MAP setting keeps what it asked for).
        if std::env::var("MICROTOYS_MAP").is_err() {
            spec::set(minimum_map());
        }
        app.add_plugins(EguiPlugin::default())
            // Typing in a slider box must not also steer the car.
            .insert_resource(bevy_egui::EguiGlobalSettings {
                enable_absorb_bevy_input_system: true,
                ..default()
            })
            .insert_resource(TunerState {
                search: String::new(),
                seed,
                auto: true,
                draft: vec![None; tuning::DEFS.len()],
                map: spec::get(),
                map_dirty: false,
                tab: 0,
                track_sub: 0,
                keep_ratio: true,
                pending: None,
                seen_rebuild: tuning::rebuild_revision(),
                saved_rev: tuning::revision(),
                status: String::new(),
                started: false,
            })
            .add_systems(Startup, open_window)
            .add_systems(Update, (rebuild_when_due, drop_closed_camera, place_windows, quit_with_either_window))
            .add_systems(TunerPass, panel)
            // bevy_egui also gives the game's own camera a context and runs this schedule for it;
            // if the schedule does not exist the whole egui pass fails (and egui panics about a
            // dropped texture update), so make sure it exists even though nothing draws there.
            .add_systems(EguiPrimaryContextPass, || {});
    }
}

/// Opens the tuner window with a camera of its own (on a layer nothing is drawn on).
fn open_window(mut commands: Commands) {
    let window = commands
        .spawn((
            Window {
                title: "MicroToys tuner".into(),
                resolution: WindowResolution::new(460, 820),
                ..default()
            },
            TunerWindow,
        ))
        .id();
    commands.spawn((
        Camera2d,
        RenderTarget::Window(WindowRef::Entity(window)),
        RenderLayers::layer(31),
        EguiSchedule::new(TunerPass),
        TunerCamera(window),
    ));
}

/// Closing the tuner window leaves its camera behind, and egui would then warn every frame about
/// a window that no longer exists: remove the camera with the window.
fn drop_closed_camera(
    mut commands: Commands,
    cams: Query<(Entity, &TunerCamera)>,
    windows: Query<(), With<Window>>,
) {
    for (cam, TunerCamera(window)) in &cams {
        if windows.get(*window).is_err() {
            commands.entity(cam).despawn();
        }
    }
}

/// Puts the game window at the top-left of the screen and the tuner right next to it, so they do
/// not start on top of each other. Runs once, a few frames in, when both windows (and their
/// scale factors) exist.
fn place_windows(
    mut frames: Local<u32>,
    mut done: Local<bool>,
    mut game: Query<&mut Window, With<PrimaryWindow>>,
    mut tuner: Query<&mut Window, (With<TunerWindow>, Without<PrimaryWindow>)>,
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
    // A little extra for the window frame.
    t.position = WindowPosition::At(IVec2::new(g.physical_width() as i32 + 16, 0));
    *done = true;
}

/// Rebuilds the track shortly after a track value changed.
fn rebuild_when_due(mut st: ResMut<TunerState>, mut game: ResMut<Game>, time: Res<Time>) {
    let now = time.elapsed_secs();
    // Every map from now on comes from the panel's seed; the first frame also swaps the
    // start-up map for it so what you see always matches the seed shown.
    if game.fixed_seed != Some(st.seed) {
        game.fixed_seed = Some(st.seed);
        if st.started {
            st.pending = Some(now);
        }
    }
    if !st.started {
        st.started = true;
        st.pending = Some(now);
        // Test setup: fully zoomed out, one car, driven by the autopilot.
        game.zoom = 1.0;
        game.view_zoom = 1.0;
        // No car is racing until the Add car button is pressed: the player's car just waits.
        game.solo = true;
        game.solo_cars = 0;
        game.autopilot = false;
    }
    let rev = tuning::rebuild_revision();
    if rev != st.seen_rebuild {
        st.seen_rebuild = rev;
        if st.auto {
            st.pending = Some(now + REBUILD_DELAY);
        }
    }
    if st.pending.is_some_and(|t| now >= t) {
        st.pending = None;
        game.rebuild_track(st.seed);
    }
}

fn panel(
    ctx: Option<Single<&mut EguiContext, Without<PrimaryEguiContext>>>,
    mut st: ResMut<TunerState>,
    mut game: ResMut<Game>,
    time: Res<Time>,
) {
    let Some(mut ctx) = ctx else { return };
    let st = &mut *st;
    let ctx = ctx.get_mut();
    let mut root = egui::Ui::new(
        ctx.clone(),
        "tuner".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    egui::CentralPanel::default().show(&mut root, |ui| {
        header(ui, st, &mut game, time.elapsed_secs());
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Search");
            ui.text_edit_singleline(&mut st.search);
        });
        let filter = st.search.to_lowercase();
        let live = st.auto;
        let now = time.elapsed_secs();
        let hidden: Vec<&str> = attached_groups(true).into_iter().chain(attached_groups(false)).collect();
        let mut groups: Vec<&str> = Vec::new();
        for d in tuning::DEFS {
            // The jump and bridge settings sit under their counters on the Track tab instead.
            let g = top(d.group);
            if !groups.contains(&g) && !hidden.contains(&g) {
                groups.push(g);
            }
        }
        // A tab for the track (shapes, crossings and what is on the road), one for the map (theme,
        // land and scenery), then one per group of values (a marker shows staged changes).
        st.tab = st.tab.min(groups.len() + 1);
        ui.horizontal_wrapped(|ui| {
            let staged = |g: &str| {
                st.draft
                    .iter()
                    .enumerate()
                    .any(|(i, d)| d.is_some() && top(tuning::DEFS[i].group) == g)
            };
            let mut tab = st.tab;
            let track_mark = if st.map_dirty || attached_groups(true).iter().any(|g| staged(g)) { " *" } else { "" };
            let mark = if st.map_dirty || attached_groups(false).iter().any(|g| staged(g)) { " *" } else { "" };
            ui.selectable_value(&mut tab, 0, format!("Track{track_mark}"));
            ui.selectable_value(&mut tab, 1, format!("Map{mark}"));
            for (t, g) in groups.iter().enumerate() {
                let label = if staged(g) { format!("{g} *") } else { g.to_string() };
                ui.selectable_value(&mut tab, t + 2, label);
            }
            st.tab = tab;
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if !filter.is_empty() {
                // A search looks through every tab.
                ui.weak("Search results from all tabs");
                for i in 0..tuning::DEFS.len() {
                    let d = &tuning::DEFS[i];
                    if d.label.to_lowercase().contains(&filter) || d.name.contains(&filter) {
                        row(ui, i, &mut st.draft[i], live);
                    }
                }
            } else if st.tab < 2 {
                map_section(ui, st, now, st.tab == 0);
            } else {
                let group = groups[st.tab - 2];
                for i in (0..tuning::DEFS.len()).filter(|&i| top(tuning::DEFS[i].group) == group) {
                    row(ui, i, &mut st.draft[i], live);
                }
            }
        });
    });
}

/// Buttons and options along the top.
fn header(ui: &mut egui::Ui, st: &mut TunerState, game: &mut Game, now: f32) {
    ui.horizontal_wrapped(|ui| {
        let cars = game.solo_cars;
        if ui
            .add_enabled(cars < 4, egui::Button::new(format!("Add car ({cars}/4)")))
            .on_hover_text("Nothing races until you add a car: the first sets the car driving, each press after adds another, up to 4. The race restarts on the same map.")
            .clicked()
        {
            game.add_test_car();
        }
        if ui.add_enabled(cars > 0, egui::Button::new("Remove cars")).clicked() {
            game.clear_test_cars();
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button("Save tuning.txt").clicked() {
            st.status = match tuning::save() {
                Ok(()) => {
                    st.saved_rev = tuning::revision();
                    format!("Saved to {}", tuning::FILE)
                }
                Err(e) => format!("Save failed: {e}"),
            };
        }
        if ui.button("Copy as Rust").clicked() {
            let text = tuning::rust_text();
            st.status = if text.is_empty() {
                "Nothing changed".into()
            } else {
                ui.ctx().copy_text(text);
                "Copied rows for the tunables! table".into()
            };
        }
        if ui.button("Reset all").clicked() {
            tuning::reset_all();
            st.draft.fill(None);
            st.status = "All values back to defaults".into();
        }
    });
    ui.horizontal_wrapped(|ui| {
        let pending = st.draft.iter().flatten().count() + st.map_dirty as usize;
        if ui
            .button(if pending > 0 { format!("Apply ({pending})") } else { "Apply".into() })
            .on_hover_text("Use the changed values and restart the race on the seed's map")
            .clicked()
        {
            apply_drafts(st, now);
        }
        if ui
            .checkbox(&mut st.auto, "Apply as I adjust")
            .on_hover_text("Off: changes (marked *) wait until Apply is pressed")
            .changed()
            && st.auto
        {
            apply_drafts(st, now);
        }
        ui.label("Map seed");
        ui.add(egui::DragValue::new(&mut st.seed).speed(1.0));
        if ui.button("Random").clicked() {
            st.seed = (now.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 16;
            st.pending = Some(now);
        }
    });
    let unsaved = tuning::revision() != st.saved_rev;
    ui.weak(format!(
        "{}{}{}",
        st.status,
        if st.status.is_empty() { "" } else { "  |  " },
        if unsaved { "unsaved changes" } else { "saved" }
    ));
}

/// The map request tabs. With `track` set this is the Track tab (how many of each road element,
/// crossings and what is on the road); otherwise the Map tab (theme, land and scenery).
fn map_section(ui: &mut egui::Ui, st: &mut TunerState, now: f32, track: bool) {
    let before = st.map.clone();
    let names = element_names();
    let ranges = element_ranges();
    let actual = spec::last_counts();
    let feats = spec::last_features();
    ui.weak("Each counter shows how many the map has. Change one to ask for that many (0 for none); R goes back to random.");
    if !track {
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Theme")
                .selected_text(st.map.theme.map_or("Random", |t| spec::THEME_NAMES[t]))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.map.theme, None, "Random");
                    for (t, name) in spec::THEME_NAMES.iter().enumerate() {
                        ui.selectable_value(&mut st.map.theme, Some(t), *name);
                    }
                });
            info(ui, spec::THEME_HELP);
        });
    } else {
        // The Track tab has two parts: what is on the road, and the shapes the road is made of.
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.track_sub, 0, "Track items");
            ui.selectable_value(&mut st.track_sub, 1, "Road shape");
        });
        ui.separator();
    }
    let shapes = track && st.track_sub == 1;
    let items = !track || st.track_sub == 0;
    if shapes {
        ui.label("How many of each road shape the circuit is built from");
        for (e, name) in names.iter().enumerate() {
            let (lo, hi) = ranges.get(e).copied().unwrap_or((0, 60));
            let help = spec::element_help(name);
            let want = count_row(ui, name, help, st.map.count(e), actual.get(e).copied().unwrap_or(0), lo, hi);
            st.map.set_count(e, want);
        }
        ui.separator();
        ui.label("Road features and crossings");
    }
    if items {
        ui.label(if track {
            "On the track (how many are placed, space permitting)"
        } else {
            "Land and scenery around the track"
        });
    }
    for (f, name) in spec::FEATURES.iter().enumerate() {
        // Features that shape the road sit under the road shape counters; everything else under
        // its own part.
        let show = if is_road_shape(f) {
            shapes
        } else {
            items && spec::feature_on_track(f) == track
        };
        if !show {
            continue;
        }
        let (lo, hi) = spec::FEATURE_RANGES[f];
        let want = count_row(ui, name, spec::FEATURE_HELP[f], st.map.feature(f), feats.get(f).copied().unwrap_or(0), lo, hi);
        st.map.set_feature(f, want);
        // The settings that shape a feature open as a drop-down right under its counter.
        for group in feature_groups(f) {
            group_rows(ui, st, group, f);
        }
    }
    if shapes && st.map.wants_counts() {
        let off = st.map.deviation(&actual);
        ui.weak(if off == 0 {
            "This map matches the request".to_string()
        } else {
            format!("Closest found is off by {off} (try another seed or fewer constraints)")
        });
    }
    ui.horizontal(|ui| {
        if ui.button("All minimum").on_hover_text("The plainest map: every counter at its lowest").clicked() {
            st.map = minimum_map();
        }
        if ui.button("All random").on_hover_text("Drop every request").clicked() {
            st.map = spec::MapSpec::new();
        }
    });
    if st.map != before {
        if st.auto {
            spec::set(st.map.clone());
            st.map_dirty = false;
            st.pending = Some(now + REBUILD_DELAY);
        } else {
            st.map_dirty = st.map != spec::get();
        }
    }
}

/// The sliders of one value group in an expandable section (open by default). For the crossings
/// a tick box keeps the shape in proportion: the values that make up one ramp or bridge are
/// scaled together, so moving any one of them moves the others to match.
fn group_rows(ui: &mut egui::Ui, st: &mut TunerState, group: &str, salt: usize) {
    let live = st.auto;
    // The values of this group that scale together (the jump ramp's height and length; the
    // bridge's height, approach and deck length).
    let linked: &[&str] = match group {
        "Jump crossing" => &["ramp_h", "ramp_len"],
        _ => &[],
    };
    let idx: Vec<usize> = linked
        .iter()
        .filter_map(|n| tuning::DEFS.iter().position(|d| d.name == *n))
        .collect();
    let shown = |st: &TunerState, i: usize| st.draft[i].unwrap_or_else(|| tuning::value(i));
    egui::CollapsingHeader::new(format!("{group} settings"))
        .id_salt((group, salt))
        // The crossings start open, the rest closed.
        .default_open(matches!(group, "Bridge crossing" | "Jump crossing"))
        .show(ui, |ui| {
            if idx.len() >= 2 {
                ui.checkbox(&mut st.keep_ratio, "Keep the proportions when changing one value")
                    .on_hover_text("Moving height, approach or deck length moves the others by the same factor, so the slope stays gentle and the approach smooth. The generator also never builds a ramp steeper than the default slope, even with this off.");
            }
            if idx.len() >= 2 {
                ui.weak(format!("Length either side of the crossing is capped at {CROSSING_REACH} px (the straight road there): a longer deck shortens the approach, and a tall ramp may get steeper than the default slope."));
            }
            // The bridge's three figures are always linked: height = approach length x gradient.
            let bridge: Option<[usize; 4]> = if group == "Bridge crossing" {
                let find = |n: &str| tuning::DEFS.iter().position(|d| d.name == n);
                match (find("bridge_h"), find("bridge_ramp"), find("bridge_slope"), find("bridge_deck")) {
                    (Some(h), Some(l), Some(s), Some(d)) => Some([h, l, s, d]),
                    _ => None,
                }
            } else {
                None
            };
            if bridge.is_some() {
                ui.weak("Height = approach length x gradient, and half the deck plus the approach has to fit on the straight road at the crossing, so moving one figure moves the others and the approach is always smooth.");
            }
            let bridge_before = bridge.map(|b| b.map(|i| shown(st, i)));
            let before: Vec<f32> = idx.iter().map(|&i| shown(st, i)).collect();
            rows_tree(ui, st, group, &format!("{group}#{salt}"), live);
            if let (Some(b), Some(old)) = (bridge, bridge_before) {
                let new = b.map(|i| shown(st, i));
                let moved: Vec<usize> = (0..4).filter(|&k| new[k] != old[k]).collect();
                if let [k] = moved[..] {
                    let which = [
                        tuning::Moved::Height,
                        tuning::Moved::Length,
                        tuning::Moved::Gradient,
                        tuning::Moved::Deck,
                    ][k];
                    let (h, l, s, d) = tuning::bridge_link(new[0], new[1], new[2], new[3], which);
                    put(st, b[0], h);
                    put(st, b[1], l);
                    put(st, b[2], s);
                    put(st, b[3], d);
                }
            }
            if idx.len() >= 2 && st.keep_ratio {
                let after: Vec<f32> = idx.iter().map(|&i| shown(st, i)).collect();
                let changed: Vec<usize> = (0..idx.len()).filter(|&k| after[k] != before[k]).collect();
                if let [k] = changed[..] {
                    // How far the moved value is from its default; the others go the same factor
                    // from theirs, limited so every one stays inside its range.
                    let scale = after[k] / tuning::DEFS[idx[k]].default;
                    let lo = idx.iter().map(|&i| tuning::DEFS[i].min / tuning::DEFS[i].default).fold(0.0, f32::max);
                    let hi = idx.iter().map(|&i| tuning::DEFS[i].max / tuning::DEFS[i].default).fold(f32::MAX, f32::min);
                    let scale = scale.max(lo).min(hi);
                    for &i in &idx {
                        put(st, i, tuning::DEFS[i].default * scale);
                    }
                }
            }
        });
}

/// The rows of value group `path` and, nested to any depth, every group below it (`path/child`,
/// `path/child/grandchild`, ...), each as its own drop-down.
fn rows_tree(ui: &mut egui::Ui, st: &mut TunerState, path: &str, salt: &str, live: bool) {
    for i in (0..tuning::DEFS.len()).filter(|&i| tuning::DEFS[i].group == path) {
        row(ui, i, &mut st.draft[i], live);
    }
    let prefix = format!("{path}/");
    let mut children: Vec<&'static str> = Vec::new();
    for d in tuning::DEFS {
        if let Some(rest) = d.group.strip_prefix(prefix.as_str()) {
            let seg = rest.split('/').next().unwrap_or(rest);
            if !children.contains(&seg) {
                children.push(seg);
            }
        }
    }
    for seg in children {
        let child = format!("{prefix}{seg}");
        egui::CollapsingHeader::new(seg)
            .id_salt((salt, &child))
            .default_open(matches!(top(path), "Bridge crossing" | "Jump crossing"))
            .show(ui, |ui| rows_tree(ui, st, &child, salt, live));
    }
}

/// Sets value `i` (clamped to its range): at once when applying live, otherwise staged.
fn put(st: &mut TunerState, i: usize, v: f32) {
    let d = &tuning::DEFS[i];
    let v = v.clamp(d.min, d.max);
    if st.auto {
        tuning::set(i, v);
        st.draft[i] = None;
    } else {
        st.draft[i] = (v != tuning::value(i)).then_some(v);
    }
}

/// A little "i" that explains an option when the mouse rests on it.
fn info(ui: &mut egui::Ui, help: &str) {
    if !help.is_empty() {
        ui.add(egui::Button::new(egui::RichText::new("i").italics()).small().frame(false))
            .on_hover_text(help);
    }
}

/// A counter showing how many of `name` the map has (or the number asked for). Changing it asks
/// for that many; `R` drops the request again. The selector only goes from `min` to `max`.
/// Returns the wanted count (`None`: not asked for).
fn count_row(
    ui: &mut egui::Ui,
    name: &str,
    help: &str,
    want: Option<usize>,
    actual: usize,
    min: usize,
    max: usize,
) -> Option<usize> {
    let before = want.unwrap_or(actual).clamp(min, max);
    let mut n = before;
    let mut cleared = false;
    ui.horizontal(|ui| {
        cleared = ui
            .add_enabled(want.is_some(), egui::Button::new("R").small())
            .on_hover_text("Back to random")
            .clicked();
        ui.add(egui::DragValue::new(&mut n).range(min..=max));
        if ui.small_button(" - ").clicked() {
            n = n.saturating_sub(1).max(min);
        }
        if ui.small_button(" + ").clicked() {
            n = (n + 1).min(max);
        }
        ui.label(name);
        info(ui, help);
        ui.weak(format!("({min}-{max})"));
        if want.is_some() && n != actual {
            ui.weak(format!("map has {actual}"));
        }
    });
    if cleared {
        None
    } else if n != before {
        Some(n)
    } else {
        want
    }
}

/// Applies every staged change and restarts the race on the seed's map.
fn apply_drafts(st: &mut TunerState, now: f32) {
    if std::mem::take(&mut st.map_dirty) {
        spec::set(st.map.clone());
    }
    for (i, d) in st.draft.iter_mut().enumerate() {
        if let Some(v) = d.take() {
            tuning::set(i, v);
        }
    }
    st.pending = Some(now);
}

/// One slider with its reset and step buttons. With `live` off a change is only staged in
/// `draft` (marked `*`) until Apply.
fn row(ui: &mut egui::Ui, i: usize, draft: &mut Option<f32>, live: bool) {
    let d = &tuning::DEFS[i];
    let cur = tuning::value(i);
    let mut v = draft.unwrap_or(cur);
    let mut new = None;
    ui.horizontal(|ui| {
        ui.label(if draft.is_some() { "*" } else { " " });
        let reset = ui.add_enabled(v != d.default, egui::Button::new("R").small());
        if reset.on_hover_text(format!("Default {:?}", d.default)).clicked() {
            new = Some(d.default);
        }
        // Nudge by one step down / up (`step` is about 1% of the range).
        let step = step_for(d);
        if ui.small_button(" - ").on_hover_text(format!("-{step}")).clicked() {
            new = Some(v - step);
        }
        if ui.small_button(" + ").on_hover_text(format!("+{step}")).clicked() {
            new = Some(v + step);
        }
        let label = if d.rebuild { format!("{} (rebuilds)", d.label) } else { d.label.to_string() };
        if ui
            .add(egui::Slider::new(&mut v, d.min..=d.max).text(label))
            .changed()
        {
            new = Some(v);
        }
        info(ui, tuning::help(d.name));
    });
    if let Some(n) = new {
        let n = n.clamp(d.min, d.max);
        if live {
            tuning::set(i, n);
            *draft = None;
        } else {
            *draft = (n != cur).then_some(n);
        }
    }
}

/// Size of one -/+ click: about 1% of the range, rounded to 1, 2 or 5 times a power of ten.
fn step_for(d: &tuning::Def) -> f32 {
    let raw = (d.max - d.min) / 100.0;
    let pow = 10f32.powf(raw.log10().floor());
    let m = raw / pow;
    let nice = if m < 1.5 {
        1.0
    } else if m < 3.5 {
        2.0
    } else if m < 7.5 {
        5.0
    } else {
        10.0
    };
    nice * pow
}
