//! Screen layout, the `Hud` description of what to draw, and its pieces.

mod draw;
mod screens;

pub use draw::{hud, SplashImage};

use crate::career::CUPS;
use crate::gfx::Color;
use crate::track::SCREEN_W;
use bevy::prelude::*;

/// The showroom picture of the player's car at the top of the shop: top, width, height.
pub const PREVIEW: (f32, f32, f32) = (16.0, 480.0, 200.0);
/// How long the showroom celebrates a purchase (seconds).
pub const FLASH_TIME: f32 = 0.9;
pub const RACE_BTN: (f32, f32) = (340.0, 56.0); // size
pub const NEXT_BTN: (f32, f32, f32) = (380.0, 420.0, 60.0); // results screen button: y, w, h

/// Pause menu entries as (text y, text size): Resume, Options, Quit to main menu.
pub const PAUSE_ITEMS: [(f32, f32); 3] = [(440.0, 40.0), (495.0, 40.0), (550.0, 40.0)];

pub fn in_centered_rect(p: Vec2, y: f32, w: f32, h: f32) -> bool {
    let x = (SCREEN_W - w) / 2.0;
    p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h
}
/// Shop rows for the keyboard: the part slots, then the dials; the Race button comes after them
/// (row `TUNE_ROWS`).
pub const TUNE_ROWS: usize = crate::car::SLOTS + crate::car::DIALS;

/// Shop layout. The part slots are panels in two columns (width, height, column gap, row gap),
/// each holding one chip per option; the dials are sliders below them.
pub const PANEL: (f32, f32, f32, f32) = (492.0, 100.0, 16.0, 10.0);
pub const PANEL_Y: f32 = 232.0;
/// Chip size and gap inside a panel; the chips start this far below the panel's top.
pub const CHIP: (f32, f32, f32) = (152.0, 62.0, 8.0);
pub const CHIP_TOP: f32 = 30.0;
/// First dial row's top, the pitch between rows and a row's height.
pub const DIAL_Y: (f32, f32, f32) = (570.0, 50.0, 40.0);
/// The slider track runs from `DIAL_X.0` for `DIAL_X.1` pixels.
pub const DIAL_X: (f32, f32) = (330.0, 364.0);
pub const RACE_BTN_Y: f32 = 730.0;

/// Top-left corner of the panel of slot `s`.
pub fn panel_pos(s: usize) -> Vec2 {
    let x0 = (SCREEN_W - (2.0 * PANEL.0 + PANEL.2)) / 2.0;
    Vec2::new(
        x0 + (s % 2) as f32 * (PANEL.0 + PANEL.2),
        PANEL_Y + (s / 2) as f32 * (PANEL.1 + PANEL.3),
    )
}

/// Top-left corner of the chip for option `o` of slot `s`.
pub fn chip_pos(s: usize, o: usize) -> Vec2 {
    panel_pos(s) + Vec2::new(10.0 + o as f32 * (CHIP.0 + CHIP.2), CHIP_TOP)
}

/// Top of dial row `d`.
pub fn dial_y(d: usize) -> f32 {
    DIAL_Y.0 + DIAL_Y.1 * d as f32
}

/// X of notch `v` on a dial's track.
pub fn dial_notch_x(v: u32) -> f32 {
    DIAL_X.0 + DIAL_X.1 * v as f32 / crate::car::DIAL_MAX as f32
}

/// What the pointer is over in the shop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShopHit {
    /// Option `.1` of slot `.0`.
    Chip(usize, usize),
    /// Dial `.0`; the value is set when the pointer is on the track, at that notch.
    Dial(usize, Option<u32>),
    Race,
}

pub fn shop_hit(p: Vec2) -> Option<ShopHit> {
    for s in 0..crate::car::SLOTS {
        for o in 0..crate::car::OPTIONS {
            let c = chip_pos(s, o);
            if p.x >= c.x && p.x <= c.x + CHIP.0 && p.y >= c.y && p.y <= c.y + CHIP.1 {
                return Some(ShopHit::Chip(s, o));
            }
        }
    }
    for d in 0..crate::car::DIALS {
        let y = dial_y(d);
        if p.y >= y && p.y <= y + DIAL_Y.2 && p.x >= 40.0 && p.x <= SCREEN_W - 40.0 {
            let t = (p.x - (DIAL_X.0 - 14.0)) / (DIAL_X.1 + 28.0);
            let v = ((p.x - DIAL_X.0) / DIAL_X.1 * crate::car::DIAL_MAX as f32).round();
            let on_track = (0.0..=1.0).contains(&t);
            return Some(ShopHit::Dial(
                d,
                on_track.then(|| v.clamp(0.0, crate::car::DIAL_MAX as f32) as u32),
            ));
        }
    }
    in_centered_rect(p, RACE_BTN_Y, RACE_BTN.0, RACE_BTN.1).then_some(ShopHit::Race)
}

