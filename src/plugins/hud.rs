//! HUD and menu drawing, plus the upgrade icon images it uses.

use super::Frame;
use crate::ui::{hud, icon_image, Icons};
use bevy::prelude::*;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_icons)
            .add_systems(Update, hud.in_set(Frame::Hud));
    }
}

fn load_icons(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Icons(
        [0, 1, 2, 3, 4, 5, 6, 7].map(|k| images.add(icon_image(k))),
    ));
}
