//! Feature ramp bench (`cargo tune -- [feature]`).
//!
//! Three windows: the preview strip, a tuner of sliders, and a list for picking which feature
//! the strip emulates. Each egui window has its own camera and pass; the preview pass stays empty.

use super::Frame as FrameSet;
use crate::bench::{self, BenchConfig};
use crate::game::Game;
use crate::track::spec::{self, FEATURES};
use crate::track::Surface;
use crate::tuning;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::RenderTarget;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::window::{
    PrimaryWindow, WindowCloseRequested, WindowPosition, WindowRef, WindowResolution,
};
use bevy_egui::egui::{self, CornerRadius, Frame, Margin};
use bevy_egui::{EguiContext, EguiPlugin, EguiPrimaryContextPass, EguiSchedule};

/// Draws the controls window. The preview window's pass stays empty.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct BenchPass;

/// Draws the feature list.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct SelectPass;

/// The controls window.
#[derive(Component)]
struct BenchWindow;

/// The feature-list window.
#[derive(Component)]
struct SelectWindow;

/// Camera whose only job is to host egui for [`BenchWindow`].
#[derive(Component)]
struct BenchCamera(Entity);

/// Camera whose only job is to host egui for [`SelectWindow`].
#[derive(Component)]
struct SelectCamera(Entity);

pub(super) const ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 148, 58);
pub(super) const PANEL: egui::Color32 = egui::Color32::from_rgb(28, 30, 36);
const CARD: egui::Color32 = egui::Color32::from_rgb(38, 41, 50);
pub(super) const STAGED: egui::Color32 = egui::Color32::from_rgb(255, 210, 90);
pub(super) const OK: egui::Color32 = egui::Color32::from_rgb(120, 200, 140);
pub(super) const WARN: egui::Color32 = egui::Color32::from_rgb(240, 170, 90);

#[derive(Resource)]
struct BenchState {
    rows: Vec<usize>,
    auto: bool,
    draft: Vec<Option<f32>>,
    pending: Option<f32>,
    seen_rebuild: u32,
    saved_rev: u32,
    started: bool,
    status: String,
    keep_ramp_ratio: bool,
    keep_bridge_ratio: bool,
    /// Surfaces ticked in the tuner. One is the whole strip; more than one repeat along it.
    surfaces: Vec<Surface>,
}

pub struct FeatureBenchPlugin;

impl Plugin for FeatureBenchPlugin {
    fn build(&self, app: &mut App) {
        let cfg = app.world().resource::<BenchConfig>();
        let rows = bench::tuning_rows_for_bench(cfg.feature);
        app.add_plugins(EguiPlugin::default())
            .insert_resource(bevy_egui::EguiGlobalSettings {
                enable_absorb_bevy_input_system: true,
                ..default()
            })
            .insert_resource(BenchState {
                rows,
                auto: true,
                draft: vec![None; tuning::DEFS.len()],
                pending: None,
                seen_rebuild: tuning::rebuild_revision(),
                saved_rev: tuning::revision(),
                started: false,
                status: String::new(),
                keep_ramp_ratio: true,
                keep_bridge_ratio: true,
                surfaces: vec![Surface::Dirt],
            })
            .add_systems(Startup, open_controls)
            .add_systems(
                Update,
                (
                    bench_window,
                    place_windows,
                    drop_closed_camera,
                    quit_with_either_window,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    bench_slide_road,
                    bench_init,
                    rebuild_when_due,
                    bench_keep_straight,
                )
                    .chain()
                    .in_set(FrameSet::View)
                    .before(FrameSet::Track),
            )
            // bevy_egui runs this for the preview camera. It has to exist even though the
            // sliders are drawn on `BenchPass`.
            .add_systems(EguiPrimaryContextPass, preview_window)
            .add_systems(BenchPass, panel)
            .add_systems(SelectPass, selector);
    }
}

/// Preview window: no controls. They are on [`BenchPass`].
fn preview_window() {}

