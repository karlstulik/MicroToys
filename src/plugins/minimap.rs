//! The aerial map in the bottom-left corner; its picture is filled in by the scene plugin's
//! `sync_track`.

use super::Frame;
use crate::game::Game;
use crate::minimap::{minimap, triangle_image, MiniDot, MiniMap, MINI_HI, MINI_LO, MINI_SCALE};
use bevy::prelude::*;

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, minimap.in_set(Frame::Minimap));
    }
}

fn setup(mut commands: Commands, game: Res<Game>, mut images: ResMut<Assets<Image>>) {
    let triangle = images.add(triangle_image());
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
