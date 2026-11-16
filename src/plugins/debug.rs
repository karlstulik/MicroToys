//! Debug helpers driven by `MICROTOYS_*` environment variables (see CLAUDE.md).

use super::Frame;
use crate::car::{Upgrades, MAX_LEVEL, UPGRADE_COUNT};
use crate::career::Career;
use crate::game::{Game, Page, State};
use crate::ui::FLASH_TIME;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};

/// An environment variable, if set and valid Unicode.
pub fn env(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        // MICROTOYS_SHOT=<file.png> saves a screenshot after MICROTOYS_FRAMES frames (default 60)
        // and quits.
        if let Some(path) = env("MICROTOYS_SHOT") {
            app.insert_resource(Shot {
                path,
                frame: env("MICROTOYS_FRAMES")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(60),
            })
            .add_systems(Update, shot.in_set(Frame::Debug));
        }
    }
}

/// Screenshot request.
#[derive(Resource)]
struct Shot {
    path: String,
    frame: u32,
}

fn shot(mut commands: Commands, cfg: Res<Shot>, mut frame: Local<u32>) {
    *frame += 1;
    if *frame == cfg.frame {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(cfg.path.clone()));
    }
    if *frame == cfg.frame + 30 {
        std::process::exit(0);
    }
}

/// Debug start-ups: MICROTOYS_START=career|menu|help|shop|race|results|cupresults jumps straight to
/// that screen, MICROTOYS_BUY=i replays the purchase animation in the shop, and MICROTOYS_LEVEL=n
/// gives the player's car every upgrade at level n.
pub fn apply_debug_start(game: &mut Game) {
    match env("MICROTOYS_START").as_deref() {
        Some("career") => game.new_career(),
        Some("help") => {
            game.menu_open = true;
            game.page = Page::Help;
        }
        Some("menu") => {
            game.menu_open = true;
            game.page = Page::Career;
            game.save_exists = Career::exists();
            game.save_info = game.save_summary();
        }
        Some("shop") => {
            game.new_career();
            game.career.active = Some(0);
            game.money = 5000;
            game.state = State::Shop;
            // MICROTOYS_BUY=i shows the purchase animation for upgrade i.
            if let Some(i) = env("MICROTOYS_BUY")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&i| i < UPGRADE_COUNT)
            {
                game.upgrades.add(i);
                game.shop_last = i;
                game.shop_flash = FLASH_TIME;
            }
        }
        Some("race") => {
            game.new_career();
            game.career.active = Some(0);
            game.start_race();
        }
        Some("results") | Some("cupresults") => {
            game.new_career();
            game.career.active = Some(0);
            game.career.race = 1;
            game.career.points = [16, 12, 6, 3];
            game.cars[0].place = Some(2);
            game.last_prize = 600;
            game.state = State::Results;
            if env("MICROTOYS_START").as_deref() == Some("cupresults") {
                game.career.race = 3;
                game.finish_cup();
            }
        }
        _ => {}
    }
    // Debug: MICROTOYS_DIRT=0..1 covers the player's car in mud.
    if let Some(d) = env("MICROTOYS_DIRT").and_then(|s| s.parse::<f32>().ok()) {
        for car in game.cars.iter_mut() {
            car.dirt = d.clamp(0.0, 1.0);
        }
    }
    // Debug: MICROTOYS_LEVEL=n gives the player's car every upgrade at level n (to see the visuals).
    if let Some(n) = env("MICROTOYS_LEVEL").and_then(|s| s.parse::<u32>().ok()) {
        game.upgrades = Upgrades::from_array([n.min(MAX_LEVEL); UPGRADE_COUNT]);
    }
    // Debug: MICROTOYS_UPGRADES=a,b,c,... sets individual levels in shop order (accel, top speed,
    // tires, nitro, suspension, armor, boost, traction); missing or invalid entries are left alone.
    if let Some(list) = env("MICROTOYS_UPGRADES") {
        let mut a = game.upgrades.to_array();
        for (slot, s) in a.iter_mut().zip(list.split(',')) {
            if let Ok(n) = s.trim().parse::<u32>() {
                *slot = n.min(MAX_LEVEL);
            }
        }
        game.upgrades = Upgrades::from_array(a);
    }
    if env("MICROTOYS_LEVEL").is_some() || env("MICROTOYS_UPGRADES").is_some() {
        if let Some(car) = game.cars.first_mut() {
            car.upgrades = game.upgrades;
        }
    }
}
