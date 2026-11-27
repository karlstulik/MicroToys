// Mesh/geometry helpers take many scalar parameters and the terrain grid is indexed by (x, y),
// so these two style lints would only make the code harder to read.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]
// Release builds on Windows are GUI-subsystem apps, so no console window opens.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod car;
mod career;
mod drivers;
mod fx;
mod game;
mod gfx;
mod graphics;
mod input;
mod minimap;
mod net;
mod paths;
mod plugins;
mod sfx;
mod showroom;
mod track;
mod tuning;
mod ui;
mod version;

use bevy::prelude::*;
use game::Game;
use gfx::rng as rand;
use plugins::{apply_debug_start, env, window_plugin, MicroToysPlugins};

/// Command-line seed and feature name for `cargo tune -- [seed] <feature>`.
#[cfg(feature = "bench")]
fn cli_bench_args() -> (Option<u64>, Option<String>) {
    let mut seed = None;
    let mut feature = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if let Some(v) = a.strip_prefix("--seed=") {
            seed = v.parse().ok();
        } else if a == "--seed" {
            seed = args.next().and_then(|v| v.parse().ok());
        } else if let Ok(n) = a.parse::<u64>() {
            seed = Some(n);
        } else if !a.starts_with('-') {
            feature = Some(a);
        }
    }
    (seed, feature)
}

/// Map seed from the command line: `cargo run -- 42`, `-- --seed 42` or `-- --seed=42`.
/// Takes priority over `MICROTOYS_SEED`.
#[cfg(not(feature = "bench"))]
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
    // `microtoys --version` (or `-V`) prints the version and quits without opening a window.
    if std::env::args().skip(1).any(|a| a == "--version" || a == "-V") {
        println!("{}", version::long());
        return;
    }
    // Debug helpers: MICROTOYS_SEED fixes the random map (see `plugins::debug` for the rest).
    tuning::init();
    track::spec::init(&track::element_names());
    let now = clock_seed();
    #[cfg(feature = "bench")]
    let (cli_seed, feature_name) = cli_bench_args();
    // `cargo tune -- [seed] sheet [count]`: contact sheet of random roads, no window.
    #[cfg(feature = "bench")]
    if feature_name.as_deref() == Some("sheet") {
        let count = std::env::args()
            .skip(1)
            .skip_while(|a| a != "sheet")
            .nth(1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(24);
        let seed = cli_seed.unwrap_or(1);
        let out = env("MICROTOYS_SHEET").unwrap_or_else(|| "sheet.png".into());
        match track::contact_sheet(count, seed, &out) {
            Ok(seeds) => println!("saved {out}; tile seeds: {seeds:?}"),
            Err(e) => eprintln!("could not write {out}: {e}"),
        }
        return;
    }
    #[cfg(feature = "bench")]
    let feature = match feature_name.as_deref() {
        // No name: open on puddles. The features window switches the strip after that.
        // The map generator tuner has no strip, so the feature here is never shown.
        None => track::spec::PUDDLES,
        Some(name) if bench::is_mapgen(name) => track::spec::PUDDLES,
        Some(name) => bench::parse_feature(name).unwrap_or_else(|| {
            eprintln!(
                "Unknown feature {name}.\nUsage: cargo tune -- [seed] [feature]\nFeatures: {}",
                bench::feature_usage_list()
            );
            std::process::exit(1);
        }),
    };
    #[cfg(not(feature = "bench"))]
    let cli_seed = cli_seed();
    let seed = cli_seed
        .or_else(|| env("MICROTOYS_SEED").and_then(|s| s.parse().ok()))
        .unwrap_or(now);
    rand::srand(seed);

    paths::adopt_old_saves(&[career::SAVE_FILE, drivers::SAVE_FILE]);
    let mut game = Game::new();
    // The saved graphics settings, or a test of the computer on the first run. Screenshot runs
    // and the tuner keep the standard ones, so their pictures can be compared.
    if !cfg!(feature = "bench") && env("MICROTOYS_SHOT").is_none() && env("MICROTOYS_AA").is_none()
    {
        game.load_graphics();
    }
    apply_debug_start(&mut game);
    let mut app = App::new();
    let logs = bevy::log::LogPlugin {
        filter: "wgpu=error,naga=warn,bevy_egui::input=error".into(),
        ..default()
    };
    app.add_plugins(DefaultPlugins.set(window_plugin()).set(logs))
        .insert_resource(game);
    #[cfg(feature = "bench")]
    app.insert_resource(bench::BenchConfig { feature, seed });
    app.add_plugins(MicroToysPlugins).run();
}
