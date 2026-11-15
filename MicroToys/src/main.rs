mod car;
mod fx;
mod gfx;
mod track;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::camera::{OrthographicProjection, Projection, ScalingMode};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::{MonitorSelection, PrimaryWindow, VideoModeSelection, WindowMode};
use car::*;
use gfx::{rng as rand, Color, GMesh, BLUE, GREEN, LIGHTGRAY, RED, WHITE, YELLOW};
use track::{Track, LAND_H, LAND_ORIGIN, LAND_W, SCREEN_H, SCREEN_W};

const PRIZES: [u32; 4] = [1000, 600, 300, 100];
const RIVALS: [(&str, Color); 3] = [("Madman", RED), ("Hurricane", BLUE), ("Jammin'", YELLOW)];

#[derive(Clone, Copy)]
enum State {
    Countdown(f32),
    Race,
    Results,
    Shop,
}

#[derive(Resource)]
struct Game {
    track: Track,
    cars: Vec<Car>, // cars[0] is the player
    state: State,
    upgrades: Upgrades,
    money: u32,
    race_no: u32,
    next_place: usize,
    last_prize: u32,
    fx: fx::Fx,
    /// The track was replaced and its meshes need uploading.
    track_dirty: bool,
    /// `Some(selected item)` while the intro menu is up; a demo race of AI cars runs behind it.
    menu: Option<usize>,
    /// The menu items only appear once a key has been pressed on the title screen.
    menu_open: bool,
    /// The Options sub-menu is showing instead of the main menu.
    options: bool,
    /// Chosen display mode (index into DISPLAY_MODES), applied to the window by `game_update`.
    display: usize,
    display_dirty: bool,
}

const MENU_ITEMS: [&str; 3] = ["New Game", "Options", "Quit"];
const DISPLAY_MODES: [&str; 3] = ["Windowed", "Borderless Fullscreen", "Exclusive Fullscreen"];

impl Game {
    /// Number of entries in the menu currently showing (the options list ends with "Back").
    fn menu_len(&self) -> usize {
        if self.options { DISPLAY_MODES.len() + 1 } else { MENU_ITEMS.len() }
    }
}

/// What to show on top of the scene.
enum Hud {
    Dim(f32),
    /// Text centred across the window with its baseline at `y`.
    CenterAt { s: String, y: f32, size: f32, col: Color },
    /// Text with its baseline at (x, y), like a classic 2D draw call.
    Text { s: String, x: f32, y: f32, size: f32, col: Color },
    /// Text centred across the window at a fixed height.
    Center { s: String, size: f32 },
}

impl Game {
    fn new() -> Self {
        let mut g = Game {
            track: Track::generate(),
            cars: vec![],
            state: State::Shop,
            upgrades: Upgrades::default(),
            money: 0,
            race_no: 0,
            next_place: 1,
            last_prize: 0,
            fx: fx::Fx::new(),
            track_dirty: true,
            menu: Some(0),
            menu_open: false,
            options: false,
            display: 0,
            display_dirty: false,
        };
        g.start_race();
        g
    }

    /// Back to the intro menu, with a fresh demo race running behind it.
    fn open_menu(&mut self) {
        self.menu = Some(0);
        self.menu_open = true;
        self.options = false;
        self.start_race();
    }

    fn new_game(&mut self) {
        self.menu = None;
        self.upgrades = Upgrades::default();
        self.money = 0;
        self.race_no = 0;
        self.last_prize = 0;
        self.start_race();
    }

