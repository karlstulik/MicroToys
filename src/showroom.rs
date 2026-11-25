//! The picture of the player's car at the top of the shop and the garage: in the shop it is the
//! car itself driving round the next track, seen close-up; in the garage a car on a turntable.

use crate::car::SLOT_COLORS;
use crate::car::{Car, Livery};
use crate::game::{Game, Mode, State};
use crate::gfx::{Color, GMesh};
use crate::track::{self, SCREEN_H, SCREEN_W};
use crate::ui::FLASH_TIME;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Projection, ScalingMode};
use bevy::prelude::*;

/// Where the showroom car stands in the world (any spot works: it is on its own render layer),
/// how much of the screen around it the showroom camera sees, and the picture's size in pixels.
pub const SHOW_POS: Vec2 = Vec2::new(SCREEN_W / 2.0, SCREEN_H / 2.0);
pub const SHOW_VIEW: (f32, f32) = (108.0, 45.0);
pub const SHOW_TEX: (u32, u32) = (960, 400);
/// On the car carousel the picture holds three cars side by side, one per card; this is how far
/// down the picture (0..1) their middle is.
pub const CARS_PIC_CENTER: f32 = 0.66;
/// How much of the track the shop's camera sees as it follows the test car.
pub const DRIVE_VIEW: (f32, f32) = (170.0, 70.8);

#[derive(Component)]
pub struct ShowCam;

#[derive(Resource)]
pub struct Showroom {
    pub image: Handle<Image>,
    pub opaque: Handle<Mesh>,
    pub alpha: Handle<Mesh>,
}

/// Marks the showroom's car mesh entities; `alpha` is the see-through one.
#[derive(Component)]
pub struct ShowPart {
    pub alpha: bool,
}

