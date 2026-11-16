//! Window title, size and icon.

use super::debug::env;
use bevy::prelude::*;

/// `WindowPlugin` settings: title and the `MICROTOYS_RES=<W>x<H>` size override.
pub fn window_plugin() -> WindowPlugin {
    WindowPlugin {
        primary_window: Some(Window {
            title: "MicroToys".into(),
            // On the web, draw into the page's canvas and fit the window it sits in.
            #[cfg(target_arch = "wasm32")]
            canvas: Some("#game".into()),
            #[cfg(target_arch = "wasm32")]
            fit_canvas_to_parent: true,
            #[cfg(target_arch = "wasm32")]
            prevent_default_event_handling: true,
            resolution: env("MICROTOYS_RES")
                .and_then(|r| {
                    let (w, h) = r.split_once('x')?;
                    Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
                })
                .unwrap_or((1024, 896))
                .into(),
            ..default()
        }),
        ..default()
    }
}

/// Sets the title bar / taskbar icon.
pub struct WindowIconPlugin;

impl Plugin for WindowIconPlugin {
    fn build(&self, #[allow(unused_variables)] app: &mut App) {
        // The browser tab has its own icon (see `web/template.html`).
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, set_window_icon);
    }
}

/// Sets the window icon once the OS window exists.
#[cfg(not(target_arch = "wasm32"))]
fn set_window_icon(mut done: Local<bool>) {
    if *done {
        return;
    }
    bevy::winit::WINIT_WINDOWS.with_borrow(|ww| {
        for w in ww.windows.values() {
            let rgba = include_bytes!("../../icon/window.rgba").to_vec();
            if let Ok(icon) = winit::window::Icon::from_rgba(rgba, 64, 64) {
                w.set_window_icon(Some(icon));
            }
            *done = true;
        }
    });
}