    /// Menu input plus the demo race. Returns true when the player chose Quit.
    fn update_menu(&mut self, sel: usize, dt: f32, keys: &ButtonInput<KeyCode>) -> bool {
        let n = self.menu_len();
        let mut sel = sel;
        let mut chosen = false;
        if !self.menu_open {
            // Title screen: any key reveals the menu.
            self.menu_open = keys.get_just_pressed().next().is_some();
        } else {
            if keys.just_pressed(KeyCode::ArrowDown) {
                sel = (sel + 1) % n;
            }
            if keys.just_pressed(KeyCode::ArrowUp) {
                sel = (sel + n - 1) % n;
            }
            chosen = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
            if self.options && keys.just_pressed(KeyCode::Escape) {
                self.options = false;
                sel = 1;
            }
        }
        self.menu = Some(sel);
        if chosen {
            if self.options {
                if sel < DISPLAY_MODES.len() {
                    self.display = sel;
                    self.display_dirty = true;
                } else {
                    self.options = false;
                    self.menu = Some(1);
                }
            } else {
                match sel {
                    0 => self.new_game(),
                    1 => {
                        self.options = true;
                        self.menu = Some(self.display);
                    }
                    _ => return true,
                }
            }
            return false;
        }
        match self.state {
            State::Countdown(t) => {
                let t = t - dt;
                self.state = if t <= 0.0 { State::Race } else { State::Countdown(t) };
            }
            _ => self.update_race(dt, &ButtonInput::default()),
        }
        false
    }

    fn start_race(&mut self) {
        self.track = Track::generate(); // a new random map every race
        self.track_dirty = true;
        let p0 = self.track.points[0];
        let dir = (self.track.points[1] - p0).normalize();
        let nrm = Vec2::new(-dir.y, dir.x);
        let angle = dir.y.atan2(dir.x);
        let slot = |i: usize| p0 - dir * (20.0 + 28.0 * (i / 2) as f32) + nrm * if i.is_multiple_of(2) { -16.0 } else { 16.0 };

        self.cars.clear();
        self.fx.clear();
        self.cars.push(Car::new(slot(3), angle, GREEN, true, self.upgrades));
        for (i, (_, color)) in RIVALS.iter().enumerate() {
            // Rivals get a little stronger each race.
            let lvl = (self.race_no / 2 + i as u32) % 3;
            let up = Upgrades { accel: lvl, top_speed: lvl, tires: lvl, nitro: 0 };
            let mut rival = Car::new(slot(i), angle, *color, false, up);
            rival.kind = (i + 1) % car::KINDS;
            self.cars.push(rival);
        }
        self.next_place = 1;
        self.state = State::Countdown(3.0);
    }

    /// Returns true when the game should quit.
    fn update(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) -> bool {
        if let Some(sel) = self.menu {
            return self.update_menu(sel, dt, keys);
        }
        if keys.just_pressed(KeyCode::Escape) {
            self.open_menu();
            return false;
        }
        match self.state {
            State::Countdown(t) => {
                let t = t - dt;
                self.state = if t <= 0.0 { State::Race } else { State::Countdown(t) };
            }
            State::Race => self.update_race(dt, keys),
            State::Results => {
                if keys.just_pressed(KeyCode::Enter) {
                    self.state = State::Shop;
                }
            }
            State::Shop => {
                let costs = [self.cost(self.upgrades.accel), self.cost(self.upgrades.top_speed), self.cost(self.upgrades.tires), self.cost(self.upgrades.nitro)];
                let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
                for (i, key) in digits.iter().enumerate() {
                    if keys.just_pressed(*key) && self.money >= costs[i] {
                        let slot = match i {
                            0 => &mut self.upgrades.accel,
                            1 => &mut self.upgrades.top_speed,
                            2 => &mut self.upgrades.tires,
                            _ => &mut self.upgrades.nitro,
                        };
                        if *slot < MAX_LEVEL {
                            *slot += 1;
                            self.money -= costs[i];
                        }
                    }
                }
                if keys.just_pressed(KeyCode::Enter) {
                    self.race_no += 1;
                    self.start_race();
                }
            }
        }
        false
    }

    fn cost(&self, level: u32) -> u32 {
        200 * (level + 1)
    }

