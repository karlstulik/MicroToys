//! Feeds input and time into the `Game` resource each frame.

use super::Frame;
use crate::game::{Game, Mode, State};
use crate::input;
use crate::track::{UI_H, UI_W};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, VideoModeSelection, WindowMode};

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
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    pads: Query<&Gamepad>,
    mut merged: Local<input::Merged>,
    mut exit: MessageWriter<AppExit>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut cams: Query<&mut Msaa, With<Camera>>,
) {
    // Anti-aliasing applies to every camera (race, split screen, showroom and the UI one): cameras
    // drawing to the same window must agree on the sample count or the picture goes black.
    let msaa = match game.aa {
        1 => Msaa::Sample2,
        2 => Msaa::Sample4,
        _ => Msaa::Off,
    };
    for mut m in &mut cams {
        if *m != msaa {
            *m = msaa;
        }
    }
    // The first-run graphics test times frames without v-sync, which would hide how fast the
    // computer really is.
    let present = if game.vsync && !game.testing_graphics() {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    for mut w in &mut windows {
        if w.present_mode != present {
            w.present_mode = present;
        }
    }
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
    // Cursor in game pixels (the UI is scaled by min(w/UI_W, h/UI_H) from the top-left).
    let to_game = |w: &Window, p: Vec2| {
        let scale = (w.width() / UI_W).min(w.height() / UI_H).max(0.01);
        let off_x = (w.width() / scale - UI_W) / 2.0;
        p / scale - Vec2::new(off_x, 0.0)
    };
    let cursor = windows
        .iter()
        .next()
        .and_then(|w| w.cursor_position().map(|p| to_game(w, p)));
    let click = mouse.just_pressed(MouseButton::Left);
    game.mouse_moved = cursor.is_some() && cursor != game.mouse;
    game.mouse = cursor;
    game.click = click;
    game.wheel = wheel.read().map(|w| w.y).sum();
    // Gamepads drive the car while racing and navigate everywhere else.
    // (The split-screen car choice reads each player's own keys, like racing does.)
    let racing = game.menu.is_none()
        && !game.paused
        && matches!(
            game.state,
            State::Race | State::Countdown(_) | State::SplitSelect
        );
    game.captured = keys.get_just_pressed().next().copied();
    merged.split = game.mode == Mode::Split;
    merged.update(&keys, pads.iter(), racing, &game.binds);
    game.keys2 = merged.p2.clone();
    let focus = windows.iter().any(|w| w.focused);
    game.watch_frame(time.delta_secs(), focus);
    if game.update(time.delta_secs().min(0.05), &merged.keys) {
        exit.write(AppExit::Success);
    }
    game.save_graphics_if_changed();
}