/// Opens the feature list and the tuner, each with a camera on a layer the game never draws to.
fn open_controls(mut commands: Commands) {
    let list = commands
        .spawn((
            Window {
                title: "MicroToys features".into(),
                resolution: WindowResolution::new(300, 640),
                ..default()
            },
            SelectWindow,
        ))
        .id();
    commands.spawn((ui_camera_base(list, SelectPass), SelectCamera(list)));
    let tuner = commands
        .spawn((
            Window {
                title: "MicroToys tuner".into(),
                resolution: WindowResolution::new(440, 720),
                ..default()
            },
            BenchWindow,
        ))
        .id();
    commands.spawn((ui_camera_base(tuner, BenchPass), BenchCamera(tuner)));
}

pub(super) fn ui_camera_base(window: Entity, schedule: impl ScheduleLabel) -> impl Bundle {
    (
        Camera2d,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(
                28.0 / 255.0,
                30.0 / 255.0,
                36.0 / 255.0,
            )),
            ..default()
        },
        RenderTarget::Window(WindowRef::Entity(window)),
        RenderLayers::layer(31),
        EguiSchedule::new(schedule),
        Msaa::Off,
    )
}

/// Closing a controls window leaves its camera behind, and egui would then warn every frame
/// about a window that no longer exists.
fn drop_closed_camera(
    mut commands: Commands,
    bench: Query<(Entity, &BenchCamera)>,
    list: Query<(Entity, &SelectCamera)>,
    windows: Query<(), With<Window>>,
) {
    for (cam, BenchCamera(window)) in &bench {
        if windows.get(*window).is_err() {
            commands.entity(cam).despawn();
        }
    }
    for (cam, SelectCamera(window)) in &list {
        if windows.get(*window).is_err() {
            commands.entity(cam).despawn();
        }
    }
}

/// Puts the feature list at the top-left, the preview beside it, and the tuner to the right of
/// that. Runs once, a few frames in, when the windows and their scale factors exist.
fn place_windows(
    mut frames: Local<u32>,
    mut done: Local<bool>,
    mut game: Query<&mut Window, With<PrimaryWindow>>,
    mut tuner: Query<
        &mut Window,
        (
            With<BenchWindow>,
            Without<PrimaryWindow>,
            Without<SelectWindow>,
        ),
    >,
    mut list: Query<
        &mut Window,
        (
            With<SelectWindow>,
            Without<PrimaryWindow>,
            Without<BenchWindow>,
        ),
    >,
) {
    if *done {
        return;
    }
    *frames += 1;
    if *frames < 5 {
        return;
    }
    let (Ok(mut g), Ok(mut t), Ok(mut s)) =
        (game.single_mut(), tuner.single_mut(), list.single_mut())
    else {
        return;
    };
    let list_w = s.physical_width() as i32;
    let preview_w = g.physical_width() as i32;
    s.position = WindowPosition::At(IVec2::ZERO);
    g.position = WindowPosition::At(IVec2::new(list_w + 16, 0));
    t.position = WindowPosition::At(IVec2::new(list_w + preview_w + 32, 0));
    *done = true;
}

/// Closing either window quits. Otherwise the other one would stay open on its own.
fn quit_with_either_window(
    mut closing: MessageReader<WindowCloseRequested>,
    mut exit: MessageWriter<AppExit>,
) {
    if closing.read().count() > 0 {
        exit.write(AppExit::Success);
    }
}

const BENCH_W: f32 = 560.0;
const BENCH_H: f32 = 280.0;

fn bench_window(
    mut done: Local<bool>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if *done {
        return;
    }
    let Ok(mut w) = windows.single_mut() else {
        return;
    };
    w.resolution = WindowResolution::new(BENCH_W as u32, BENCH_H as u32);
    w.title = "MicroToys feature bench".into();
    *done = true;
}

