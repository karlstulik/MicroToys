//! HUD and menu drawing.

use super::Frame;
use crate::ui::hud;
use bevy::prelude::*;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, hud.in_set(Frame::Hud));
    }
}
