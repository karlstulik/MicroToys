// Mesh/geometry helpers take many scalar parameters and the terrain grid is indexed by (x, y),
// so these two style lints would only make the code harder to read.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

mod car;
mod career;
mod fx;
mod game;
mod gfx;
mod input;
mod minimap;
mod sfx;
mod showroom;
mod track;
mod ui;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{OrthographicProjection, Projection, RenderTarget, ScalingMode};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::{MonitorSelection, PrimaryWindow, VideoModeSelection, WindowMode};
use car::*;
use career::Career;
use game::{Game, Page, State};
use gfx::{rng as rand, Color, GMesh, WHITE};
use minimap::{
    minimap, minimap_image, triangle_image, MiniDot, MiniMap, MINI_HI, MINI_LO, MINI_SCALE,
};
use showroom::{showroom, ShowCam, Showroom, SHOW_POS, SHOW_TEX, SHOW_VIEW};
use track::{LAND_H, LAND_W, SCREEN_H, SCREEN_W};
use ui::{hud, icon_image, Icons, FLASH_TIME};

// ---------------------------------------------------------------- Bevy glue

/// Sets the window (title bar / taskbar) icon once the OS window exists.
fn set_window_icon(mut done: Local<bool>) {
    if *done {
        return;
    }
    bevy::winit::WINIT_WINDOWS.with_borrow(|ww| {
        for w in ww.windows.values() {
            let rgba = include_bytes!("../icon/window.rgba").to_vec();
            if let Ok(icon) = winit::window::Icon::from_rgba(rgba, 64, 64) {
                w.set_window_icon(Some(icon));
            }
            *done = true;
        }
    });
}

