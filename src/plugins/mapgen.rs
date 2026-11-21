//! Map generator tuner (`cargo tune -- mapgen`).
//!
//! Two windows: the game itself, driven by its autopilot round a whole random map, and a tuner of
//! sliders for the generator's rules and limits (the "Map generator" rows of `tuning.rs`: how
//! often a map crosses itself, how many detours the loop gets, how many hills, woods, puddles ...).
//! Every slider is baked into the map, so a change rebuilds the same seed. "New seed" draws a
//! different map and "Sample maps" generates a batch of layouts and averages them, which shows what
//! the rules produce overall rather than on one map.

use super::bench::{apply_theme, card_frame, info, row, ui_camera_base, ACCENT, OK, PANEL, STAGED};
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
                auto: true,
                draft: vec![None; tuning::DEFS.len()],
                pending: None,
                seen_rebuild: tuning::rebuild_revision(),
                started: false,
                status: String::new(),
                stats: None,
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
                resolution: WindowResolution::new(480, 900),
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

/// Puts the tuner to the right of the game window, once a few frames in.
fn place_windows(
    mut frames: Local<u32>,
    mut done: Local<bool>,
    game: Query<&Window, With<PrimaryWindow>>,
    mut tuner: Query<&mut Window, (With<GenWindow>, Without<PrimaryWindow>)>,
) {
    if *done {
        return;
    }
    *frames += 1;
    if *frames < 5 {
        return;
    }
    let (Ok(g), Ok(mut t)) = (game.single(), tuner.single_mut()) else {
        return;
    };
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
    game.solo_cars = 1;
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
    if st.auto {
        tuning::set(i, v);
        st.draft[i] = None;
    } else {
        st.draft[i] = (v != tuning::value(i)).then_some(v);
    }
}

fn small(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into())
        .small()
        .color(egui::Color32::from_gray(160))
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
    let now = time.elapsed_secs();
    let staged = st.draft.iter().flatten().count();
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
                        .size(16.0)
                        .color(ACCENT),
                );
                info(
                    ui,
                    "The rules and limits the map generator follows. Each slider changes how maps are drawn; the same seed is rebuilt with the new rules so you can compare.",
                );
            });
            ui.horizontal(|ui| {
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
            ui.add_space(4.0);
            pickers(ui, &mut st, now);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut st.auto, "Live apply");
                if !st.auto && staged > 0 {
                    ui.label(egui::RichText::new(format!("{staged} staged")).small().color(STAGED));
                }
                ui.checkbox(&mut game.autopilot, "Autopilot");
            });
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    for (i, d) in st.draft.iter_mut().enumerate() {
                        if let Some(v) = d.take() {
                            tuning::set(i, v);
                        }
                    }
                    st.pending = Some(now);
                }
                if ui.button("Save tuning.txt").clicked() {
                    st.status = match tuning::save() {
                        Ok(()) => format!("Saved to {}", tuning::FILE),
                        Err(e) => format!("Save failed: {e}"),
                    };
                }
                if ui.button("Reset").clicked() {
                    for i in st.rows.clone() {
                        tuning::reset(i);
                    }
                    st.draft.fill(None);
                    st.pending = Some(now);
                    st.status = "Generator values back to defaults".into();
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
            });
            if !st.status.is_empty() {
                ui.label(
                    egui::RichText::new(&st.status)
                        .italics()
                        .small()
                        .color(egui::Color32::from_gray(180)),
                );
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    this_map(ui);
                    sampler(ui, &mut st, cfg.seed, now);
                    ui.add_space(4.0);
                    sliders(ui, &mut st);
                });
        });
}

/// Theme and crossing pickers: pin what the generator is asked for while tuning the rest.
fn pickers(ui: &mut egui::Ui, st: &mut GenState, now: f32) {
    let mut s = spec::get();
    let before = s.clone();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Theme").strong());
        info(ui, spec::THEME_HELP);
    });
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(s.theme.is_none(), "Random").clicked() {
            s.theme = None;
        }
        for (i, name) in THEME_NAMES.iter().enumerate() {
            if ui.selectable_label(s.theme == Some(i), *name).clicked() {
                s.theme = Some(i);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Crossing").strong());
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
        spec::set(s);
        st.pending = Some(now);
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

/// The sliders, one collapsing section per group (the part of the group name after the root).
fn sliders(ui: &mut egui::Ui, st: &mut GenState) {
    let live = st.auto;
    let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
    for &i in &st.rows {
        let g = tuning::DEFS[i]
            .group
            .strip_prefix(bench::MAPGEN_GROUP)
            .map_or("", |g| g.trim_start_matches('/'));
        match groups.iter_mut().find(|(name, _)| *name == g) {
            Some((_, rows)) => rows.push(i),
            None => groups.push((g, vec![i])),
        }
    }
    for (name, rows) in groups {
        let changed = rows.iter().any(|&i| tuning::changed(i));
        let mut title = egui::RichText::new(if name.is_empty() { "General" } else { name }).strong();
        if changed {
            title = title.color(OK);
        }
        egui::CollapsingHeader::new(title)
            .default_open(false)
            .show(ui, |ui| {
                for i in rows {
                    if is_rule(i) {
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
            });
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