    fn update_race(&mut self, dt: f32, keys: &ButtonInput<KeyCode>) {
        let throttle = if keys.pressed(KeyCode::ArrowUp) { 1.0 } else { 0.0 };
        let steer = keys.pressed(KeyCode::ArrowRight) as i32 as f32 - keys.pressed(KeyCode::ArrowLeft) as i32 as f32;
        if keys.just_pressed(KeyCode::Space) {
            self.cars[0].use_nitro();
        }
        let demo = self.menu.is_some();

        for i in 0..self.cars.len() {
            let auto = self.cars[i].is_player && (demo || std::env::var("MICROTOYS_AUTO").is_ok()); // menu demo / debug autopilot
            let (t, s) = if self.cars[i].is_player && !auto { (throttle, steer) } else { self.cars[i].ai_controls(&self.track) };
            if self.cars[i].place.is_some() {
                // Finished: roll to a stop.
                self.cars[i].update(dt, 0.0, 0.0, &self.track);
            } else {
                self.cars[i].update(dt, t, s, &self.track);
                if (i != 0 || demo) && self.cars[i].nitro_charges > 0 && rand::gen_range(0.0, 1.0) < 0.004 {
                    self.cars[i].use_nitro();
                }
                if self.cars[i].lap >= LAPS {
                    self.cars[i].place = Some(self.next_place);
                    self.next_place += 1;
                }
            }
        }
        for (at, strength) in collide(&mut self.cars) {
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
        if let Some(place) = self.cars[0].place {
            // End once the player has finished; award cash by finish order.
            self.last_prize = PRIZES[(place - 1).min(PRIZES.len() - 1)];
            self.money += self.last_prize;
            self.state = State::Results;
        }
    }

    fn standings(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.cars.len()).collect();
        order.sort_by(|&a, &b| {
            let key = |i: usize| match self.cars[i].place {
                Some(p) => 1000.0 - p as f32,
                None => self.cars[i].progress(&self.track),
            };
            key(b).partial_cmp(&key(a)).unwrap()
        });
        order
    }

    /// What to show on top of the scene this frame.
    fn hud(&self) -> Vec<Hud> {
        let mut out = vec![];
        if let Some(sel) = self.menu {
            if !self.menu_open {
                return out; // just the race until a key is pressed
            }
            out.push(Hud::Dim(0.35));
            out.push(Hud::CenterAt { s: "MicroToys".into(), y: 280.0, size: 110.0, col: YELLOW });
            let items: Vec<String> = if self.options {
                let mut v: Vec<String> = DISPLAY_MODES.iter().enumerate().map(|(i, m)| if i == self.display { format!("{} (on)", m) } else { m.to_string() }).collect();
                v.push("Back".into());
                v
            } else {
                MENU_ITEMS.iter().map(|s| s.to_string()).collect()
            };
            if self.options {
                out.push(Hud::CenterAt { s: "Display".into(), y: 380.0, size: 36.0, col: YELLOW });
            }
            for (i, item) in items.iter().enumerate() {
                let (s, col) = if i == sel { (format!("> {} <", item), WHITE) } else { (item.to_string(), LIGHTGRAY) };
                out.push(Hud::CenterAt { s, y: 440.0 + 60.0 * i as f32, size: 44.0, col });
            }
            out.push(Hud::CenterAt { s: "Up/Down: choose   Enter: select".into(), y: 660.0, size: 22.0, col: LIGHTGRAY });
            return out;
        }
        let t = |s: String, x: f32, y: f32, size: f32, col: Color| Hud::Text { s, x, y, size, col };
        let player = &self.cars[0];
        let order = self.standings();
        let pos = order.iter().position(|&i| i == 0).unwrap() + 1;
        if matches!(self.state, State::Results | State::Shop) {
            out.push(Hud::Dim(0.65));
        }
        out.push(t(format!("Race {}  Lap {}/{}  Pos {}/4  Nitro {}  ${}", self.race_no + 1, (player.lap + 1).min(LAPS), LAPS, pos, player.nitro_charges, self.money), 10.0, 24.0, 28.0, WHITE));

        match &self.state {
            State::Countdown(c) => out.push(Hud::Center { s: format!("{}", c.ceil() as i32), size: 120.0 }),
            State::Race => {}
            State::Results => {
                out.push(Hud::Center { s: format!("Finished {}!  +${}", self.cars[0].place.unwrap_or(4), self.last_prize), size: 48.0 });
                out.push(t("Press Enter for the shop".into(), 380.0, 360.0, 28.0, WHITE));
            }
            State::Shop => {
                out.push(Hud::Center { s: "SHOP".into(), size: 48.0 });
                let u = &self.upgrades;
                let items = [("1 Acceleration", u.accel), ("2 Top Speed", u.top_speed), ("3 Tires", u.tires), ("4 Nitro", u.nitro)];
                for (i, (name, lvl)) in items.iter().enumerate() {
                    let price = if *lvl >= MAX_LEVEL { "MAX".to_string() } else { format!("${}", self.cost(*lvl)) };
                    out.push(t(format!("{:<16} lvl {}   {}", name, lvl, price), 300.0, 260.0 + 36.0 * i as f32, 30.0, WHITE));
                }
                out.push(t(format!("Cash: ${}", self.money), 300.0, 230.0, 30.0, YELLOW));
                out.push(t("Press Enter to race".into(), 300.0, 450.0, 30.0, WHITE));
            }
        }
        if matches!(self.state, State::Countdown(_) | State::Race) {
            out.push(t("Up: gas   Left/Right: steer   Space: nitro".into(), 10.0, 630.0, 22.0, LIGHTGRAY));
        }
        out
    }

