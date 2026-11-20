//! The shop's showroom: a second camera draws a copy of the player's car on a turntable into an
//! image that the shop screen shows. It only sees render layer 1, where that car lives.

use super::scene::unlit;
use super::Frame;
use crate::gfx::{Color, GMesh, WHITE};
use crate::showroom::{showroom, ShowCam, ShowPart, Showroom, SHOW_POS, SHOW_TEX, SHOW_VIEW};
use crate::track;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{OrthographicProjection, Projection, RenderTarget, ScalingMode};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::{DebandDither, Tonemapping};

pub struct ShowroomPlugin;

impl Plugin for ShowroomPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, showroom.in_set(Frame::Showroom));
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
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
    let (opaque, alpha) = (
        meshes.add(GMesh::default().to_bevy()),
        meshes.add(GMesh::default().to_bevy()),
    );
    // Spawned hidden: the mesh is empty until the showroom draws the car into it.
    commands.spawn((
        Mesh3d(opaque.clone()),
        MeshMaterial3d(mats.add(unlit(None, false, 0.0, WHITE))),
        NoFrustumCulling,
        RenderLayers::layer(1),
        Visibility::Hidden,
        ShowPart { alpha: false },
    ));
    commands.spawn((
        Mesh3d(alpha.clone()),
        MeshMaterial3d(mats.add(unlit(None, true, 0.0, WHITE))),
        NoFrustumCulling,
        RenderLayers::layer(1),
        Visibility::Hidden,
        ShowPart { alpha: true },
    ));
    commands.insert_resource(Showroom {
        image,
        opaque,
        alpha,
    });
}