fn bench_init(
    mut st: ResMut<BenchState>,
    mut game: ResMut<Game>,
    cfg: Res<BenchConfig>,
    time: Res<Time>,
) {
    if st.started {
        return;
    }
    st.started = true;
    st.pending = Some(time.elapsed_secs());
    game.fixed_seed = Some(cfg.seed);
    game.bench_preview = true;
    game.bench_feature = Some(cfg.feature);
    game.bench_surfaces = st.surfaces.clone();
    game.bench_window_x = bench::snap_x(bench::BENCH_SPAWN_X);
    game.zoom = bench::BENCH_VIEW_ZOOM;
    game.view_zoom = bench::BENCH_VIEW_ZOOM;
    game.solo = true;
    game.solo_cars = 1;
    game.autopilot = true;
    game.bench_autopilot = true;
    game.splash = false;
    game.menu = None;
    game.menu_open = false;
    game.paused = false;
    game.pause_opts = None;
    game.track_ready = false;
    game.start_race();
}

fn rebuild_when_due(
    mut st: ResMut<BenchState>,
    mut game: ResMut<Game>,
    cfg: Res<BenchConfig>,
    time: Res<Time>,
) {
    let now = time.elapsed_secs();
    let rev = tuning::rebuild_revision();
    if rev != st.seen_rebuild {
        st.seen_rebuild = rev;
        // Due this frame, including while a slider is still held. A delay here would
        // keep sliding forward for the whole drag and the strip would only update on release.
        if st.auto {
            st.pending = Some(now);
        }
    }
    if st.pending.is_some_and(|t| now >= t) {
        st.pending = None;
        game.rebuild_track(cfg.seed);
        game.refresh_bench_loop();
    }
}

fn bench_slide_road(mut game: ResMut<Game>) {
    game.slide_bench_road();
}

/// Autopilot: keep the preview on a flat eastbound line (not the main game's AI line) at the
/// tuner's cruise speed. Runs after physics, so the speed it sets is what the next frame starts
/// from. Off, the player drives and nothing is touched.
fn bench_keep_straight(mut game: ResMut<Game>) {
    if !game.bench_preview || !game.bench_autopilot || game.cars.is_empty() {
        return;
    }
    let Some(loop_) = game.bench_loop else {
        return;
    };
    let car = &mut game.cars[0];
    car.angle = 0.0;
    car.pos.y += (loop_.lane_y - car.pos.y) * 0.35;
    // Features may slow the car a little before it is topped up; it never runs above the target.
    if car.speed < loop_.cruise * 0.9 || car.speed > loop_.cruise {
        car.speed = loop_.cruise;
    }
}

/// Feature list. Choosing one rebuilds the strip and swaps the tuner's sliders.
fn selector(
    ctx: Option<Single<&mut EguiContext, With<SelectCamera>>>,
    mut cfg: ResMut<BenchConfig>,
    mut st: ResMut<BenchState>,
    mut game: ResMut<Game>,
    time: Res<Time>,
    mut scrolled: Local<Option<usize>>,
) {
    let Some(mut ctx) = ctx else {
        return;
    };
    let ctx = ctx.get_mut();
    apply_theme(ctx);
    let rect = ctx.content_rect();
    let mut pick = None;
    egui::Window::new("features")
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
            ui.label(
                egui::RichText::new("Emulate")
                    .strong()
                    .size(16.0)
                    .color(ACCENT),
            );
            ui.label(
                egui::RichText::new("What the strip shows")
                    .small()
                    .color(egui::Color32::from_gray(150)),
            );
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, name) in FEATURES.iter().enumerate() {
                        if !spec::feature_on_track(i) {
                            continue;
                        }
                        let on = i == cfg.feature;
                        let mut text = egui::RichText::new(*name);
                        if on {
                            text = text.strong().color(ACCENT);
                        }
                        let resp = ui
                            .selectable_label(on, text)
                            .on_hover_text(spec::FEATURE_HELP[i]);
                        if scrolled.is_none() && on {
                            resp.scroll_to_me(Some(egui::Align::Center));
                            *scrolled = Some(i);
                        }
                        if resp.clicked() {
                            pick = Some(i);
                        }
                    }
                });
        });
    if let Some(i) = pick.filter(|i| *i != cfg.feature) {
        cfg.feature = i;
        game.bench_feature = Some(i);
        st.rows = bench::tuning_rows_for_bench(i);
        st.draft.fill(None);
        st.pending = Some(time.elapsed_secs());
        st.status.clear();
        *scrolled = None;
    }
}