    /// Everything that moves, as triangles: tyre tracks, cars (opaque) with their shadows, dust.
    fn build_dynamic(&self, opaque: &mut GMesh, alpha: &mut GMesh) {
        opaque.clear();
        alpha.clear();
        self.fx.draw_marks(alpha);
        for car in &self.cars {
            car.draw(&self.track, opaque, alpha);
        }
        self.fx.draw_dust(alpha);
    }
}

// ---------------------------------------------------------------- Bevy glue

/// The scene is drawn in screen pixels with y flipped, so the camera sits at the window's top-left
/// corner and looks down -z. Depth comes from each vertex's z (see `track::depth_z`).
fn setup(mut commands: Commands, game: Res<Game>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    let triangle = images.add(triangle_image());
    commands.spawn((
        Camera3d::default(),
        Camera { clear_color: ClearColorConfig::Custom(bevy::color::Color::BLACK), ..default() },
        Projection::Orthographic(OrthographicProjection { near: 0.0, far: 10.0, scaling_mode: ScalingMode::Fixed { width: SCREEN_W, height: SCREEN_H }, ..OrthographicProjection::default_3d() }),
        Transform::from_xyz(SCREEN_W / 2.0, -SCREEN_H / 2.0, 5.0),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
    ));

    // Cars, tracks and dust change every frame, so they live in two meshes that are rewritten.
    let (mut opaque, mut alpha) = (GMesh::default(), GMesh::default());
    game.build_dynamic(&mut opaque, &mut alpha);
    let (opaque, alpha) = (meshes.add(opaque.to_bevy()), meshes.add(alpha.to_bevy()));
    commands.spawn((Mesh3d(opaque.clone()), MeshMaterial3d(mats.add(unlit(None, false, 0.0, WHITE))), NoFrustumCulling));
    commands.spawn((Mesh3d(alpha.clone()), MeshMaterial3d(mats.add(unlit(None, true, 0.0, WHITE))), NoFrustumCulling));
    commands.insert_resource(Dynamic { opaque, alpha });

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
                p.spawn((MiniDot(i), ImageNode::new(triangle.clone()), Node { position_type: PositionType::Absolute, ..default() }, UiTransform::default()));
            }
        });
}

/// The aerial map shows this part of the world (the circuit and a little land round it),
/// scaled down by MINI_SCALE.
const MINI_LO: Vec2 = Vec2::new(-32.0, -32.0);
const MINI_HI: Vec2 = Vec2::new(SCREEN_W + 32.0, SCREEN_H + 32.0);
const MINI_SCALE: f32 = 0.2;
/// The map picture is shrunk by this factor (box filtered); the UI scales the rest.
const MINI_DOWN: usize = 4;

#[derive(Component)]
struct MiniMap;

