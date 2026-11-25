//! The aerial map shown in a corner while racing.

use crate::game::{Game, State};
use crate::track::{Track, LAND_H, LAND_ORIGIN, LAND_W, SCREEN_H, SCREEN_W};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The aerial map shows this part of the world (the circuit and a little land round it),
/// scaled down by MINI_SCALE.
pub const MINI_LO: Vec2 = Vec2::new(-32.0, -32.0);
pub const MINI_HI: Vec2 = Vec2::new(SCREEN_W + 32.0, SCREEN_H + 32.0);
pub const MINI_SCALE: f32 = 0.2;
/// The map's scale in the shop, where it is smaller.
pub const MINI_SHOP_SCALE: f32 = 0.15;
/// The map picture is shrunk by this factor (box filtered); the UI scales the rest.
pub const MINI_DOWN: usize = 4;

#[derive(Component)]
pub struct MiniMap;

/// A car's marker on the aerial map.
#[derive(Component)]
pub struct MiniDot(pub usize);

/// A small top-down picture of the circuit, cut from the land picture.
pub fn minimap_image(t: &Track) -> Image {
    let off = (MINI_LO - LAND_ORIGIN).as_uvec2();
    let size = (MINI_HI - MINI_LO).as_uvec2() / MINI_DOWN as u32;
    let mut bytes = Vec::with_capacity((size.x * size.y * 4) as usize);
    for y in 0..size.y as usize {
        for x in 0..size.x as usize {
            let mut sum = [0u32; 4];
            for dy in 0..MINI_DOWN {
                for dx in 0..MINI_DOWN {
                    let (gx, gy) = (
                        off.x as usize + x * MINI_DOWN + dx,
                        off.y as usize + y * MINI_DOWN + dy,
                    );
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
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// A full-colour, opaque top-down picture of a circuit for the event dialog: width, height and
/// RGBA bytes, the same part of the world as the aerial map at half size.
pub fn track_view_rgba(t: &Track) -> (u32, u32, Vec<u8>) {
    const DOWN: usize = 2;
    let off = (MINI_LO - LAND_ORIGIN).as_uvec2();
    let size = (MINI_HI - MINI_LO).as_uvec2() / DOWN as u32;
    let mut bytes = Vec::with_capacity((size.x * size.y * 4) as usize);
    for y in 0..size.y as usize {
        for x in 0..size.x as usize {
            let mut sum = [0u32; 3];
            for dy in 0..DOWN {
                for dx in 0..DOWN {
                    let (gx, gy) = (
                        off.x as usize + x * DOWN + dx,
                        off.y as usize + y * DOWN + dy,
                    );
                    let px = t.map[gy.min(LAND_H - 1) * LAND_W + gx.min(LAND_W - 1)];
                    for c in 0..3 {
                        sum[c] += px[c] as u32;
                    }
                }
            }
            let n = (DOWN * DOWN) as u32;
            bytes.extend([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255]);
        }
    }
    (size.x, size.y, bytes)
}

/// Show the aerial map while racing and move the car markers.
pub fn minimap(
    game: Res<Game>,
    mut map: Query<(&mut Visibility, &mut Node), With<MiniMap>>,
    mut dots: Query<(&MiniDot, &mut Node, &mut ImageNode, &mut UiTransform), Without<MiniMap>>,
) {
    // In the shop the map shows the next track, smaller and pushed clear of the shop's panels.
    let shop = game.menu.is_none() && matches!(game.state, State::Shop);
    let show =
        shop || (game.menu.is_none() && matches!(game.state, State::Countdown(_) | State::Race));
    // The feature bench has no use for the aerial map.
    #[cfg(feature = "bench")]
    let show = show && !game.bench_preview;
    let (scale, margin) = if shop {
        (MINI_SHOP_SCALE, 12.0)
    } else {
        (MINI_SCALE, 10.0)
    };
    let size = (MINI_HI - MINI_LO) * scale;
    for (mut v, mut node) in &mut map {
        *v = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        node.left = Val::Px(margin);
        node.bottom = Val::Px(margin);
        node.width = Val::Px(size.x);
        node.height = Val::Px(size.y);
    }
    // Each marker is a triangle pointing the way its car faces; the player's is bigger.
    for (dot, mut node, mut img, mut tf) in &mut dots {
        let Some(car) = game.cars.get(dot.0) else {
            continue;
        };
        if game.choosing_car() {
            node.width = Val::Px(0.0);
            node.height = Val::Px(0.0);
            continue;
        }
        let r = if car.is_player { 7.0 } else { 5.5 };
        let p = (car.pos - MINI_LO) * scale;
        node.left = Val::Px(p.x - r);
        node.top = Val::Px(p.y - r);
        node.width = Val::Px(r * 2.0);
        node.height = Val::Px(r * 2.0);
        img.color = car.color.bevy();
        tf.rotation = Rot2::radians(car.angle);
    }
}

/// A white triangle pointing right (the direction of angle 0); tinted per car.
pub fn triangle_image() -> Image {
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
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}
