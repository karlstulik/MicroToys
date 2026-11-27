//! The main camera and the world meshes: static track parts, per-frame dynamic mesh, view fitting.

use super::Frame;
use crate::game::{Game, Mode, State};
use crate::gfx::{Color, GMesh, WHITE};
use crate::minimap::{minimap_image, MiniMap};
use crate::showroom::ShowCam;
use crate::track::{self, UI_H, UI_W};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::camera::{OrthographicProjection, Projection, ScalingMode, Viewport};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::PrimaryWindow;

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (
                fit_view.in_set(Frame::View),
                (sync_track, sync_barrier).chain().in_set(Frame::Track),
                (render_dynamic, sync_old_marks).in_set(Frame::Dynamic),
            ),
        );
    }
}

/// An unlit material; the whole scene is pre-shaded in the meshes.
pub fn unlit(tex: Option<Handle<Image>>, blend: bool, bias: f32, col: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: col.bevy(),
        base_color_texture: tex,
        unlit: true,
        cull_mode: None,
        double_sided: true,
        alpha_mode: if blend {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        },
        depth_bias: bias,
        ..default()
    }
}

#[derive(Resource)]
struct Dynamic {
    opaque: Handle<Mesh>,
    alpha: Handle<Mesh>,
}

/// The second split-screen camera (player 2's view).
#[derive(Component)]
pub struct SplitCam;

#[derive(Component)]
struct SplitDivider;

#[derive(Component)]
struct TrackPart;

/// The barrier mesh, which is redrawn in place as cars batter it.
#[derive(Component)]
struct BarrierPart;

/// Marks the cars-and-dust mesh entities; `alpha` is the see-through one.
#[derive(Component)]
struct DynamicPart {
    alpha: bool,
}

/// Redraw the barriers shortly after cars have dented them (batched, so a pile-up costs little).
fn sync_barrier(
    mut game: ResMut<Game>,
    time: Res<Time>,
    mut wait: Local<f32>,
    part: Query<&Mesh3d, With<BarrierPart>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    *wait -= time.delta_secs();
    if !game.track_dirty && game.track.barrier_dirty && *wait <= 0.0 {
        game.track.rebuild_barrier();
        *wait = 0.2;
        for m in &part {
            let _ = meshes.insert(m.0.id(), game.track.barrier.to_bevy());
        }
    }
}

/// The mesh of the tyre tracks from before the race.
#[derive(Component)]
struct OldMarksPart;

/// Redraw the pre-race tyre tracks when there are new ones, and shortly after cars have worn
/// them (batched like the barriers). Drawing thousands of them every frame is far too slow.
fn sync_old_marks(
    game: Res<Game>,
    time: Res<Time>,
    mut wait: Local<f32>,
    mut drawn: Local<Option<(u32, u32)>>,
    mut part: Query<(&Mesh3d, &mut Visibility), With<OldMarksPart>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scratch: Local<GMesh>,
) {
    *wait -= time.delta_secs();
    let now = game.fx.old_revision();
    let replaced = drawn.is_none_or(|d| d.0 != now.0);
    if !replaced && (*drawn == Some(now) || *wait > 0.0) {
        return;
    }
    *drawn = Some(now);
    *wait = 0.2;
    scratch.clear();
    game.fx.draw_old_marks(&mut scratch);
    for (m, mut vis) in &mut part {
        // As in `render_dynamic`, an empty mesh is hidden and not uploaded.
        if scratch.idx.is_empty() {
            *vis = Visibility::Hidden;
        } else {
            *vis = Visibility::Inherited;
            if let Some(mut mesh) = meshes.get_mut(&m.0) {
                scratch.write(&mut mesh);
            }
        }
    }
}

