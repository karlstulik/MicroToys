//! Screen layout, the `Hud` description of what to draw, and its pieces.

mod draw;
mod icons;
mod screens;

pub use draw::hud;
pub use icons::{icon_image, Icons};

use crate::car::UPGRADE_COUNT;
use crate::career::CUPS;
use crate::gfx::Color;
use crate::track::SCREEN_W;
use bevy::prelude::*;

pub const CARD_W: f32 = 214.0;
pub const CARD_H: f32 = 220.0;
pub const CARD_GAP: f32 = 20.0;
/// The showroom picture of the player's car at the top of the shop: top, width, height.
pub const PREVIEW: (f32, f32, f32) = (40.0, 480.0, 200.0);
/// How long the showroom celebrates a purchase (seconds).
pub const FLASH_TIME: f32 = 0.9;
/// Shop grid: 4 columns by 2 rows; the Race button is item `UPGRADE_COUNT`.
pub const SHOP_COLS: usize = 4;
pub const GRID_Y: f32 = 290.0;
pub const RACE_BTN: (f32, f32) = (340.0, 60.0); // size
pub const NEXT_BTN: (f32, f32, f32) = (380.0, 420.0, 60.0); // results screen button: y, w, h

/// Pause menu entries as (text y, text size): Resume, Quit to main menu.
pub const PAUSE_ITEMS: [(f32, f32); 2] = [(440.0, 40.0), (495.0, 40.0)];

pub fn in_centered_rect(p: Vec2, y: f32, w: f32, h: f32) -> bool {
    let x = (SCREEN_W - w) / 2.0;
    p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h
}
pub const RACE_BTN_Y: f32 = GRID_Y + 2.0 * CARD_H + CARD_GAP + 20.0;

/// Top-left corner of upgrade card `i` in the grid.
pub fn card_pos(i: usize) -> Vec2 {
    let n = SHOP_COLS as f32;
    let x0 = (SCREEN_W - (n * CARD_W + (n - 1.0) * CARD_GAP)) / 2.0;
    Vec2::new(
        x0 + (i % SHOP_COLS) as f32 * (CARD_W + CARD_GAP),
        GRID_Y + (i / SHOP_COLS) as f32 * (CARD_H + CARD_GAP),
    )
}

/// Which shop item (0..=UPGRADE_COUNT) is under the point, if any.
pub fn shop_hit(p: Vec2) -> Option<usize> {
    for i in 0..UPGRADE_COUNT {
        let c = card_pos(i);
        if p.x >= c.x && p.x <= c.x + CARD_W && p.y >= c.y && p.y <= c.y + CARD_H {
            return Some(i);
        }
    }
    in_centered_rect(p, RACE_BTN_Y, RACE_BTN.0, RACE_BTN.1).then_some(UPGRADE_COUNT)
}

/// Main menu entries: text baseline of item `i` and the text size.
pub const MENU_Y: (f32, f32) = (440.0, 60.0); // first baseline, pitch
pub const MENU_SIZE: f32 = 44.0;

/// Which of the `n` menu entries is under the point, if any.
pub fn menu_hit(p: Vec2, n: usize) -> Option<usize> {
    (0..n).find(|&i| {
        let y = MENU_Y.0 + MENU_Y.1 * i as f32;
        p.y >= y - MENU_SIZE * 0.8
            && p.y <= y + MENU_SIZE * 0.3
            && (p.x - SCREEN_W / 2.0).abs() < 300.0
    })
}

pub const MENU_ITEMS: [&str; 5] = ["Quick Play", "Career", "Options", "Help", "Quit"];
pub const HELP_LINES: [&str; 6] = [
    "Up / W: gas",
    "Left / Right or A / D: steer",
    "Down / S / Ctrl: brake, then reverse",
    "Shift: nitro   E / Q: zoom   Esc: pause",
    "Gamepad: A or RT gas, B or LT brake, Y nitro,",
    "stick or d-pad steer, bumpers zoom, Start pause",
];
/// Garage rows: baseline of the first and the pitch, text size, and the Continue button's top.
pub const GARAGE_Y: (f32, f32) = (372.0, 50.0);
pub const GARAGE_SIZE: f32 = 36.0;
pub const GARAGE_BTN_Y: f32 = 680.0;
/// Number of editable rows in the garage (the `Livery` fields).
pub const LIVERY_ROWS: usize = crate::car::LIVERY_FIELDS;

