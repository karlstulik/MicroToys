// Mesh/geometry helpers take many scalar parameters and the terrain grid is indexed by (x, y),
// so these two style lints would only make the code harder to read.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]
// Release builds on Windows are GUI-subsystem apps, so no console window opens.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod car;
mod career;
mod fx;
mod game;
mod gfx;
mod input;
mod minimap;
mod net;
mod plugins;
mod sfx;
mod showroom;
mod track;
mod tuning;
mod ui;

use bevy::prelude::*;
use game::Game;
use gfx::rng as rand;
use plugins::{apply_debug_start, env, window_plugin, MicroToysPlugins};

/// Map seed from the command line: `cargo run -- 42`, `-- --seed 42` or `-- --seed=42`.
/// Takes priority over `MICROTOYS_SEED`.
fn cli_seed() -> Option<u64> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if let Some(v) = a.strip_prefix("--seed=") {
            return v.parse().ok();
        }
        if a == "--seed" {
            return args.next().and_then(|v| v.parse().ok());
        }
        if let Ok(n) = a.parse() {
            return Some(n);
        }
    }
    None
}

/// A seed from the clock.
fn clock_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

fn main() {
    // Debug helpers: MICROTOYS_SEED fixes the random map (see `plugins::debug` for the rest).
    tuning::init();
    track::spec::init(&track::element_names());
    let now = clock_seed();
    let seed = cli_seed()
        .or_else(|| env("MICROTOYS_SEED").and_then(|s| s.parse().ok()))
        .unwrap_or(now);
    rand::srand(seed);

    let mut game = Game::new();
    apply_debug_start(&mut game);
    let mut app = App::new();
    // The default log filter plus one quiet spot: bevy_egui warns once at start-up when the tuner
    // window's input is set up before winit has made its native window. It is harmless, so only
    // that module is hidden here.
    let logs = bevy::log::LogPlugin {
        filter: "wgpu=error,naga=warn,bevy_egui::input=error".into(),
        ..default()
    };
    app.add_plugins(DefaultPlugins.set(window_plugin()).set(logs))
        .insert_resource(game);
    #[cfg(feature = "tuner")]
    app.insert_resource(plugins::MapSeed(seed));
    app.add_plugins(MicroToysPlugins).run();
}