/// Main menu entries: text baseline of item `i` and the text size.
pub const MENU_Y: (f32, f32) = (440.0, 60.0); // first baseline, pitch
pub const MENU_SIZE: f32 = 44.0;

/// First baseline, pitch and text size for a menu of `n` entries: long lists (the key bindings)
/// are packed tighter to fit the screen.
pub fn menu_layout(n: usize, touch: bool) -> (f32, f32, f32) {
    if n > 6 {
        (420.0, 40.0, 30.0)
    } else if touch {
        // Fat buttons for fingers.
        (MENU_Y.0, TOUCH_PITCH, MENU_SIZE)
    } else {
        (MENU_Y.0, MENU_Y.1, MENU_SIZE)
    }
}

/// Pitch of the menu rows (main menu and pause menu) when touch controls are in use.
pub const TOUCH_PITCH: f32 = 80.0;

/// Which of the `n` menu entries is under the point, if any. With touch, every entry owns its whole
/// row (no gaps between rows) and is wider, so a finger cannot miss.
pub fn menu_hit(p: Vec2, n: usize, touch: bool) -> Option<usize> {
    let (y0, pitch, size) = menu_layout(n, touch);
    (0..n).find(|&i| {
        let y = y0 + pitch * i as f32;
        if touch {
            (p.y - (y - size * 0.25)).abs() <= pitch / 2.0 && (p.x - SCREEN_W / 2.0).abs() < 380.0
        } else {
            p.y >= y - size * 0.8
                && p.y <= y + size * 0.3
                && (p.x - SCREEN_W / 2.0).abs() < 300.0
        }
    })
}

/// Pause menu entries (text baseline, size): spaced out for fingers when touch is in use.
pub fn pause_items(touch: bool) -> [(f32, f32); 3] {
    if touch {
        [(450.0, 44.0), (530.0, 44.0), (610.0, 44.0)]
    } else {
        PAUSE_ITEMS
    }
}

/// Which pause menu entry is under the point, if any.
pub fn pause_hit(p: Vec2, touch: bool) -> Option<usize> {
    pause_items(touch).iter().position(|&(y, size)| {
        if touch {
            (p.y - (y - size * 0.25)).abs() <= TOUCH_PITCH / 2.0 && (p.x - SCREEN_W / 2.0).abs() < 380.0
        } else {
            p.y >= y - size * 0.8 && p.y <= y + size * 0.3 && (p.x - SCREEN_W / 2.0).abs() < 260.0
        }
    })
}

pub const MENU_ITEMS: [&str; 6] = [
    "Quick Play",
    "Career",
    "Multiplayer",
    "Options",
    "Help",
    "Quit",
];
pub const HELP_LINES: [&str; 6] = [
    "Up / W: gas",
    "Left / Right or A / D: steer",
    "Down / S / Ctrl: brake, then reverse",
    "Right Shift (arrows) / Left Shift (WASD): nitro   = / - (arrows) or E / Q (WASD): zoom   Esc: pause",
    "Gamepad: A or RT gas, B or LT brake, Y nitro,",
    "stick or d-pad steer, bumpers zoom, Start pause",
];
/// A car-choice panel (garage and split screen): its width and the pitch of its rows. The rows
/// are the `Livery` fields, then a final button (Continue / Ready).
pub const LIVERY_PANEL: (f32, f32) = (412.0, 52.0);
/// Number of editable rows in a panel (the `Livery` fields).
pub const LIVERY_ROWS: usize = crate::car::LIVERY_FIELDS;
/// The garage's panel: left edge and the top of its first row.
pub const GARAGE_PANEL: (f32, f32) = ((SCREEN_W - LIVERY_PANEL.0) / 2.0, 340.0);
/// The split-screen car choice: the picture (top, width, height) and the top of the panels' rows.
pub const SPLIT_PREVIEW: (f32, f32, f32) = (16.0, 840.0, 350.0);
pub const SPLIT_TOP: f32 = 440.0;