/// What the point is over in the garage: (row, direction), where row `LIVERY_ROWS` is the
/// Continue button and the direction is -1 on the left half of a row and +1 on the right.
pub fn garage_hit(p: Vec2) -> Option<(usize, i32)> {
    let dir = if p.x < SCREEN_W / 2.0 { -1 } else { 1 };
    for i in 0..LIVERY_ROWS {
        let y = GARAGE_Y.0 + GARAGE_Y.1 * i as f32;
        if p.y >= y - GARAGE_SIZE * 0.8
            && p.y <= y + GARAGE_SIZE * 0.3
            && (p.x - SCREEN_W / 2.0).abs() < 330.0
        {
            return Some((i, dir));
        }
    }
    in_centered_rect(p, GARAGE_BTN_Y, RACE_BTN.0, RACE_BTN.1).then_some((LIVERY_ROWS, 1))
}

pub const CUP_ROW_Y: f32 = 272.0;
pub const CUP_ROW: (f32, f32, f32) = (112.0, 760.0, 98.0); // pitch, w, h
pub const CUP_BACK_Y: f32 = 740.0;

pub fn cup_hit(p: Vec2) -> Option<usize> {
    for i in 0..CUPS.len() {
        if in_centered_rect(p, CUP_ROW_Y + i as f32 * CUP_ROW.0, CUP_ROW.1, CUP_ROW.2) {
            return Some(i);
        }
    }
    in_centered_rect(p, CUP_BACK_Y, 400.0, 56.0).then_some(CUPS.len())
}
pub const DIFFICULTIES: [&str; 3] = ["Easy", "Normal", "Hard"];
/// Touch joystick styles (Options > Controls) and a line explaining each.
pub const STICK_STYLES: [&str; 2] = ["Floating", "Fixed"];
pub const STICK_HINTS: [&str; 2] = [
    "Appears under your left thumb wherever you touch",
    "Always in the bottom left corner",
];
pub const DISPLAY_MODES: [&str; 3] = ["Windowed", "Borderless Fullscreen", "Exclusive Fullscreen"];

/// What to show on top of the scene.
pub enum Hud {
    Dim(f32),
    /// Text centred across the window with its baseline at `y`.
    CenterAt {
        s: String,
        y: f32,
        size: f32,
        col: Color,
    },
    /// Text with its baseline at (x, y), like a classic 2D draw call.
    Text {
        s: String,
        x: f32,
        y: f32,
        size: f32,
        col: Color,
    },
    /// Text centred across the window at a fixed height.
    Center {
        s: String,
        size: f32,
    },
    /// A big filled button centred horizontally, top at `y`. Brighter with a white border when selected.
    Button {
        y: f32,
        w: f32,
        h: f32,
        label: String,
        col: Color,
        selected: bool,
    },
    /// Marketing banner of career cup `cup`, top at `y`. `best` is the best finishing rank (0 = none).
    Banner {
        y: f32,
        cup: usize,
        open: bool,
        best: u32,
        selected: bool,
    },
    /// The showroom picture of the player's car, centred horizontally, top at `y`, with an optional
    /// caption along its bottom.
    Preview {
        y: f32,
        w: f32,
        h: f32,
        caption: Option<(String, Color)>,
    },
    /// A shop card for one upgrade: logo, name, level pips and price. `x`,`y` is the top-left corner.
    Card {
        x: f32,
        y: f32,
        icon: usize,
        key: String,
        title: String,
        level: u32,
        price: String,
        col: Color,
        can_buy: bool,
        selected: bool,
    },
}