/// The scene is drawn in screen pixels with y flipped, so the camera sits at the window's top-left
/// corner and looks down -z. Depth comes from each vertex's z (see `track::depth_z`).
fn setup(
    mut commands: Commands,
    game: Res<Game>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    audio: ResMut<Assets<AudioSource>>,
) {
    let triangle = images.add(triangle_image());
    sfx::setup(commands.reborrow(), audio, game.cars.len());
    commands.insert_resource(Icons(
        [0, 1, 2, 3, 4, 5, 6, 7].map(|k| images.add(icon_image(k))),
    ));
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(bevy::color::Color::BLACK),
            ..default()
        },
        IsDefaultUiCamera,
        Projection::Orthographic(OrthographicProjection {
            near: 0.0,
            far: 10.0,
            scaling_mode: ScalingMode::Fixed {
                width: SCREEN_W,
                height: SCREEN_H,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(SCREEN_W / 2.0, -SCREEN_H / 2.0, 5.0),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
    ));

    // Cars, tracks and dust change every frame, so they live in two meshes that are rewritten.
    let (mut opaque, mut alpha) = (GMesh::default(), GMesh::default());
    game.build_dynamic(&mut opaque, &mut alpha);
    let (opaque, alpha) = (meshes.add(opaque.to_bevy()), meshes.add(alpha.to_bevy()));
    commands.spawn((
        Mesh3d(opaque.clone()),
        MeshMaterial3d(mats.add(unlit(None, false, 0.0, WHITE))),
        NoFrustumCulling,
    ));
    commands.spawn((
        Mesh3d(alpha.clone()),
        MeshMaterial3d(mats.add(unlit(None, true, 0.0, WHITE))),
        NoFrustumCulling,
    ));
    commands.insert_resource(Dynamic { opaque, alpha });

    // The shop's showroom: a second camera draws a copy of the player's car on a turntable into
    // an image that the shop screen shows. It only sees render layer 1, where that car lives.
    let image = images.add(Image::new_target_texture(
        SHOW_TEX.0,
        SHOW_TEX.1,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let s = track::project3(SHOW_POS, 0.0);
    commands.spawn((
        ShowCam,
        Camera3d::default(),
        Camera {
            order: -1,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::new(0.06, 0.07, 0.10, 1.0).bevy()),
            ..default()
        },
        RenderTarget::from(image.clone()),
        Projection::Orthographic(OrthographicProjection {
            near: 0.0,
            far: 10.0,
            scaling_mode: ScalingMode::Fixed {
                width: SHOW_VIEW.0,
                height: SHOW_VIEW.1,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(s.x, -s.y + SHOW_VIEW.1 * 0.2, 5.0),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        RenderLayers::layer(1),
    ));
    let (show_opaque, show_alpha) = (
        meshes.add(GMesh::default().to_bevy()),
        meshes.add(GMesh::default().to_bevy()),
    );
    commands.spawn((
        Mesh3d(show_opaque.clone()),
        MeshMaterial3d(mats.add(unlit(None, false, 0.0, WHITE))),
        NoFrustumCulling,
        RenderLayers::layer(1),
    ));
    commands.spawn((
        Mesh3d(show_alpha.clone()),
        MeshMaterial3d(mats.add(unlit(None, true, 0.0, WHITE))),
        NoFrustumCulling,
        RenderLayers::layer(1),
    ));
    commands.insert_resource(Showroom {
        image,
        opaque: show_opaque,
        alpha: show_alpha,
    });

    // The aerial map in the bottom-left corner; its picture is filled in by `sync_track`.
    let size = (MINI_HI - MINI_LO) * MINI_SCALE;
    commands
        .spawn((
            MiniMap,
            ImageNode::default(),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(10.0),
                bottom: Val::Px(10.0),
                width: Val::Px(size.x),
                height: Val::Px(size.y),
                ..default()
            },
            Visibility::Hidden,
        ))
        .with_children(|p| {
            // Spawned last-to-first so the player's marker (car 0) sits on top.
            for i in (0..game.cars.len()).rev() {
                p.spawn((
                    MiniDot(i),
                    ImageNode::new(triangle.clone()),
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    UiTransform::default(),
                ));
            }
        });
}

/// Queued one-shots and the per-car engine loops.
fn play_sfx(
    mut commands: Commands,
    mut game: ResMut<Game>,
    sounds: Res<sfx::Sounds>,
    mut engines: Query<(&sfx::Engine, &mut AudioSink), Without<sfx::Puddle>>,
    mut puddles: Query<(&sfx::Puddle, &mut AudioSink), Without<sfx::Engine>>,
) {
    // Quiet behind the menu; silent in the shop and results screens.
    let master = if game.menu.is_some() { 0.4 } else { 1.0 };
    let racing = matches!(game.state, State::Countdown(_) | State::Race) && !game.paused;
    let events = std::mem::take(&mut game.sfx);
    if racing {
        sfx::play(&mut commands, &sounds, events, master);
    }
    for (e, mut sink) in &mut engines {
        let Some(car) = game.cars.get(e.0) else {
            continue;
        };
        let revving = matches!(game.state, State::Countdown(_));
        let (frac, loud) = if !racing || car.place.is_some() && car.speed < 1.0 {
            (0.0, 0.0)
        } else if revving {
            (if e.0 == 0 { 0.15 } else { 0.1 }, 0.5)
        } else {
            (car.speed / car.top_speed(), 1.0)
        };
        let base = if car.is_player && game.menu.is_none() {
            0.35
        } else {
            0.12
        };
        let near = if car.is_player {
            1.0
        } else {
            game.loudness(car.pos)
        };
        sfx::set_engine(&mut sink, frac, base * loud * master * near);
    }
    for (e, mut sink) in &mut puddles {
        let Some(car) = game.cars.get(e.0) else {
            continue;
        };
        let wet = racing && !car.air && game.track.in_puddle(car.pos);
        let frac = car.speed / car.top_speed();
        let loud = if wet {
            (frac * 0.5).min(0.45)
                * if e.0 == 0 {
                    1.0
                } else {
                    0.5 * game.loudness(car.pos)
                }
                * master
        } else {
            0.0
        };
        sfx::set_splash(&mut sink, frac, loud);
    }
}

fn unlit(tex: Option<Handle<Image>>, blend: bool, bias: f32, col: Color) -> StandardMaterial {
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

#[derive(Component)]
struct TrackPart;

fn game_update(
    mut game: ResMut<Game>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut merged: Local<input::Merged>,
    mut exit: MessageWriter<AppExit>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if game.display_dirty {
        game.display_dirty = false;
        for mut w in &mut windows {
            w.mode = match game.display {
                1 => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                2 => WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current),
                _ => WindowMode::Windowed,
            };
        }
    }
    // Cursor in game pixels (the UI is scaled by min(w/SCREEN_W, h/SCREEN_H) from the top-left).
    let cursor = windows.iter().next().and_then(|w| {
        let scale = (w.width() / SCREEN_W).min(w.height() / SCREEN_H).max(0.01);
        let off_x = (w.width() / scale - SCREEN_W) / 2.0;
        w.cursor_position()
            .map(|p| p / scale - Vec2::new(off_x, 0.0))
    });
    game.mouse_moved = cursor.is_some() && cursor != game.mouse;
    game.mouse = cursor;
    game.click = mouse.just_pressed(MouseButton::Left);
    // Gamepads drive the car while racing and navigate everywhere else.
    let racing = game.menu.is_none()
        && !game.paused
        && matches!(game.state, State::Race | State::Countdown(_));
    merged.update(&keys, pads.iter(), racing);
    if game.update(time.delta_secs().min(0.05), &merged.keys) {
        exit.write(AppExit::Success);
    }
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
    let mini = images.add(minimap_image(t));
    for mut node in &mut minimap {
        node.image = mini.clone();
    }
    let bytes: Vec<u8> = t.map.iter().flatten().copied().collect();
    let mut map = Image::new(
        Extent3d {
            width: LAND_W as u32,
            height: LAND_H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    map.sampler = ImageSampler::nearest();
    let map = images.add(map);

    let parts = [
        (&t.textured, Some(map), false, 0.0),
        (&t.plain, None, false, 0.0),
        (&t.water, None, true, 1.0),
    ];
    for (mesh, tex, blend, bias) in parts {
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

/// The scene is centred and zoomed so the whole circuit area is always visible; a window with a
/// different shape shows extra land around it (up to the edge of the land, past which the view
/// zooms in instead so no empty border ever shows). The UI is scaled to match.
/// The main game camera, as opposed to the car showcase camera.
type GameCamera = (With<Camera3d>, Without<ShowCam>);

fn fit_view(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut proj: Query<(&mut Projection, &mut Transform), GameCamera>,
    mut ui_scale: ResMut<UiScale>,
    mut game: ResMut<Game>,
    time: Res<Time>,
) {
    let (Ok(w), Ok((mut proj, mut tf))) = (windows.single(), proj.single_mut()) else {
        return;
    };
    if w.width() < 1.0 || w.height() < 1.0 {
        return;
    }
    let a = w.width() / w.height();
    let (mut vw, mut vh) = ((SCREEN_H * a).max(SCREEN_W), (SCREEN_W / a).max(SCREEN_H));
    // Extent of the drawn land around the screen centre, in screen pixels.
    let (land_w, land_h) = (track::LAND_VIEW_W, track::LAND_VIEW_H);
    let k = (vw / land_w).max(vh / land_h).max(1.0);
    vw /= k;
    vh /= k;
    // Zoom in on the player's car (race only); the view pans after it, staying inside the base view.
    let racing = game.menu.is_none() && matches!(game.state, State::Race | State::Countdown(_));
    let zoom = if racing { game.zoom } else { 1.0 };
    let home = Vec2::new(SCREEN_W / 2.0, SCREEN_H / 2.0);
    let target = if racing && zoom > 1.0 {
        track::project3(game.cars[0].pos, game.cars[0].z)
    } else {
        home
    };
    let follow = 1.0 - (-8.0 * time.delta_secs()).exp();
    let cam = game.cam;
    game.cam = cam + (target - cam) * follow;
    let (bw, bh) = (vw, vh);
    vw /= zoom;
    vh /= zoom;
    let (mx, my) = ((bw - vw) / 2.0, (bh - vh) / 2.0);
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
    ui_scale.0 = (w.width() / SCREEN_W).min(w.height() / SCREEN_H);
}

fn render_dynamic(
    game: Res<Game>,
    dynamic: Res<Dynamic>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scratch: Local<(GMesh, GMesh)>,
) {
    let (opaque, alpha) = &mut *scratch;
    game.build_dynamic(opaque, alpha);
    if let Some(mut m) = meshes.get_mut(&dynamic.opaque) {
        opaque.write(&mut m);
    }
    if let Some(mut m) = meshes.get_mut(&dynamic.alpha) {
        alpha.write(&mut m);
    }
}

/// Debug helper: save a screenshot after a number of frames and quit.
#[derive(Resource)]
struct Shot {
    path: String,
    frame: u32,
}

fn shot(mut commands: Commands, cfg: Option<Res<Shot>>, mut frame: Local<u32>) {
    let Some(cfg) = cfg else { return };
    *frame += 1;
    if *frame == cfg.frame {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(cfg.path.clone()));
    }
    if *frame == cfg.frame + 30 {
        std::process::exit(0);
    }
}

/// Debug start-ups: MICROTOYS_START=career|menu|help|shop|race|results|cupresults jumps straight to
/// that screen, MICROTOYS_BUY=i replays the purchase animation in the shop, and MICROTOYS_LEVEL=n
/// gives the player's car every upgrade at level n.
fn apply_debug_start(game: &mut Game) {
    // Debug: MICROTOYS_START=career jumps straight into a new career (cup screen).
    match env("MICROTOYS_START").as_deref() {
        Some("career") => game.new_career(),
        Some("help") => {
            game.menu_open = true;
            game.page = Page::Help;
        }
        Some("menu") => {
            game.menu_open = true;
            game.page = Page::Career;
            game.save_exists = Career::exists();
            game.save_info = game.save_summary();
        }
        Some("shop") => {
            game.new_career();
            game.career.active = Some(0);
            game.money = 5000;
            game.state = State::Shop;
            // MICROTOYS_BUY=i shows the purchase animation for upgrade i.
            if let Some(i) = env("MICROTOYS_BUY")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&i| i < UPGRADE_COUNT)
            {
                game.upgrades.add(i);
                game.shop_last = i;
                game.shop_flash = FLASH_TIME;
            }
        }
        Some("race") => {
            game.new_career();
            game.career.active = Some(0);
            game.start_race();
        }
        Some("results") | Some("cupresults") => {
            game.new_career();
            game.career.active = Some(0);
            game.career.race = 1;
            game.career.points = [16, 12, 6, 3];
            game.cars[0].place = Some(2);
            game.last_prize = 600;
            game.state = State::Results;
            if env("MICROTOYS_START").as_deref() == Some("cupresults") {
                game.career.race = 3;
                game.finish_cup();
            }
        }
        _ => {}
    }
    // Debug: MICROTOYS_DIRT=0..1 covers the player's car in mud.
    if let Some(d) = env("MICROTOYS_DIRT").and_then(|s| s.parse::<f32>().ok()) {
        for car in game.cars.iter_mut() {
            car.dirt = d.clamp(0.0, 1.0);
        }
    }
    // Debug: MICROTOYS_LEVEL=n gives the player's car every upgrade at level n (to see the visuals).
    if let Some(n) = env("MICROTOYS_LEVEL").and_then(|s| s.parse::<u32>().ok()) {
        game.upgrades = Upgrades::from_array([n.min(MAX_LEVEL); UPGRADE_COUNT]);
    }
    // Debug: MICROTOYS_UPGRADES=a,b,c,... sets individual levels in shop order (accel, top speed,
    // tires, nitro, suspension, armor, boost, traction); missing or invalid entries are left alone.
    if let Some(list) = env("MICROTOYS_UPGRADES") {
        let mut a = game.upgrades.to_array();
        for (slot, s) in a.iter_mut().zip(list.split(',')) {
            if let Ok(n) = s.trim().parse::<u32>() {
                *slot = n.min(MAX_LEVEL);
            }
        }
        game.upgrades = Upgrades::from_array(a);
    }
    if env("MICROTOYS_LEVEL").is_some() || env("MICROTOYS_UPGRADES").is_some() {
        if let Some(car) = game.cars.first_mut() {
            car.upgrades = game.upgrades;
        }
    }
}

/// An environment variable, if set and valid Unicode.
fn env(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

fn main() {
    // Debug helpers: MICROTOYS_SEED fixes the random map, MICROTOYS_SHOT=<file.png> saves a
    // screenshot after MICROTOYS_FRAMES frames (default 60) and quits.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    rand::srand(
        env("MICROTOYS_SEED")
            .and_then(|s| s.parse().ok())
            .unwrap_or(now),
    );

    let mut game = Game::new();
    apply_debug_start(&mut game);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "MicroToys".into(),
                resolution: env("MICROTOYS_RES")
                    .and_then(|r| {
                        let (w, h) = r.split_once('x')?;
                        Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
                    })
                    .unwrap_or((1024, 896))
                    .into(),
                ..default()
            }),
            ..default()
        }),
    )
    .insert_resource(game)
    .add_systems(Startup, setup)
    .add_systems(
        Update,
        (
            set_window_icon,
            game_update,
            fit_view,
            sync_track,
            render_dynamic,
            showroom,
            hud,
            minimap,
            play_sfx,
            shot,
        )
            .chain(),
    );
    if let Some(path) = env("MICROTOYS_SHOT") {
        app.insert_resource(Shot {
            path,
            frame: env("MICROTOYS_FRAMES")
                .and_then(|s| s.parse().ok())
                .unwrap_or(60),
        });
    }
    app.run();
}