/// A car's marker on the aerial map.
#[derive(Component)]
struct MiniDot(usize);

/// A small top-down picture of the circuit, cut from the land picture.
fn minimap_image(t: &Track) -> Image {
    let off = (MINI_LO - LAND_ORIGIN).as_uvec2();
    let size = (MINI_HI - MINI_LO).as_uvec2() / MINI_DOWN as u32;
    let mut bytes = Vec::with_capacity((size.x * size.y * 4) as usize);
    for y in 0..size.y as usize {
        for x in 0..size.x as usize {
            let mut sum = [0u32; 4];
            for dy in 0..MINI_DOWN {
                for dx in 0..MINI_DOWN {
                    let (gx, gy) = (off.x as usize + x * MINI_DOWN + dx, off.y as usize + y * MINI_DOWN + dy);
                    let px = t.map[gy.min(LAND_H - 1) * LAND_W + gx.min(LAND_W - 1)];
                    for c in 0..4 {
                        sum[c] += px[c] as u32;
                    }
                }
            }
            let avg = sum.map(|v| (v / (MINI_DOWN * MINI_DOWN) as u32) as u8);
            // Grey scale, see-through, so the map reads as a ghost overlay.
            let luma = ((avg[0] as u32 * 30 + avg[1] as u32 * 59 + avg[2] as u32 * 11) / 100) as u8;
            bytes.extend([luma, luma, luma, 130]);
        }
    }
    Image::new(
        Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// Show the aerial map while racing and move the car markers.
fn minimap(game: Res<Game>, mut map: Query<&mut Visibility, With<MiniMap>>, mut dots: Query<(&MiniDot, &mut Node, &mut ImageNode, &mut UiTransform), Without<MiniMap>>) {
    let show = game.menu.is_none() && matches!(game.state, State::Countdown(_) | State::Race);
    for mut v in &mut map {
        *v = if show { Visibility::Inherited } else { Visibility::Hidden };
    }
    // Each marker is a triangle pointing the way its car faces; the player's is bigger.
    for (dot, mut node, mut img, mut tf) in &mut dots {
        let Some(car) = game.cars.get(dot.0) else { continue };
        let r = if car.is_player { 7.0 } else { 5.5 };
        let p = (car.pos - MINI_LO) * MINI_SCALE;
        node.left = Val::Px(p.x - r);
        node.top = Val::Px(p.y - r);
        node.width = Val::Px(r * 2.0);
        node.height = Val::Px(r * 2.0);
        img.color = car.color.bevy();
        tf.rotation = Rot2::radians(car.angle);
    }
}

/// A white triangle pointing right (the direction of angle 0); tinted per car.
fn triangle_image() -> Image {
    const N: usize = 32;
    let mut bytes = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            // Tip at the right-middle, base on the left edge.
            let half = (N as f32 - 1.0 - x as f32) / (N as f32 - 1.0) * (N as f32 / 2.0);
            if (y as f32 + 0.5 - N as f32 / 2.0).abs() <= half {
                let i = (y * N + x) * 4;
                bytes[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    Image::new(
        Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn unlit(tex: Option<Handle<Image>>, blend: bool, bias: f32, col: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: col.bevy(),
        base_color_texture: tex,
        unlit: true,
        cull_mode: None,
        double_sided: true,
        alpha_mode: if blend { AlphaMode::Blend } else { AlphaMode::Opaque },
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

#[derive(Component)]
struct HudItem;

fn game_update(mut game: ResMut<Game>, time: Res<Time>, keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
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
    if game.update(time.delta_secs().min(0.05), &keys) {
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
        Extent3d { width: LAND_W as u32, height: LAND_H as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    map.sampler = ImageSampler::nearest();
    let map = images.add(map);

    let parts = [(&t.textured, Some(map), false, 0.0), (&t.plain, None, false, 0.0), (&t.water, None, true, 1.0)];
    for (mesh, tex, blend, bias) in parts {
        if mesh.idx.is_empty() {
            continue; // e.g. no water on this map
        }
        commands.spawn((Mesh3d(meshes.add(mesh.to_bevy())), MeshMaterial3d(mats.add(unlit(tex, blend, bias, WHITE))), NoFrustumCulling, TrackPart));
    }
}

/// The scene is centred and zoomed so the whole circuit area is always visible; a window with a
/// different shape shows extra land around it (up to the edge of the land, past which the view
/// zooms in instead so no empty border ever shows). The UI is scaled to match.
fn fit_view(windows: Query<&Window, With<PrimaryWindow>>, mut proj: Query<&mut Projection>, mut ui_scale: ResMut<UiScale>) {
    let (Ok(w), Ok(mut proj)) = (windows.single(), proj.single_mut()) else { return };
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
    if let Projection::Orthographic(o) = &mut *proj {
        o.scaling_mode = ScalingMode::Fixed { width: vw, height: vh };
    }
    ui_scale.0 = (w.width() / SCREEN_W).min(w.height() / SCREEN_H);
}

fn render_dynamic(game: Res<Game>, dynamic: Res<Dynamic>, mut meshes: ResMut<Assets<Mesh>>, mut scratch: Local<(GMesh, GMesh)>) {
    let (opaque, alpha) = &mut *scratch;
    game.build_dynamic(opaque, alpha);
    if let Some(mut m) = meshes.get_mut(&dynamic.opaque) {
        opaque.write(&mut m);
    }
    if let Some(mut m) = meshes.get_mut(&dynamic.alpha) {
        alpha.write(&mut m);
    }
}

/// Rebuild the on-screen text each frame; it is only a handful of items.
fn hud(mut commands: Commands, game: Res<Game>, old: Query<Entity, With<HudItem>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
    for item in game.hud() {
        match item {
            Hud::Dim(a) => {
                commands.spawn((
                    HudItem,
                    Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                    BackgroundColor(Color::new(0.0, 0.0, 0.0, a).bevy()),
                ));
            }
            Hud::CenterAt { s, y, size, col } => {
                commands
                    .spawn((
                        HudItem,
                        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), top: Val::Px(y - size * 0.8), justify_content: JustifyContent::Center, ..default() },
                    ))
                    .with_child((Text::new(s), TextFont { font_size: size.into(), ..default() }, TextColor(col.bevy())));
            }
            Hud::Text { s, x, y, size, col } => {
                commands.spawn((
                    HudItem,
                    Text::new(s),
                    TextFont { font_size: size.into(), ..default() },
                    TextColor(col.bevy()),
                    Node { position_type: PositionType::Absolute, left: Val::Px(x), top: Val::Px(y - size * 0.8), ..default() },
                ));
            }
            Hud::Center { s, size } => {
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.0),
                            top: Val::Px(200.0 - size * 0.8),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                    ))
                    .with_child((Text::new(s), TextFont { font_size: size.into(), ..default() }, TextColor(WHITE.bevy())));
            }
        }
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
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(cfg.path.clone()));
    }
    if *frame == cfg.frame + 30 {
        std::process::exit(0);
    }
}

fn main() {
    // Debug helpers: MICROTOYS_SEED fixes the random map, MICROTOYS_SHOT=<file.png> saves a
    // screenshot after MICROTOYS_FRAMES frames (default 60) and quits.
    let env = |k: &str| std::env::var(k).ok();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    rand::srand(env("MICROTOYS_SEED").and_then(|s| s.parse().ok()).unwrap_or(now));

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window { title: "MicroToys".into(), resolution: env("MICROTOYS_RES").and_then(|r| { let (w, h) = r.split_once('x')?; Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)) }).unwrap_or((1024, 896)).into(), ..default() }),
        ..default()
    }))
    .insert_resource(Game::new())
    .add_systems(Startup, setup)
    .add_systems(Update, (game_update, fit_view, sync_track, render_dynamic, hud, minimap, shot).chain());
    if let Some(path) = env("MICROTOYS_SHOT") {
        app.insert_resource(Shot { path, frame: env("MICROTOYS_FRAMES").and_then(|s| s.parse().ok()).unwrap_or(60) });
    }
    app.run();
}