/// Spin the player's car on a turntable while the shop is open. Buying an upgrade makes it hop,
/// spin faster and flash the floor in that upgrade's colour.
pub fn showroom(
    time: Res<Time>,
    mut game: ResMut<Game>,
    show: Res<Showroom>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut parts: Query<(&ShowPart, &mut Visibility)>,
    mut cam: Query<
        (
            &mut Camera,
            &mut Transform,
            &mut Projection,
            &mut RenderLayers,
        ),
        With<ShowCam>,
    >,
    mut spin: Local<f32>,
    mut scratch: Local<(GMesh, GMesh)>,
) {
    let in_shop = matches!(game.state, State::Shop) && game.menu.is_none();
    // The Cars tab shows the design under the cursor on a turntable instead of the test drive.
    let cars_tab =
        in_shop && matches!(game.mode, Mode::Career | Mode::Quick) && game.shop_tab == 2;
    let shop = in_shop && !cars_tab;
    let open = in_shop
        || (matches!(
            game.state,
            State::SplitSelect | State::Lobby
        ) && game.menu.is_none());
    // Online lobby with more than two cars: zoom out so the stands can be spaced further apart.
    let zoom = if cars_tab {
        1.7
    } else if matches!(game.state, State::Lobby) {
        if game.lobby_players().0.len() > 2 {
            2.0
        } else {
            1.5
        }
    } else {
        1.0
    };
    for (mut c, mut tf, mut proj, mut layers) in &mut cam {
        c.is_active = open;
        let (view, at, layer) = if shop {
            // Follow the test car on the real track (layer 0), a little ahead of it.
            let car = &game.cars[0];
            let s = track::project3(car.pos + car.velocity() * 0.2, car.z);
            (DRIVE_VIEW, Vec2::new(s.x, -s.y), 0)
        } else {
            let s = track::project3(SHOW_POS, 0.0);
            let view = (SHOW_VIEW.0 * zoom, SHOW_VIEW.1 * zoom);
            (view, Vec2::new(s.x, -s.y + view.1 * 0.2), 1)
        };
        tf.translation = at.extend(5.0);
        *layers = RenderLayers::layer(layer);
        if let Projection::Orthographic(o) = &mut *proj {
            o.scaling_mode = ScalingMode::Fixed {
                width: view.0,
                height: view.1,
            };
        }
    }
    if !open {
        return;
    }
    let dt = time.delta_secs();
    if !game.paused {
        game.shop_flash = (game.shop_flash - dt).max(0.0);
    }
    let k = game.shop_flash / FLASH_TIME; // 1 just bought .. 0 settled
    if shop {
        return; // the shop shows the real car, drawn with the rest of the world
    }
    *spin += dt * (0.6 + 6.0 * k * k);

    let (opaque, alpha) = &mut *scratch;
    opaque.clear();
    alpha.clear();
    // Turntable: a dark disc with a rim that glows in the colour of the upgrade just bought.
    let rim = if k > 0.0 {
        let c = SLOT_COLORS[game.shop_last];
        let m = 0.35 + 0.65 * k;
        Color::new(
            0.3 + (c.r - 0.3) * m,
            0.32 + (c.g - 0.32) * m,
            0.38 + (c.b - 0.38) * m,
            1.0,
        )
    } else {
        Color::new(0.3, 0.32, 0.38, 1.0)
    };
    // Split screen: both players' cars stand side by side, each on its own turntable.
    let pair = matches!(game.state, State::SplitSelect);
    // Online lobby: everybody's car, in grid order from the left; this player's stand glows.
    let (lobby, you) = if matches!(game.state, State::Lobby) {
        game.lobby_players()
    } else {
        (vec![], 0)
    };
    // An owned design shows as you have it; one to buy in the paint you would get.
    let kinds = [-1, 0, 1].map(|o| (game.shop_car as i32 + o).rem_euclid(crate::car::KINDS as i32) as usize);
    let looks = kinds.map(|kind| {
        game.fleet_car(kind).unwrap_or_else(|| {
            (
                Livery {
                    kind,
                    paint: game.career.fleet.len() % crate::car::PAINTS.len(),
                    ..Livery::default()
                },
                crate::car::Tune::default(),
            )
        })
    });
    let spacing = SHOW_VIEW.0 * 1.7 / 3.0 * 1.54;
    let stands: Vec<(f32, Livery, bool)> = if cars_tab {
        (0..3).map(|i| ((i as f32 - 1.0) * spacing, looks[i].0, false)).collect()
    } else if !lobby.is_empty() {
        let mid = (lobby.len() - 1) as f32 / 2.0;
        lobby
            .iter()
            .enumerate()
            .map(|(i, l)| {
                (
                    (i as f32 - mid) * if lobby.len() > 2 { 38.0 } else { 27.0 },
                    *l,
                    i == you,
                )
            })
            .collect()
    } else if pair {
        vec![(27.0, game.livery, false), (-27.0, game.livery2, false)]
    } else {
        vec![(0.0, game.livery, false)]
    };
    let r = match stands.len() {
        1 => 27.0,
        2 => 24.0,
        _ => 17.0,
    };
    for (n, (dx, livery, own)) in stands.into_iter().enumerate() {
        let rim = if own {
            Color::new(1.0, 0.85, 0.2, 1.0)
        } else {
            rim
        };
        let at = SHOW_POS + Vec2::new(dx, 0.0);
        let disc = |r: f32, z: f32| -> Vec<Vec3> {
            (0..40)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 40.0;
                    Vec3::new(at.x + r * a.cos(), at.y + r * a.sin(), z)
                })
                .collect()
        };
        track::draw_poly(opaque, &disc(r + 3.0 * k, -0.4), rim);
        track::draw_poly(
            opaque,
            &disc(r - 2.0, -0.2),
            Color::new(0.14, 0.15, 0.19, 1.0),
        );
        let player = &game.cars[0];
        let mut car = Car::new(at, *spin, livery.color(), true);
        livery.apply(&mut car);
        if cars_tab {
            looks[n].1.apply(&mut car);
        } else {
            game.preview_tune().apply(&mut car);
        }
        car.dirt = player.dirt;
        car.stain = player.stain;
        car.z = 7.0 * (k * std::f32::consts::PI).sin().max(0.0);
        // Show the flame off when it was the nitro or boost that just got better.
        if k > 0.0 && game.shop_last == 5 {
            car.nitro_timer = game.shop_flash;
        }
        car.draw_on(&|_| 0.0, opaque, alpha);
    }
    // Bevy warns about meshes without vertices, so a part with nothing to draw stays hidden and
    // is not written (hidden meshes are never uploaded).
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
        if let Some(mut m) = meshes.get_mut(&show.opaque) {
            opaque.write(&mut m);
        }
    }
    if !alpha.idx.is_empty() {
        if let Some(mut m) = meshes.get_mut(&show.alpha) {
            alpha.write(&mut m);
        }
    }
}