pub const SHOP_NAMES: [&str; UPGRADE_COUNT] = [
    "Acceleration",
    "Top Speed",
    "Tires",
    "Nitro",
    "Suspension",
    "Armor",
    "Boost",
    "Traction",
];

pub const UPGRADE_COLORS: [Color; UPGRADE_COUNT] = [
    Color::new(0.30, 0.85, 0.35, 1.0),
    Color::new(0.35, 0.65, 1.0, 1.0),
    Color::new(1.0, 0.75, 0.2, 1.0),
    Color::new(1.0, 0.40, 0.25, 1.0),
    Color::new(0.75, 0.50, 1.0, 1.0),
    Color::new(0.72, 0.78, 0.88, 1.0),
    Color::new(0.30, 0.90, 0.90, 1.0),
    Color::new(0.85, 0.60, 0.35, 1.0),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shop_card_hits_itself() {
        for i in 0..UPGRADE_COUNT {
            let centre = card_pos(i) + Vec2::new(CARD_W, CARD_H) / 2.0;
            assert_eq!(shop_hit(centre), Some(i));
        }
        let race = Vec2::new(SCREEN_W / 2.0, RACE_BTN_Y + RACE_BTN.1 / 2.0);
        assert_eq!(shop_hit(race), Some(UPGRADE_COUNT));
        assert_eq!(shop_hit(Vec2::new(1.0, 1.0)), None);
    }

    #[test]
    fn shop_cards_fit_on_screen_without_overlap() {
        for i in 0..UPGRADE_COUNT {
            let p = card_pos(i);
            assert!(
                p.x >= 0.0 && p.x + CARD_W <= SCREEN_W,
                "card {i} off screen"
            );
            for j in i + 1..UPGRADE_COUNT {
                let q = card_pos(j);
                let apart = (p.x - q.x).abs() >= CARD_W || (p.y - q.y).abs() >= CARD_H;
                assert!(apart, "cards {i} and {j} overlap");
            }
        }
    }

    #[test]
    fn every_garage_row_hits_itself() {
        for i in 0..LIVERY_ROWS {
            let y = GARAGE_Y.0 + GARAGE_Y.1 * i as f32 - GARAGE_SIZE * 0.3;
            assert_eq!(
                garage_hit(Vec2::new(SCREEN_W / 2.0 - 100.0, y)),
                Some((i, -1))
            );
            assert_eq!(
                garage_hit(Vec2::new(SCREEN_W / 2.0 + 100.0, y)),
                Some((i, 1))
            );
        }
        let go = Vec2::new(SCREEN_W / 2.0, GARAGE_BTN_Y + 10.0);
        assert_eq!(garage_hit(go), Some((LIVERY_ROWS, 1)));
        assert_eq!(garage_hit(Vec2::new(2.0, 2.0)), None);
    }

    #[test]
    fn every_cup_row_hits_itself() {
        for i in 0..CUPS.len() {
            let p = Vec2::new(
                SCREEN_W / 2.0,
                CUP_ROW_Y + i as f32 * CUP_ROW.0 + CUP_ROW.2 / 2.0,
            );
            assert_eq!(cup_hit(p), Some(i));
        }
        let back = Vec2::new(SCREEN_W / 2.0, CUP_BACK_Y + 10.0);
        assert_eq!(cup_hit(back), Some(CUPS.len()));
        assert_eq!(cup_hit(Vec2::new(2.0, 2.0)), None);
    }

    #[test]
    fn every_menu_item_hits_itself() {
        let n = MENU_ITEMS.len();
        for i in 0..n {
            let p = Vec2::new(
                SCREEN_W / 2.0,
                MENU_Y.0 + MENU_Y.1 * i as f32 - MENU_SIZE * 0.3,
            );
            assert_eq!(menu_hit(p, n), Some(i));
        }
        assert_eq!(menu_hit(Vec2::new(2.0, 2.0), n), None);
    }
}