fn panel(
    ctx: Option<Single<&mut EguiContext, With<BenchCamera>>>,
    mut st: ResMut<BenchState>,
    cfg: Res<BenchConfig>,
    mut game: ResMut<Game>,
    time: Res<Time>,
) {
    let Some(mut ctx) = ctx else {
        return;
    };
    let ctx = ctx.get_mut();
    apply_theme(ctx);
    let feature_name = FEATURES[cfg.feature];
    let now = time.elapsed_secs();
    let pending = st.draft.iter().flatten().count();

    // egui 0.36 panels take a `Ui`. bevy_egui only hands this pass a `Context`, so a
    // borderless window pinned to the viewport is the full-window control panel.
    let rect = ctx.content_rect();
    egui::Window::new("tuner")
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
                    egui::RichText::new(feature_name)
                        .strong()
                        .size(16.0)
                        .color(ACCENT),
                );
                info(ui, spec::FEATURE_HELP[cfg.feature]);
            });
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("seed {}", cfg.seed))
                        .small()
                        .color(egui::Color32::from_gray(150)),
                );
                let placed = spec::last_features().get(cfg.feature).copied().unwrap_or(0);
                ui.label(
                    egui::RichText::new(format!("{placed} on road"))
                        .small()
                        .color(egui::Color32::from_gray(150)),
                );
            });
            ui.add_space(4.0);
            road_types(ui, &mut st, &mut game, now);
            if !spec::feature_on_track(cfg.feature) {
                ui.weak("Landscape feature: full maps only — not on this straight strip.");
            }
            if std::env::var("MICROTOYS_MAP").is_ok() {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("MICROTOYS_MAP").small());
                    info(ui, spec::THEME_HELP);
                    if let Some(name) = crate::track::element_names().first() {
                        info(ui, spec::element_help(name));
                    }
                    let cells: usize = spec::last_counts().iter().sum();
                    ui.label(egui::RichText::new(format!("{cells} layout cells")).small());
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut st.auto, "Live apply");
                if st.auto {
                    ui.label(egui::RichText::new("on").small().color(OK));
                } else if pending > 0 {
                    ui.label(
                        egui::RichText::new(format!("{pending} staged"))
                            .small()
                            .color(STAGED),
                    );
                }
            });
            drive_controls(ui, &mut game);
            if matches!(cfg.feature, spec::JUMPS) {
                ui.checkbox(&mut st.keep_ramp_ratio, "Keep jump ramp proportions");
            }
            if matches!(cfg.feature, spec::BRIDGES) {
                ui.checkbox(&mut st.keep_bridge_ratio, "Keep bridge proportions");
            }
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    apply_drafts(&mut st, now);
                }
                if ui.button("Save tuning.txt").clicked() {
                    match tuning::save() {
                        Ok(()) => {
                            st.saved_rev = tuning::revision();
                            st.status = format!("Saved to {}", tuning::FILE);
                        }
                        Err(e) => st.status = format!("Save failed: {e}"),
                    }
                }
                if ui.button("Reset all").clicked() {
                    tuning::reset_all();
                    st.draft.fill(None);
                    st.pending = Some(now);
                    st.status = "All values back to defaults".into();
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
            if game.bench_preview && !game.cars.is_empty() {
                ui.label(
                    egui::RichText::new(format!("x {:.0}", game.cars[0].pos.x))
                        .small()
                        .color(egui::Color32::from_gray(140)),
                );
            }
            if !st.status.is_empty() {
                ui.label(
                    egui::RichText::new(&st.status)
                        .italics()
                        .small()
                        .color(egui::Color32::from_gray(180)),
                );
            }
            ui.separator();
            if st.rows.is_empty() {
                ui.weak("No sliders for this feature yet.");
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let live = st.auto;
                    let jumps = matches!(cfg.feature, spec::JUMPS);
                    let bridges = matches!(cfg.feature, spec::BRIDGES);
                    for i in st.rows.clone() {
                        if let Some(v) = row(ui, i, &mut st.draft[i], live) {
                            put(&mut st, i, v, jumps, bridges);
                        }
                    }
                });
        });
}

