//! Feeds input and time into the `Game` resource each frame.

use super::touch::TouchInput;
use super::Frame;
use crate::game::{Game, Mode, State};
use crate::input;
use crate::track::{SCREEN_H, SCREEN_W};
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
    pads: Query<&Gamepad>,
    touch: Res<TouchInput>,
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
    let present = if game.vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync };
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
    // Cursor in game pixels (the UI is scaled by min(w/SCREEN_W, h/SCREEN_H) from the top-left).
    let to_game = |w: &Window, p: Vec2| {
        let scale = (w.width() / SCREEN_W).min(w.height() / SCREEN_H).max(0.01);
        let off_x = (w.width() / scale - SCREEN_W) / 2.0;
        p / scale - Vec2::new(off_x, 0.0)
    };
    let mut cursor = windows
        .iter()
        .next()
        .and_then(|w| w.cursor_position().map(|p| to_game(w, p)));
    let mut click = mouse.just_pressed(MouseButton::Left);
    // A finger on the screen means touch controls are in use, whatever the browser reported.
    if touch.controls.seen && !game.touch {
        game.touch = true;
    }
    // A tap on the screen acts as a mouse click at that spot.
    if let Some(tap) = touch.tap {
        if let Some(w) = windows.iter().next() {
            cursor = Some(to_game(w, tap));
            click = true;
        }
    }
    game.mouse_moved = cursor.is_some() && cursor != game.mouse;
    game.mouse = cursor;
    game.click = click;
    // Pinch zooms the race camera (the camera then follows the car, see `scene::fit_view`).
    if touch.racing && touch.zoom != 1.0 {
        game.zoom = (game.zoom * touch.zoom).clamp(1.0, 3.0);
    }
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
    merged.update(
        &keys,
        pads.iter(),
        racing,
        (&touch.held, &touch.taps),
        &game.binds,
    );
    game.keys2 = merged.p2.clone();
    if game.update(time.delta_secs().min(0.05), &merged.keys) {
        #[cfg(target_arch = "wasm32")]
        quit_web();
        exit.write(AppExit::Success);
    }
}

/// In the browser, quitting leaves full screen and closes the tab (see `microtoysQuit` in
/// `web/template.html`; browsers only close tabs a script opened, so it falls back to reloading
/// the start page).
#[cfg(target_arch = "wasm32")]
fn quit_web() {
    let f = js_sys::Reflect::get(&js_sys::global(), &"microtoysQuit".into()).unwrap_or_default();
    if f.is_function() {
        let _ = js_sys::Function::from(f).call0(&js_sys::Object::new());
    }
}
