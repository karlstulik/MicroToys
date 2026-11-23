//! The aerial map in the bottom-left corner; its picture is filled in by the scene plugin's
//! `sync_track`.

use super::Frame;
use crate::game::{Game, State};
use crate::track::UI_W;
use crate::ui::TRACK_VIEW;
use bevy::asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use crate::minimap::{minimap, triangle_image, MiniDot, MiniMap, MINI_HI, MINI_LO, MINI_SCALE};
use bevy::prelude::*;

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, (minimap, track_view).in_set(Frame::Minimap));
    }
}

fn setup(mut commands: Commands, game: Res<Game>, mut images: ResMut<Assets<Image>>) {
    setup_view(&mut commands);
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

/// The picture of a race's track in the career event dialog.
#[derive(Component)]
struct TrackView;

fn setup_view(commands: &mut Commands) {
    let (x, y, w, h) = TRACK_VIEW;
    commands.spawn((
        TrackView,
        ImageNode::default(),
        GlobalZIndex(100_000),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            margin: UiRect::left(Val::Px(x - UI_W / 2.0)),
            top: Val::Px(y),
            width: Val::Px(w),
            height: Val::Px(h),
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// Upload a freshly built track picture and show it while the dialog asks for it.
fn track_view(
    mut game: ResMut<Game>,
    mut views: Query<(&mut ImageNode, &mut Visibility), With<TrackView>>,
    mut images: ResMut<Assets<Image>>,
) {
    let show = game.menu.is_none()
        && matches!(game.state, State::CupSelect)
        && game.ev_dialog.is_some()
        && game.ev_preview.is_some();
    if game.track_view_new {
        game.track_view_new = false;
        if let Some((w, h, bytes)) = game.track_view.take() {
            let img = images.add(Image::new(
                Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                bytes,
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            ));
            for (mut node, _) in &mut views {
                node.image = img.clone();
            }
        }
    }
    for (_, mut v) in &mut views {
        *v = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