/// Left edge of player `p`'s panel on the split-screen car choice.
pub fn split_panel_x(p: usize) -> f32 {
    (SCREEN_W - SPLIT_PREVIEW.1) / 2.0 + p as f32 * SPLIT_PREVIEW.1 / 2.0 + 4.0
}

/// What the point is over in the car-choice panel at (`x`, `top`): (row, direction), where row
/// `LIVERY_ROWS` is the final button and the direction is -1 on the left half of a row's value and
/// +1 on the right.
pub fn panel_hit(p: Vec2, x: f32, top: f32) -> Option<(usize, i32)> {
    if p.x < x + 8.0 || p.x > x + LIVERY_PANEL.0 - 8.0 {
        return None;
    }
    let row = ((p.y - top) / LIVERY_PANEL.1).floor();
    if !(0.0..=LIVERY_ROWS as f32).contains(&row) || p.y - top - row * LIVERY_PANEL.1 > LIVERY_PANEL.1 - 6.0 {
        return None;
    }
    let dir = if p.x < x + 8.0 + 108.0 + 140.0 { -1 } else { 1 };
    Some((row as usize, if row as usize == LIVERY_ROWS { 1 } else { dir }))
}

/// The online lobby's car panel: left edge and the top of its first row. The player list stands
/// to its right, and the picture of everyone's cars (`SPLIT_PREVIEW`) is above both.
pub const LOBBY_PANEL: (f32, f32) = ((SCREEN_W - SPLIT_PREVIEW.1) / 2.0, SPLIT_TOP);

/// `panel_hit` for the online lobby.
pub fn lobby_hit(p: Vec2) -> Option<(usize, i32)> {
    panel_hit(p, LOBBY_PANEL.0, LOBBY_PANEL.1)
}