/// Autopilot on: the car cruises its lane at the slider's speed. Off: WASD / arrows drive it.
fn drive_controls(ui: &mut egui::Ui, game: &mut Game) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut game.bench_autopilot, "Autopilot");
        let on = game.bench_autopilot;
        if let Some(loop_) = game.bench_loop.as_mut() {
            ui.add_enabled(
                on,
                egui::Slider::new(&mut loop_.cruise, CRUISE_MIN..=CRUISE_MAX)
                    .suffix(" px/s")
                    .fixed_decimals(0),
            )
            .on_hover_text("Cruise speed. Stock top speed is 200; above that is a nitro run.");
        }
        if !on {
            ui.label(
                egui::RichText::new("WASD to drive")
                    .small()
                    .color(egui::Color32::from_gray(160)),
            );
        }
    });
}

/// Range of the autopilot speed slider (px/s).
const CRUISE_MIN: f32 = 40.0;
const CRUISE_MAX: f32 = 280.0;

/// Tick surfaces on and off. One ticked surface is the whole road; several repeat along the strip
/// in the order they are listed.
fn road_types(ui: &mut egui::Ui, st: &mut BenchState, game: &mut Game, now: f32) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Road").strong());
        info(
            ui,
            "Tick one surface for the whole strip. Tick more than one and they repeat along the road in uneven stretches, fading into each other.",
        );
    });
    ui.horizontal_wrapped(|ui| {
        for s in Surface::ALL {
            let on = st.surfaces.contains(&s);
            if ui.selectable_label(on, s.label()).clicked() {
                toggle_surface(st, game, s, now);
            }
        }
    });
    if st.surfaces.len() > 1 {
        let names = st
            .surfaces
            .iter()
            .map(|s| s.label())
            .collect::<Vec<_>>()
            .join(", ");
        ui.label(
            egui::RichText::new(format!("Mixed: {names}"))
                .small()
                .color(egui::Color32::from_gray(160)),
        );
    }
}

fn toggle_surface(st: &mut BenchState, game: &mut Game, s: Surface, now: f32) {
    if let Some(i) = st.surfaces.iter().position(|x| *x == s) {
        if st.surfaces.len() == 1 {
            return;
        }
        st.surfaces.remove(i);
    } else {
        let rank = |s: Surface| Surface::ALL.iter().position(|x| *x == s).unwrap_or(0);
        let at = st
            .surfaces
            .iter()
            .position(|x| rank(*x) > rank(s))
            .unwrap_or(st.surfaces.len());
        st.surfaces.insert(at, s);
    }
    game.bench_surfaces.clone_from(&st.surfaces);
    st.pending = Some(now);
}

fn apply_drafts(st: &mut BenchState, now: f32) {
    for (i, d) in st.draft.iter_mut().enumerate() {
        if let Some(v) = d.take() {
            tuning::set(i, v);
        }
    }
    st.pending = Some(now);
}

pub(super) fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.slider_width = 140.0;
        style.visuals.window_fill = PANEL;
        style.visuals.panel_fill = PANEL;
        style.visuals.hyperlink_color = ACCENT;
        style.visuals.warn_fg_color = WARN;
    });
}

pub(super) fn card_frame() -> Frame {
    Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(55, 58, 68)))
}

pub(super) fn info(ui: &mut egui::Ui, help: &str) {
    if !help.is_empty() {
        ui.add(egui::Button::new("?").small()).on_hover_text(help);
    }
}

