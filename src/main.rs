// Mesh/geometry helpers take many scalar parameters and the terrain grid is indexed by (x, y),
// so these two style lints would only make the code harder to read.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

mod car;
mod career;
mod fx;
mod game;
mod gfx;
mod input;
mod minimap;
mod plugins;
mod sfx;
mod showroom;
mod track;
mod ui;

use bevy::prelude::*;
use game::Game;
use gfx::rng as rand;
use plugins::{apply_debug_start, env, window_plugin, MicroToysPlugins};

fn main() {
    // Debug helpers: MICROTOYS_SEED fixes the random map (see `plugins::debug` for the rest).
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    rand::srand(
        env("MICROTOYS_SEED")
            .and_then(|s| s.parse().ok())
            .unwrap_or(now),
    );

    let mut game = Game::new();
    apply_debug_start(&mut game);
    App::new()
        .add_plugins(DefaultPlugins.set(window_plugin()))
        .insert_resource(game)
        .add_plugins(MicroToysPlugins)
        .run();
}
