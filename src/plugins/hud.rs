//! HUD and menu drawing.

use super::Frame;
use crate::ui::{hud, SplashImage};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_splash)
            .add_systems(Update, hud.in_set(Frame::Hud));
    }
}

/// Uploads the icon (raw 256x256 RGBA, made from `icon/icon.png`) for the splash screen.
fn load_splash(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let image = Image::new(
        Extent3d {
            width: 256,
            height: 256,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        include_bytes!("../../icon/splash.rgba").to_vec(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    commands.insert_resource(SplashImage(images.add(image)));
}
