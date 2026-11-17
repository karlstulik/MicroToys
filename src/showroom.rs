//! The turntable picture of the player's car shown in the shop.

use crate::car::Car;
use crate::game::{Game, State};
use crate::gfx::{Color, GMesh};
use crate::track::{self, SCREEN_H, SCREEN_W};
use crate::car::SLOT_COLORS;
use crate::ui::FLASH_TIME;
use bevy::prelude::*;

/// Where the showroom car stands in the world (any spot works: it is on its own render layer),
/// how much of the screen around it the showroom camera sees, and the picture's size in pixels.
pub const SHOW_POS: Vec2 = Vec2::new(SCREEN_W / 2.0, SCREEN_H / 2.0);
pub const SHOW_VIEW: (f32, f32) = (108.0, 45.0);
pub const SHOW_TEX: (u32, u32) = (960, 400);

#[derive(Component)]
pub struct ShowCam;

#[derive(Resource)]
pub struct Showroom {
    pub image: Handle<Image>,
    pub opaque: Handle<Mesh>,
    pub alpha: Handle<Mesh>,
}

/// Spin the player's car on a turntable while the shop is open. Buying an upgrade makes it hop,
/// spin faster and flash the floor in that upgrade's colour.
pub fn showroom(
    time: Res<Time>,
    mut game: ResMut<Game>,
    show: Res<Showroom>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cam: Query<&mut Camera, With<ShowCam>>,
    mut spin: Local<f32>,
    mut scratch: Local<(GMesh, GMesh)>,
) {
    let open = matches!(game.state, State::Shop | State::Garage) && game.menu.is_none();
    for mut c in &mut cam {
        c.is_active = open;
    }
    if !open {
        return;
    }
    let dt = time.delta_secs();
    if !game.paused {
        game.shop_flash = (game.shop_flash - dt).max(0.0);
    }
    let k = game.shop_flash / FLASH_TIME; // 1 just bought .. 0 settled
    *spin += dt * (0.6 + 6.0 * k * k);

    let (opaque, alpha) = &mut *scratch;
    opaque.clear();
    alpha.clear();
    // Turntable: a dark disc with a rim that glows in the colour of the upgrade just bought.
    let disc = |r: f32, z: f32| -> Vec<Vec3> {
        (0..40)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 40.0;
                Vec3::new(SHOW_POS.x + r * a.cos(), SHOW_POS.y + r * a.sin(), z)
            })
            .collect()
    };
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
    track::draw_poly(opaque, &disc(27.0 + 3.0 * k, -0.4), rim);
    track::draw_poly(opaque, &disc(25.0, -0.2), Color::new(0.14, 0.15, 0.19, 1.0));

    let player = &game.cars[0];
    let mut car = Car::new(SHOW_POS, *spin, player.color, true);
    game.livery.apply(&mut car);
    game.tune.apply(&mut car);
    car.dirt = player.dirt;
    car.stain = player.stain;
    car.z = 7.0 * (k * std::f32::consts::PI).sin().max(0.0);
    // Show the flame off when it was the nitro or boost that just got better.
    if k > 0.0 && game.shop_last == 5 {
        car.nitro_timer = game.shop_flash;
    }
    car.draw_on(&|_| 0.0, opaque, alpha);
    if let Some(mut m) = meshes.get_mut(&show.opaque) {
        opaque.write(&mut m);
    }
    if let Some(mut m) = meshes.get_mut(&show.alpha) {
        alpha.write(&mut m);
    }
}
