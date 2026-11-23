//! Debug helpers driven by `MICROTOYS_*` environment variables (see CLAUDE.md).

use super::Frame;
use crate::car::{OPTIONS, SLOTS};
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

/// Debug start-ups: MICROTOYS_START=career|calendar|event|split|title|main|multiplayer|menu|controls|graphics|help|shop|race|results|cupresults jumps straight to
/// that screen, MICROTOYS_BUY=i replays the purchase animation in the shop, and MICROTOYS_LEVEL=n
/// gives the player's car every upgrade at level n.
pub fn apply_debug_start(game: &mut Game) {
    // MICROTOYS_AA=0|1|2 starts with anti-aliasing off / 2x / 4x.
    if let Some(a) = env("MICROTOYS_AA").and_then(|s| s.parse::<usize>().ok()) {
        game.aa = a.min(2);
    }
    match env("MICROTOYS_START").as_deref() {
        Some("career") => game.new_career(),
        // The career dashboard with the calendar, or the first listed event's dialog, open.
        Some("calendar") => {
            game.new_career();
            game.cal_open = true;
        }
        Some("event") => {
            game.new_career();
            let tier = game.player_tier();
            game.ev_dialog = game.career.sorted_events(tier).first().copied();
        }
        Some("split") => {
            game.new_split();
            if env("MICROTOYS_AUTO").is_some() {
                game.split_ready = [true; 2];
                game.start_race();
            }
        }
        Some("multiplayer") => {
            game.menu_open = true;
            game.page = Page::Multiplayer;
            game.menu = Some(0);
        }
        Some("help") => {
            game.menu_open = true;
            game.page = Page::Help;
        }
        Some("controls") => {
            game.menu_open = true;
            game.page = Page::Controls;
            game.menu = Some(0);
        }
        Some("graphics") => {
            game.menu_open = true;
            game.page = Page::Graphics;
            game.menu = Some(0);
        }
        Some("main") => {
            game.menu_open = true;
            game.page = Page::Main;
        }
        Some("menu") => {
            game.menu_open = true;
            game.page = Page::Career;
            game.save_exists = Career::exists();
            game.save_info = game.save_summary();
        }
        Some("garage") => {
            game.new_career();
            game.money = 5000;
            game.open_garage();
            // MICROTOYS_TAB=n: own a car and show shop tab n (0 upgrades, 1 tuning, 3 paint).
            if let Some(t) = env("MICROTOYS_TAB").and_then(|s| s.parse::<usize>().ok()) {
                game.career.fleet.push([0; crate::car::LIVERY_FIELDS + crate::car::TUNE_FIELDS]);
                game.shop_tab = t;
                game.shop_row = if t == 2 { 6 } else { 0 };
            }
        }
        Some("shop") => {
            game.new_career();
            game.career.active = Some(0);
            game.money = 5000;
            game.open_shop();
            // MICROTOYS_BUY=i shows the purchase animation for slot i (its second extra part).
            if let Some(i) = env("MICROTOYS_BUY")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&i| i < SLOTS)
            {
                game.tune.buy(i, OPTIONS - 1);
                game.tune_view[i] = OPTIONS - 1;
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
            game.race_order = vec![1, 0, 2, 3];
            game.last_prize = 600;
            game.state = State::Results;
            if env("MICROTOYS_START").as_deref() == Some("cupresults") {
                game.career.race = 3;
                game.finish_cup();
            }
        }
        _ => {}
    }
    // The menu screens (and `title`, the press-any-key screen) start without the icon splash.
    if let Some("main" | "menu" | "help" | "controls" | "graphics" | "multiplayer" | "title") =
        env("MICROTOYS_START").as_deref()
    {
        game.splash = false;
    }
    // Debug: MICROTOYS_DIRT=0..1 covers the player's car in mud.
    if let Some(d) = env("MICROTOYS_DIRT").and_then(|s| s.parse::<f32>().ok()) {
        for car in game.cars.iter_mut() {
            car.dirt = d.clamp(0.0, 1.0);
        }
    }
    // Debug: MICROTOYS_LEVEL=n fits part n (0 stock, 1, 2) in every slot (to see the visuals).
    if let Some(n) = env("MICROTOYS_LEVEL").and_then(|s| s.parse::<usize>().ok()) {
        for slot in 0..SLOTS {
            game.tune.buy(slot, n.min(OPTIONS - 1));
        }
    }
    // Debug: MICROTOYS_PARTS=a,b,c,... fits an option in each slot in shop order (engine, tyres,
    // suspension, aero, body, nitro); missing or invalid entries are left alone.
    if let Some(list) = env("MICROTOYS_PARTS") {
        for (slot, s) in list.split(',').enumerate().take(SLOTS) {
            if let Ok(n) = s.trim().parse::<usize>() {
                game.tune.buy(slot, n.min(OPTIONS - 1));
            }
        }
    }
    if env("MICROTOYS_LEVEL").is_some() || env("MICROTOYS_PARTS").is_some() {
        game.tune_view = game.tune.fitted.map(|f| f as usize);
        let tune = game.tune;
        if let Some(car) = game.cars.first_mut() {
            tune.apply(car);
        }
    }
}