/// The scene is drawn in screen pixels with y flipped, so the camera sits at the window's top-left
/// corner and looks down -z. Depth comes from each vertex's z (see `track::depth_z`).
fn setup(
    mut commands: Commands,
    game: Res<Game>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(bevy::color::Color::BLACK),
            ..default()
        },
        Projection::Orthographic(OrthographicProjection {
            near: 0.0,
            far: 10.0,
            scaling_mode: ScalingMode::Fixed {
                width: UI_W,
                height: UI_H,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(UI_W / 2.0, -UI_H / 2.0, 5.0),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
    ));
    // Split screen: a second view of the same world, on the right half of the window (player 2).
    commands.spawn((
        SplitCam,
        Camera3d::default(),
        Camera {
            order: 1,
            is_active: false,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::Orthographic(OrthographicProjection {
            near: 0.0,
            far: 10.0,
            scaling_mode: ScalingMode::Fixed {
                width: UI_W / 2.0,
                height: UI_H,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(UI_W / 2.0, -UI_H / 2.0, 5.0),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
    ));
    // The UI has a camera of its own, so it always covers the whole window.
    commands.spawn((
        Camera2d,
        Camera {
            order: 2,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        IsDefaultUiCamera,
        Msaa::Off,
    ));
    // The line between the two split-screen views.
    commands.spawn((
        SplitDivider,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            width: Val::Px(4.0),
            margin: UiRect::left(Val::Px(-2.0)),
            top: Val::Px(0.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(bevy::color::Color::BLACK),
        Visibility::Hidden,
        GlobalZIndex(-1),
    ));

    // Cars, tracks and dust change every frame, so they live in two meshes that are rewritten.
    let (mut opaque, mut alpha) = (GMesh::default(), GMesh::default());
    game.build_dynamic(&mut opaque, &mut alpha);
    let (opaque, alpha) = (meshes.add(opaque.to_bevy()), meshes.add(alpha.to_bevy()));
    commands.spawn((
        Mesh3d(opaque.clone()),
        MeshMaterial3d(mats.add(unlit(None, false, 0.0, WHITE))),
        NoFrustumCulling,
        DynamicPart { alpha: false },
    ));
    commands.spawn((
        Mesh3d(alpha.clone()),
        MeshMaterial3d(mats.add(unlit(None, true, 0.0, WHITE))),
        NoFrustumCulling,
        DynamicPart { alpha: true },
    ));
    commands.insert_resource(Dynamic { opaque, alpha });
    // Hidden until `sync_old_marks` draws into it. The negative bias draws it before the other
    // see-through things, so fresh tracks and dust lie on top of the old tracks.
    commands.spawn((
        Mesh3d(meshes.add(GMesh::default().to_bevy())),
        MeshMaterial3d(mats.add(unlit(None, true, -4.0, WHITE))),
        NoFrustumCulling,
        Visibility::Hidden,
        OldMarksPart,
    ));
}

/// Upload the land, road, barriers and water whenever a new track was generated.
fn sync_track(
    mut commands: Commands,
    mut game: ResMut<Game>,
    old: Query<Entity, With<TrackPart>>,
    mut minimap: Query<&mut ImageNode, With<MiniMap>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    if !game.track_dirty {
        return;
    }
    game.track_dirty = false;
    for e in &old {
        commands.entity(e).despawn();
    }
    let t = &game.track;
    #[cfg(feature = "bench")]
    let bench = game.bench_preview;
    #[cfg(not(feature = "bench"))]
    let bench = false;
    if bench {
        // No minimap preview on the straight strip.
    } else {
        let mini = images.add(minimap_image(t));
        for mut node in &mut minimap {
            node.image = mini.clone();
        }
    }
    let bytes: Vec<u8> = t.map.iter().flatten().copied().collect();
    let (mw, mh) = t.map_size;
    let mut map_img = Image::new(
        Extent3d {
            width: mw,
            height: mh,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    map_img.sampler = if bench {
        ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            mag_filter: ImageFilterMode::Nearest,
            min_filter: ImageFilterMode::Nearest,
            mipmap_filter: ImageFilterMode::Nearest,
            ..default()
        })
    } else {
        ImageSampler::nearest()
    };
    let land_tex = images.add(map_img);

    let mut layers: Vec<(&GMesh, Option<Handle<Image>>, bool, f32)> = Vec::new();
    layers.push((&t.textured, Some(land_tex.clone()), false, 0.0));
    layers.push((&t.plain, None, false, 0.0));
    layers.push((&t.water, None, true, 1.0));

    // Bevy warns about (and skips) meshes without vertices, so empty barriers are not uploaded.
    if !t.barrier.idx.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(t.barrier.to_bevy())),
            MeshMaterial3d(mats.add(unlit(None, false, 0.0, WHITE))),
            NoFrustumCulling,
            TrackPart,
            BarrierPart,
        ));
    }
    for (mesh, tex, blend, bias) in layers {
        if mesh.idx.is_empty() {
            continue; // e.g. no water on this map
        }
        commands.spawn((
            Mesh3d(meshes.add(mesh.to_bevy())),
            MeshMaterial3d(mats.add(unlit(tex, blend, bias, WHITE))),
            NoFrustumCulling,
            TrackPart,
        ));
    }
}

/// What `fit_view` changes on a camera.
type SplitCamData = (
    &'static mut Projection,
    &'static mut Transform,
    &'static mut Camera,
);

/// Camera zoom (1 = whole map) of the demo race behind the title screen and menu.
const DEMO_ZOOM: f32 = 2.0;

/// The main game camera, as opposed to the car showcase camera.
type GameCamera = (With<Camera3d>, Without<ShowCam>, Without<SplitCam>);

/// The scene is centred and zoomed so the whole circuit area is always visible; a window with a
/// different shape shows extra land around it (up to the edge of the land, past which the view
/// zooms in instead so no empty border ever shows). The UI is scaled to match.
fn fit_view(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut proj: Query<(&mut Projection, &mut Transform, &mut Camera), GameCamera>,
    mut cam2: Query<SplitCamData, (With<SplitCam>, Without<ShowCam>)>,
    mut divider: Query<&mut Visibility, With<SplitDivider>>,
    mut ui_scale: ResMut<UiScale>,
    mut game: ResMut<Game>,
    time: Res<Time>,
) {
    let (Ok(w), Ok((mut proj, mut tf, mut cam_a))) = (windows.single(), proj.single_mut()) else {
        return;
    };
    if w.width() < 1.0 || w.height() < 1.0 {
        return;
    }
    // Split screen: two follow cameras, each on half of the window.
    let split = game.mode == Mode::Split
        && game.menu.is_none()
        && game.cars.len() > 1
        && matches!(game.state, State::Race | State::Countdown(_));
    for mut v in &mut divider {
        *v = if split {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    let (pw, ph) = (w.physical_width(), w.physical_height());
    if split {
        let Ok((mut proj_b, mut tf_b, mut cam_b)) = cam2.single_mut() else {
            return;
        };
        let half = pw / 2;
        // Player 1 (arrows) plays on the right half, player 2 (WASD) on the left.
        cam_a.viewport = Some(Viewport {
            physical_position: UVec2::new(half, 0),
            physical_size: UVec2::new(pw - half, ph),
            ..default()
        });
        cam_b.viewport = Some(Viewport {
            physical_position: UVec2::ZERO,
            physical_size: UVec2::new(half, ph),
            ..default()
        });
        cam_b.is_active = true;
        // Each view shows less of the map than a full-screen one, so it is zoomed out a little.
        game.view_zoom +=
            (game.zoom * 0.75 - game.view_zoom) * (1.0 - (-5.0 * time.delta_secs()).exp());
        let ease = 1.0 - (-5.0 * time.delta_secs()).exp();
        game.view_zoom2 += (game.zoom2 * 0.75 - game.view_zoom2) * ease;
        let aspect = half as f32 / ph as f32;
        let (vh, vh2) = (
            UI_H / game.view_zoom.max(1.0),
            UI_H / game.view_zoom2.max(1.0),
        );
        let (vw, vw2) = (vh * aspect, vh2 * aspect);
        let (land_w, land_h) = (track::LAND_VIEW_W, track::LAND_VIEW_H);
        let home = Vec2::new(UI_W / 2.0, UI_H / 2.0);
        let follow = 1.0 - (-8.0 * time.delta_secs()).exp();
        let targets = [
            track::project3(game.cars[0].pos, game.cars[0].z),
            track::project3(game.cars[1].pos, game.cars[1].z),
        ];
        let (c0, c1) = (game.cam, game.cam2);
        game.cam = c0 + (targets[0] - c0) * follow;
        game.cam2 = c1 + (targets[1] - c1) * follow;
        for (cam, tf, proj, vw, vh) in [
            (game.cam, &mut *tf, &mut *proj, vw, vh),
            (game.cam2, &mut *tf_b, &mut *proj_b, vw2, vh2),
        ] {
            let (mx, my) = (
                ((land_w - vw) / 2.0).max(0.0),
                ((land_h - vh) / 2.0).max(0.0),
            );
            tf.translation.x = cam.x.clamp(home.x - mx, home.x + mx);
            tf.translation.y = -cam.y.clamp(home.y - my, home.y + my);
            if let Projection::Orthographic(o) = proj {
                o.scaling_mode = ScalingMode::Fixed {
                    width: vw,
                    height: vh,
                };
            }
        }
        ui_scale.0 = (w.width() / UI_W).min(w.height() / UI_H);
        return;
    }
    if cam_a.viewport.is_some() {
        cam_a.viewport = None;
    }
    if let Ok((_, _, mut cam_b)) = cam2.single_mut() {
        if cam_b.is_active {
            cam_b.is_active = false;
        }
    }
    #[cfg(feature = "bench")]
    if game.bench_preview {
        let z = crate::bench::BENCH_VIEW_ZOOM;
        game.zoom = z;
        game.view_zoom = z;
        let vw = w.width() / z;
        let vh = w.height() / z;
        let follow = 1.0 - (-10.0 * time.delta_secs()).exp();
        let target = game
            .cars
            .first()
            .map_or(Vec2::new(UI_W / 2.0, crate::bench::BENCH_LANE_Y), |c| {
                track::project3(c.pos, c.z)
            });
        game.cam = game.cam + (target - game.cam) * follow;
        tf.translation.x = game.cam.x;
        tf.translation.y = -game.cam.y;
        if let Projection::Orthographic(o) = &mut *proj {
            o.scaling_mode = ScalingMode::Fixed {
                width: vw,
                height: vh,
            };
        }
        ui_scale.0 = 1.0;
        return;
    }
    let a = w.width() / w.height();
    let (mut vw, mut vh) = ((UI_H * a).max(UI_W), (UI_W / a).max(UI_H));
    // Extent of the drawn land around the screen centre, in screen pixels.
    let (land_w, land_h) = (track::LAND_VIEW_W, track::LAND_VIEW_H);
    let k = (vw / land_w).max(vh / land_h).max(1.0);
    vw /= k;
    vh /= k;
    // Zoom in on the player's car in a race; the view pans after it, staying inside the base view.
    // The demo race behind the title screen and menu follows its car at a fixed `DEMO_ZOOM`;
    // any other screen shows the whole map.
    let on_track = matches!(game.state, State::Race | State::Countdown(_));
    let demo = game.menu.is_some() && on_track;
    let racing = game.menu.is_none() && on_track;
    #[cfg(feature = "bench")]
    let bench = game.bench_preview;
    #[cfg(not(feature = "bench"))]
    let bench = false;
    // On a tall (portrait) window the base view fits the map's width, which shows the whole map
    // far too small; while racing, zoom in until the view is as tall as the map, then follow the car.
    let portrait = a < 1.0;
    let fit = if bench {
        1.0
    } else if portrait {
        (vh / UI_H).max(1.0)
    } else {
        1.0
    };
    let want = if (bench || game.zoom_out_only) && racing {
        1.0
    } else if racing {
        game.zoom * fit
    } else if demo && !game.zoom_out_only {
        DEMO_ZOOM * fit
    } else {
        1.0
    };
    if (bench || game.zoom_out_only) && racing {
        game.view_zoom = 1.0;
    } else {
        game.view_zoom += (want - game.view_zoom) * (1.0 - (-5.0 * time.delta_secs()).exp());
    }
    let zoom = game.view_zoom.max(1.0);
    let home = Vec2::new(UI_W / 2.0, UI_H / 2.0);
    // Follow while zooming in or out too, so the car never slides out of frame mid-glide.
    // On a tall (portrait) window the view always follows the car, even fully zoomed out.
    let target = if (racing || demo) && (bench || zoom > 1.01 || portrait) {
        game.cars
            .first()
            .map_or(home, |c| track::project3(c.pos, c.z))
    } else {
        home
    };
    let follow = 1.0 - (-8.0 * time.delta_secs()).exp();
    let cam = game.cam;
    game.cam = cam + (target - cam) * follow;
    let (bw, bh) = (vw, vh);
    vw /= zoom;
    vh /= zoom;
    // Normally the view stays inside the base view. The zoomed demo, and a race on a portrait
    // window, may pan out to the edge of the drawn land, so the camera can stay with the car all
    // the way round the circuit.
    let (lim_w, lim_h) = if (demo && !game.zoom_out_only) || (portrait && racing) {
        (land_w, land_h)
    } else {
        (bw, bh)
    };
    let (mx, my) = (((lim_w - vw) / 2.0).max(0.0), ((lim_h - vh) / 2.0).max(0.0));
    let c = Vec2::new(
        game.cam.x.clamp(home.x - mx, home.x + mx),
        game.cam.y.clamp(home.y - my, home.y + my),
    );
    tf.translation.x = c.x;
    tf.translation.y = -c.y;
    if let Projection::Orthographic(o) = &mut *proj {
        o.scaling_mode = ScalingMode::Fixed {
            width: vw,
            height: vh,
        };
    }
    ui_scale.0 = (w.width() / UI_W).min(w.height() / UI_H);
}

fn render_dynamic(
    game: Res<Game>,
    dynamic: Res<Dynamic>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut parts: Query<(&DynamicPart, &mut Visibility)>,
    mut scratch: Local<(GMesh, GMesh)>,
) {
    let (opaque, alpha) = &mut *scratch;
    game.build_dynamic(opaque, alpha);
    // Bevy warns about every upload of a mesh without vertices, and this runs each frame, so an
    // empty part (say no transparent sprites this frame) is hidden and not written.
    for (part, mut vis) in &mut parts {
        let empty = if part.alpha {
            alpha.idx.is_empty()
        } else {
            opaque.idx.is_empty()
        };
        *vis = if empty {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if !opaque.idx.is_empty() {
        if let Some(mut m) = meshes.get_mut(&dynamic.opaque) {
            opaque.write(&mut m);
        }
    }
    if !alpha.idx.is_empty() {
        if let Some(mut m) = meshes.get_mut(&dynamic.alpha) {
            alpha.write(&mut m);
        }
    }
}