fn put(st: &mut BenchState, i: usize, v: f32, jumps: bool, bridges: bool) {
    let d = &tuning::DEFS[i];
    let v = v.clamp(d.min, d.max);
    if st.auto {
        tuning::set(i, v);
        st.draft[i] = None;
        if jumps && st.keep_ramp_ratio {
            link_ramp_h_len(st, i, v);
        }
        if bridges && st.keep_bridge_ratio {
            link_bridge(st, i);
        }
    } else {
        st.draft[i] = (v != tuning::value(i)).then_some(v);
    }
}

fn link_bridge(st: &mut BenchState, moved: usize) {
    let find = |n: &str| tuning::DEFS.iter().position(|d| d.name == n);
    let (Some(bh), Some(br), Some(bs), Some(bd)) = (
        find("bridge_h"),
        find("bridge_ramp"),
        find("bridge_slope"),
        find("bridge_deck"),
    ) else {
        return;
    };
    if ![bh, br, bs, bd].contains(&moved) {
        return;
    }
    let which = match moved {
        i if i == bh => tuning::Moved::Height,
        i if i == br => tuning::Moved::Length,
        i if i == bs => tuning::Moved::Gradient,
        _ => tuning::Moved::Deck,
    };
    let (h, l, s, d) = tuning::bridge_link(
        tuning::value(bh),
        tuning::value(br),
        tuning::value(bs),
        tuning::value(bd),
        which,
    );
    for (i, nv) in [(bh, h), (br, l), (bs, s), (bd, d)] {
        if st.auto {
            tuning::set(i, nv);
            st.draft[i] = None;
        } else {
            st.draft[i] = (nv != tuning::value(i)).then_some(nv);
        }
    }
}

fn link_ramp_h_len(st: &mut BenchState, moved: usize, v: f32) {
    let find = |n: &str| tuning::DEFS.iter().position(|d| d.name == n);
    let (Some(hi), Some(li)) = (find("ramp_h"), find("ramp_len")) else {
        return;
    };
    if moved != hi && moved != li {
        return;
    }
    let scale = v / tuning::DEFS[moved].default;
    let lo = [hi, li]
        .iter()
        .map(|&i| tuning::DEFS[i].min / tuning::DEFS[i].default)
        .fold(0.0, f32::max);
    let hi_scale = [hi, li]
        .iter()
        .map(|&i| tuning::DEFS[i].max / tuning::DEFS[i].default)
        .fold(f32::MAX, f32::min);
    let scale = scale.max(lo).min(hi_scale);
    for i in [hi, li] {
        let nv = tuning::DEFS[i].default * scale;
        if st.auto {
            tuning::set(i, nv);
            st.draft[i] = None;
        } else {
            st.draft[i] = (nv != tuning::value(i)).then_some(nv);
        }
    }
}

pub(super) fn row(ui: &mut egui::Ui, i: usize, draft: &mut Option<f32>, live: bool) -> Option<f32> {
    let d = &tuning::DEFS[i];
    let cur = tuning::value(i);
    let mut v = draft.unwrap_or(cur);
    let staged = draft.is_some();
    let step = step_for(d);
    let mut new = None;
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            if staged || tuning::changed(i) {
                ui.label(egui::RichText::new("•").color(if staged { STAGED } else { OK }));
            }
            let mut title = egui::RichText::new(d.label).strong();
            if d.rebuild {
                title = title.color(WARN);
            }
            ui.label(title);
            info(ui, tuning::help(d.name));
        });
        ui.horizontal(|ui| {
            if ui.small_button("R").clicked() {
                tuning::reset(i);
                if live {
                    new = Some(tuning::value(i));
                } else {
                    *draft = None;
                }
            }
            if ui.button("−").clicked() {
                new = Some(v - step);
            }
            if ui
                .add(egui::Slider::new(&mut v, d.min..=d.max).show_value(false))
                .changed()
            {
                new = Some(v);
            }
            if ui.button("+").clicked() {
                new = Some(v + step);
            }
            ui.monospace(format!("{v:.3}"));
        });
    });
    ui.add_space(4.0);
    if let Some(n) = new {
        let n = n.clamp(d.min, d.max);
        if live {
            return Some(n);
        }
        *draft = (n != cur).then_some(n);
    }
    None
}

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