/// `panel_hit` for the garage.
pub fn garage_hit(p: Vec2) -> Option<(usize, i32)> {
    panel_hit(p, GARAGE_PANEL.0, GARAGE_PANEL.1)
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
/// Touch steering styles (Options > Touch) and a line explaining each.
pub const STEER_STYLES: [&str; 2] = ["Wheel", "Direction"];
pub const STEER_HINTS: [&str; 2] = [
    "Lean left or right to steer; the car always drives",
    "Push the way you want to go; the car turns to it and drives while pushed",
];
/// Touch joystick styles (Options > Touch) and a line explaining each.
pub const STICK_STYLES: [&str; 2] = ["Floating", "Fixed"];
pub const STICK_HINTS: [&str; 2] = [
    "Appears under your left thumb wherever you touch",
    "Always in the bottom left corner",
];
/// Options > Graphics: how far (pixels of driving, per car) tyre tracks stay on the road. Lower
/// is cheaper to draw on slower computers. Adjusted in steps of `TRACK_DIST_STEP`.
pub const TRACK_DIST_MIN: u32 = 0;
pub const TRACK_DIST_MAX: u32 = 30000;
pub const TRACK_DIST_STEP: u32 = 1000;
pub const TRACK_DIST_DEFAULT: u32 = 12000;
/// Options > Graphics: anti-aliasing (MSAA) levels; the index is `Game::aa`.
/// Options > Graphics: the adjustable rows (preset, effects, tyre tracks, anti-aliasing, v-sync);
/// "Back" follows them.
pub const GRAPHICS_ROWS: usize = 5;
/// How many particles to keep (spray, dust, splats, smears), and the share of the full amount.
pub const EFFECT_LEVELS: [&str; 3] = ["Full", "Reduced", "Minimal"];
pub const EFFECT_DETAIL: [f32; 3] = [1.0, 0.4, 0.1];
/// Graphics presets for slower devices, and what each sets: (tyre track distance, effects level).
pub const PRESETS: [&str; 3] = ["Normal", "Fast", "Fastest"];
pub const PRESET_VALUES: [(u32, usize); 3] = [(TRACK_DIST_DEFAULT, 0), (4000, 1), (0, 2)];
/// Automatic graphics: seconds ignored after start-up, the length of each frame-rate sample, and
/// the average frame time (seconds) above which the next lighter preset is applied (under 40 fps).
pub const AUTO_WARMUP: f32 = 3.0;
pub const AUTO_WINDOW: f32 = 3.0;
pub const AUTO_SLOW_FRAME: f32 = 1.0 / 40.0;
pub const AA_MODES: [&str; 3] = ["Off", "2x", "4x"];
pub const DISPLAY_MODES: [&str; 3] = ["Windowed", "Borderless Fullscreen", "Exclusive Fullscreen"];

/// What to show on top of the scene.
pub enum Hud {
    Dim(f32),
    /// The game icon, big in the middle of the window (start-up splash).
    Splash,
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
        /// Offset of the button's centre from the middle of the window.
        dx: f32,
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
    /// A rounded box with optional border, and lines of text inside it, stacked and centred
    /// vertically. `align` is -1 / 0 / 1 for left / centre / right. `x`,`y` is the top-left corner.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Color,
        border: Option<(Color, f32)>,
        radius: f32,
        align: i32,
        lines: Vec<(String, f32, Color)>,
    },
    /// The showroom picture of the player's car, centred horizontally, top at `y`, with an optional
    /// caption along its bottom.
    Preview {
        y: f32,
        w: f32,
        h: f32,
        caption: Option<(String, Color)>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shop_item_hits_itself() {
        use crate::car::{DIALS, DIAL_MAX, OPTIONS, SLOTS};
        for s in 0..SLOTS {
            for o in 0..OPTIONS {
                let c = chip_pos(s, o) + Vec2::new(CHIP.0, CHIP.1) / 2.0;
                assert_eq!(shop_hit(c), Some(ShopHit::Chip(s, o)));
            }
        }
        for d in 0..DIALS {
            let y = dial_y(d) + DIAL_Y.2 / 2.0;
            for v in 0..=DIAL_MAX {
                assert_eq!(
                    shop_hit(Vec2::new(dial_notch_x(v), y)),
                    Some(ShopHit::Dial(d, Some(v)))
                );
            }
            assert_eq!(shop_hit(Vec2::new(100.0, y)), Some(ShopHit::Dial(d, None)));
        }
        let go = Vec2::new(SCREEN_W / 2.0, RACE_BTN_Y + 10.0);
        assert_eq!(shop_hit(go), Some(ShopHit::Race));
        assert_eq!(shop_hit(Vec2::new(2.0, 2.0)), None);
    }

    #[test]
    fn shop_fits_on_screen_without_overlap() {
        use crate::car::{DIALS, OPTIONS, SLOTS};
        let last = chip_pos(SLOTS - 1, OPTIONS - 1);
        assert!(last.x + CHIP.0 <= SCREEN_W && last.y + CHIP.1 < dial_y(0));
        assert!(
            chip_pos(0, OPTIONS - 1).x + CHIP.0 < panel_pos(1).x + 2.0,
            "chips stay inside their panel"
        );
        assert!(dial_y(DIALS - 1) + DIAL_Y.2 < RACE_BTN_Y);
        assert!(
            RACE_BTN_Y + RACE_BTN.1 + 40.0 < 896.0,
            "hint under the button fits"
        );
    }

    #[test]
    fn every_garage_row_hits_itself() {
        let (x, top) = GARAGE_PANEL;
        for i in 0..=LIVERY_ROWS {
            let y = top + LIVERY_PANEL.1 * i as f32 + 20.0;
            let want = |d| Some((i, if i == LIVERY_ROWS { 1 } else { d }));
            assert_eq!(garage_hit(Vec2::new(x + 100.0, y)), want(-1));
            assert_eq!(garage_hit(Vec2::new(x + LIVERY_PANEL.0 - 40.0, y)), want(1));
        }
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
            assert_eq!(menu_hit(p, n, false), Some(i));
        }
        assert_eq!(menu_hit(Vec2::new(2.0, 2.0), n, false), None);
    }

    #[test]
    fn touch_rows_have_no_gaps() {
        let n = MENU_ITEMS.len();
        let (y0, pitch, _) = menu_layout(n, true);
        for i in 0..n {
            for dy in [-30.0, 0.0, 30.0] {
                let p = Vec2::new(SCREEN_W / 2.0 + 350.0, y0 + pitch * i as f32 - 11.0 + dy);
                assert_eq!(menu_hit(p, n, true), Some(i));
            }
        }
        assert_eq!(pause_hit(Vec2::new(SCREEN_W / 2.0, 535.0), true), Some(1));
    }
}
