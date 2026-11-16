//! Feeds input and time into the `Game` resource each frame.

use super::Frame;
use crate::game::{Game, State};
use crate::input;
use crate::track::{SCREEN_H, SCREEN_W};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, VideoModeSelection, WindowMode};

pub struct LogicPlugin;

impl Plugin for LogicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, game_update.in_set(Frame::Logic));
    }
}

fn game_update(
    mut game: ResMut<Game>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut merged: Local<input::Merged>,
    mut exit: MessageWriter<AppExit>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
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
    // Cursor in game pixels (the UI is scaled by min(w/SCREEN_W, h/SCREEN_H) from the top-left).
    let cursor = windows.iter().next().and_then(|w| {
        let scale = (w.width() / SCREEN_W).min(w.height() / SCREEN_H).max(0.01);
        let off_x = (w.width() / scale - SCREEN_W) / 2.0;
        w.cursor_position()
            .map(|p| p / scale - Vec2::new(off_x, 0.0))
    });
    game.mouse_moved = cursor.is_some() && cursor != game.mouse;
    game.mouse = cursor;
    game.click = mouse.just_pressed(MouseButton::Left);
    // Gamepads drive the car while racing and navigate everywhere else.
    let racing = game.menu.is_none()
        && !game.paused
        && matches!(game.state, State::Race | State::Countdown(_));
    merged.update(&keys, pads.iter(), racing);
    if game.update(time.delta_secs().min(0.05), &merged.keys) {
        exit.write(AppExit::Success);
    }
}
