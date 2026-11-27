//! Screen layout, the `Hud` description of what to draw, and its pieces.

mod draw;
mod screens;
mod widgets;

pub use draw::{hud, SplashImage};

use crate::gfx::Color;
use crate::track::UI_W;
use bevy::prelude::*;

/// The showroom picture of the player's car at the top of the shop: top, width, height.
pub const PREVIEW: (f32, f32, f32) = (16.0, 480.0, 200.0);
/// How long the showroom celebrates a purchase (seconds).
pub const FLASH_TIME: f32 = 0.9;
pub const RACE_BTN: (f32, f32) = (340.0, 56.0); // size
/// The shop's Back button (to the cup dashboard), left of the Race button: size and the offset of
/// its centre from the middle of the window.
pub const BACK_BTN: (f32, f32, f32) = (160.0, 56.0, -270.0);
pub const NEXT_BTN: (f32, f32, f32) = (380.0, 420.0, 60.0); // results screen button: y, w, h
/// The shop's Hide / Show menu button (x, y, w, h), bottom right above the rivals strip. Hidden,
/// the shop's panels go away so the next track shows undimmed behind them.
pub const MENU_BTN: (f32, f32, f32, f32) = (UI_W - 12.0 - 200.0, 764.0, 200.0, 30.0);

/// Whether `p` is on the shop's Hide / Show menu button.
pub fn on_menu_btn(p: Vec2) -> bool {
    let (x, y, w, h) = MENU_BTN;
    p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h
}

/// Pause menu entries as (text y, text size): Resume, Options, Quit to main menu.
pub const PAUSE_ITEMS: [(f32, f32); 3] = [(440.0, 40.0), (495.0, 40.0), (550.0, 40.0)];

pub fn in_centered_rect(p: Vec2, y: f32, w: f32, h: f32) -> bool {
    let x = (UI_W - w) / 2.0;
    p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h
}
/// Shop categories on the carousel: one per part slot. The tuning dials are the other tab.
pub const CATS: usize = crate::car::SLOTS;
/// The shop's parent selector: "Upgrades" (carousel and options), "Tuning" (the dials), "Cars"
/// (buy a car, switch between the ones you own) and "Paint".
pub const TABS: [&str; 4] = ["UPGRADES", "TUNING", "CARS", "PAINT"];
/// The tab buttons, left to right (indices into `TABS`). Every shop has the same ones.
pub const SHOWN_TABS: [usize; 4] = [2, 0, 1, 3];
/// Paint tab: the editable rows (the `Livery` fields after the design), where their values start,
/// and the spacing of the colour swatches.
pub const PAINT_ROWS: usize = crate::car::LIVERY_FIELDS - 1;
pub const PAINT_X: (f32, f32) = (260.0, 40.0);
/// Tab card size and the gap between tabs; the row of tabs starts at `TAB_Y`.
pub const TAB_SIZE: (f32, f32) = (235.0, 48.0);
pub const TAB_GAP: f32 = 14.0;
pub const TAB_Y: f32 = 228.0;
/// The parent card under the tabs that holds the chosen tab's content: top and height.
pub const PANEL_Y: f32 = 288.0;
pub const PANEL_H: f32 = 346.0;

/// Rectangle (x, y, w, h) of tab button `t`, counted from the left.
pub fn tab_rect(t: usize) -> (f32, f32, f32, f32) {
    let n = SHOWN_TABS.len() as f32;
    let total = n * TAB_SIZE.0 + (n - 1.0) * TAB_GAP;
    (
        (UI_W - total) / 2.0 + t as f32 * (TAB_SIZE.0 + TAB_GAP),
        TAB_Y,
        TAB_SIZE.0,
        TAB_SIZE.1,
    )
}
/// Shop rows for the keyboard: the part slots, then the dials; the Race button comes after them
/// (row `TUNE_ROWS`). `Game::shop_sel` names what the cursor is on in these terms.
pub const TUNE_ROWS: usize = crate::car::SLOTS + crate::car::DIALS;

/// Carousel: top, the middle card's size and the side cards' size, and the gap between cards.
pub const CAROUSEL_Y: f32 = 304.0;
pub const CAR_MID: (f32, f32) = (340.0, 92.0);
pub const CAR_SIDE: (f32, f32) = (210.0, 66.0);
pub const CAR_GAP: f32 = 16.0;
/// Top of the dots under the carousel.
pub const DOTS_Y: f32 = 408.0;
/// The option cards below the carousel: top and height (width and gap are in `OPTION_CARD`).
pub const CONTENT_Y: f32 = 430.0;
pub const CONTENT_H: f32 = 190.0;
/// Option card: width and gap.
pub const OPTION_CARD: (f32, f32) = (316.0, 14.0);
/// First dial row's top, the pitch between rows and a row's height.
pub const DIAL_Y: (f32, f32, f32) = (304.0, 44.0, 36.0);
/// The slider track runs from `DIAL_X.0` for `DIAL_X.1` pixels.
pub const DIAL_X: (f32, f32) = (430.0, 300.0);
pub const RACE_BTN_Y: f32 = 700.0;
/// Rectangle (x, y, w, h) of the carousel card `off` places from the middle one (-1, 0, 1).
pub fn carousel_rect(off: i32) -> (f32, f32, f32, f32) {
    let cy = CAROUSEL_Y + CAR_MID.1 / 2.0;
    if off == 0 {
        return ((UI_W - CAR_MID.0) / 2.0, CAROUSEL_Y, CAR_MID.0, CAR_MID.1);
    }
    let x = if off < 0 {
        (UI_W - CAR_MID.0) / 2.0 - CAR_GAP - CAR_SIDE.0
    } else {
        (UI_W + CAR_MID.0) / 2.0 + CAR_GAP
    };
    (x, cy - CAR_SIDE.1 / 2.0, CAR_SIDE.0, CAR_SIDE.1)
}

/// The Cars carousel: each card holds a picture of its own rotating car (a slice of the showroom
/// image, `CAR_PIC_ASPECT` wide per high) with the name and price in a strip under it.
pub const CAR_PIC_ASPECT: f32 = 1.405;
/// Card width for the middle card and the side ones, and the height of the strip under the picture.
pub const CAR_CARD_W: (f32, f32) = (330.0, 220.0);
pub const CAR_STRIP: (f32, f32) = (46.0, 36.0);
/// Top of the middle car card.
pub const CAR_CARD_Y: f32 = 302.0;

/// Rectangle (x, y, w, h) of the car card `off` places from the middle one (-1, 0, 1), and the
/// height of the picture inside it.
pub fn car_card_rect(off: i32) -> (f32, f32, f32, f32, f32) {
    let mid = off == 0;
    let w = if mid { CAR_CARD_W.0 } else { CAR_CARD_W.1 };
    let strip = if mid { CAR_STRIP.0 } else { CAR_STRIP.1 };
    let pic = (w - 8.0) / CAR_PIC_ASPECT;
    let h = pic + strip + 8.0;
    let mid_h = (CAR_CARD_W.0 - 8.0) / CAR_PIC_ASPECT + CAR_STRIP.0 + 8.0;
    let x = match off {
        0 => (UI_W - w) / 2.0,
        o if o < 0 => (UI_W - CAR_CARD_W.0) / 2.0 - CAR_GAP - w,
        _ => (UI_W + CAR_CARD_W.0) / 2.0 + CAR_GAP,
    };
    (x, CAR_CARD_Y + (mid_h - h) / 2.0, w, h, pic)
}

/// The garage carousels' arrow buttons: width, greatest height, and the gap to the window's side
/// edges.
pub const CAROUSEL_ARROW: (f32, f32, f32) = (56.0, 120.0, 34.0);
/// Top of the dots under the car carousel.
pub const CAR_DOTS_Y: f32 = 600.0;

/// Rectangle (x, y, w, h) of the left (`dir` < 0) or right arrow button of the carousel on tab
/// `tab` (the Cars one, else the part slots), level with its middle card.
pub fn carousel_arrow_rect(tab: usize, dir: i32) -> (f32, f32, f32, f32) {
    let (w, tallest, edge) = CAROUSEL_ARROW;
    let (y, card_h) = if tab == 2 {
        let (_, y, _, h, _) = car_card_rect(0);
        (y, h)
    } else {
        (CAROUSEL_Y, CAR_MID.1)
    };
    let h = card_h.min(tallest);
    let x = if dir < 0 { edge } else { UI_W - edge - w };
    (x, y + (card_h - h) / 2.0, w, h)
}

/// The purchase confirmation dialog (x, y, w, h).
pub const BUY_DLG: (f32, f32, f32, f32) = ((UI_W - 520.0) / 2.0, 320.0, 520.0, 240.0);
/// Its two buttons: width, height, top, and how far each one's centre is from the middle.
pub const BUY_BTN: (f32, f32, f32, f32) = (200.0, 56.0, 476.0, 115.0);

/// Which button of the buy dialog `p` is on: `true` for Buy, `false` for Cancel.
pub fn buy_dlg_hit(p: Vec2) -> Option<bool> {
    let (w, h, y, dx) = BUY_BTN;
    [(-dx, true), (dx, false)].into_iter().find_map(|(off, buy)| {
        let x = (UI_W - w) / 2.0 + off;
        (p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h).then_some(buy)
    })
}

/// The category `off` places along the carousel from `cat`, wrapping round.
pub fn cat_at(cat: usize, off: i32) -> usize {
    (cat as i32 + off).rem_euclid(CATS as i32) as usize
}

/// Top-left corner of option card `o`.
pub fn option_pos(o: usize) -> Vec2 {
    let total = crate::car::OPTIONS as f32 * OPTION_CARD.0 + (crate::car::OPTIONS - 1) as f32 * OPTION_CARD.1;
    Vec2::new(
        (UI_W - total) / 2.0 + o as f32 * (OPTION_CARD.0 + OPTION_CARD.1),
        CONTENT_Y,
    )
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
    /// Tab `.0` of the parent selector.
    Tab(usize),
    /// The carousel card this many places from the middle (-1, 0 or 1).
    Cat(i32),
    /// Option card `.0` of the shown part category.
    Option(usize),
    /// Dial `.0`; the value is set when the pointer is on the track, at that notch.
    Dial(usize, Option<u32>),
    /// The Cars tab's carousel card this many places from the middle (-1, 0 or 1).
    CarCard(i32),
    /// A carousel's left (-1) or right (+1) arrow button (Upgrades and Cars tabs).
    Arrow(i32),
    /// Row `.0` of the Paint tab: the swatch under the pointer (if it is a colour row) and which
    /// half of the value it is on (-1 left, +1 right).
    Paint(usize, Option<usize>, i32),
    Race,
    /// The Back button (only where the shop offers one).
    Back,
}

/// What the pointer is over in the shop when tab `tab` is shown.
pub fn shop_hit(p: Vec2, tab: usize) -> Option<ShopHit> {
    // (On the car carousel they only show for a car you own; the game ignores the rest.)
    for (t, &shown) in SHOWN_TABS.iter().enumerate() {
        let (x, y, w, h) = tab_rect(t);
        if p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h {
            return Some(ShopHit::Tab(shown));
        }
    }
    if tab == 0 || tab == 2 {
        for dir in [-1, 1] {
            let (x, y, w, h) = carousel_arrow_rect(tab, dir);
            if p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h {
                return Some(ShopHit::Arrow(dir));
            }
        }
    }
    if tab == 0 {
        for off in -1..=1 {
            let (x, y, w, h) = carousel_rect(off);
            if p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h {
                return Some(ShopHit::Cat(off));
            }
        }
        for o in 0..crate::car::OPTIONS {
            let c = option_pos(o);
            if p.x >= c.x && p.x <= c.x + OPTION_CARD.0 && p.y >= c.y && p.y <= c.y + CONTENT_H {
                return Some(ShopHit::Option(o));
            }
        }
    } else if tab == 2 {
        for off in -1..=1 {
            let (x, y, w, h, _) = car_card_rect(off);
            if p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h {
                return Some(ShopHit::CarCard(off));
            }
        }
    } else if tab == 3 {
        for r in 0..PAINT_ROWS {
            let y = dial_y(r);
            if p.y >= y && p.y <= y + DIAL_Y.2 && p.x >= 40.0 && p.x <= UI_W - 40.0 {
                let swatch = ((p.x - PAINT_X.0) / PAINT_X.1).floor();
                let j = (swatch >= 0.0 && (swatch as usize) < crate::car::PAINTS.len())
                    .then_some(swatch as usize);
                let dir = if p.x < PAINT_X.0 + 140.0 { -1 } else { 1 };
                return Some(ShopHit::Paint(r, j, dir));
            }
        }
    } else {
        for d in 0..crate::car::DIALS {
            let y = dial_y(d);
            if p.y >= y && p.y <= y + DIAL_Y.2 && p.x >= 40.0 && p.x <= UI_W - 40.0 {
                let t = (p.x - (DIAL_X.0 - 14.0)) / (DIAL_X.1 + 28.0);
                let v = ((p.x - DIAL_X.0) / DIAL_X.1 * crate::car::DIAL_MAX as f32).round();
                let on_track = (0.0..=1.0).contains(&t);
                return Some(ShopHit::Dial(
                    d,
                    on_track.then(|| v.clamp(0.0, crate::car::DIAL_MAX as f32) as u32),
                ));
            }
        }
    }
    let bx = (UI_W - BACK_BTN.0) / 2.0 + BACK_BTN.2;
    if p.x >= bx && p.x <= bx + BACK_BTN.0 && p.y >= RACE_BTN_Y && p.y <= RACE_BTN_Y + BACK_BTN.1 {
        return Some(ShopHit::Back);
    }
    in_centered_rect(p, RACE_BTN_Y, RACE_BTN.0, RACE_BTN.1).then_some(ShopHit::Race)
}

/// Main menu entries: text baseline of item `i` and the text size.
pub const MENU_Y: (f32, f32) = (440.0, 60.0); // first baseline, pitch
pub const MENU_SIZE: f32 = 44.0;

/// First baseline, pitch and text size for a menu of `n` entries: long lists (the key bindings)
/// are packed tighter to fit the screen, and a lone entry (Help's Back) sits under the page's text.
pub fn menu_layout(n: usize) -> (f32, f32, f32) {
    if n > 6 {
        (420.0, 40.0, 30.0)
    } else if n == 1 {
        (720.0, MENU_Y.1, MENU_SIZE)
    } else {
        (MENU_Y.0, MENU_Y.1, MENU_SIZE)
    }
}

/// The button of menu entry `i` of `n`: top, width and height (centred across the window). It
/// fills its row of the `menu_layout` less a small gap, so the pointer is always on one entry.
pub fn menu_button(i: usize, n: usize) -> (f32, f32, f32) {
    let (y0, pitch, size) = menu_layout(n);
    let h = pitch - if n > 6 { 6.0 } else { 10.0 };
    let w = if n > 6 { 560.0 } else { 480.0 };
    // Centre the button on the text's band (baseline - 0.8 size .. baseline + 0.3 size).
    let mid = y0 + pitch * i as f32 - size * 0.25;
    (mid - h / 2.0, w, h)
}

/// Which of the `n` menu entries is under the point, if any.
pub fn menu_hit(p: Vec2, n: usize) -> Option<usize> {
    (0..n).find(|&i| {
        let (y, w, h) = menu_button(i, n);
        in_centered_rect(p, y, w, h)
    })
}

/// The button of pause menu entry `i`: top, width and height (centred across the window).
pub fn pause_button(i: usize) -> (f32, f32, f32) {
    let (y, size) = PAUSE_ITEMS[i];
    let h = 46.0;
    (y - size * 0.25 - h / 2.0, 420.0, h)
}

/// Which pause menu entry is under the point, if any.
pub fn pause_hit(p: Vec2) -> Option<usize> {
    (0..PAUSE_ITEMS.len()).find(|&i| {
        let (y, w, h) = pause_button(i);
        in_centered_rect(p, y, w, h)
    })
}

/// Top of the Continue button on the cup results screen.
pub const CUP_BTN_Y: f32 = 640.0;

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
/// A car-choice panel (split screen and online lobby): its width and the pitch of its rows. The
/// rows are the `Livery` fields, then a final button (Ready).
pub const LIVERY_PANEL: (f32, f32) = (412.0, 52.0);
/// Number of editable rows in a panel (the `Livery` fields).
pub const LIVERY_ROWS: usize = crate::car::LIVERY_FIELDS;
/// The split-screen car choice: the picture (top, width, height) and the top of the panels' rows.
pub const SPLIT_PREVIEW: (f32, f32, f32) = (16.0, 840.0, 350.0);
pub const SPLIT_TOP: f32 = 440.0;

/// Left edge of player `p`'s panel on the split-screen car choice.
pub fn split_panel_x(p: usize) -> f32 {
    (UI_W - SPLIT_PREVIEW.1) / 2.0 + p as f32 * SPLIT_PREVIEW.1 / 2.0 + 4.0
}

/// What the point is over in the car-choice panel at (`x`, `top`): (row, direction), where row
/// `LIVERY_ROWS` is the final button and the direction is -1 on the left half of a row's value and
/// +1 on the right.
pub fn panel_hit(p: Vec2, x: f32, top: f32) -> Option<(usize, i32)> {
    if p.x < x + 8.0 || p.x > x + LIVERY_PANEL.0 - 8.0 {
        return None;
    }
    let row = ((p.y - top) / LIVERY_PANEL.1).floor();
    if !(0.0..=LIVERY_ROWS as f32).contains(&row)
        || p.y - top - row * LIVERY_PANEL.1 > LIVERY_PANEL.1 - 6.0
    {
        return None;
    }
    let dir = if p.x < x + 8.0 + 108.0 + 140.0 { -1 } else { 1 };
    Some((
        row as usize,
        if row as usize == LIVERY_ROWS { 1 } else { dir },
    ))
}

/// The online lobby's car panel: left edge and the top of its first row. The player list stands
/// to its right, and the picture of everyone's cars (`SPLIT_PREVIEW`) is above both.
pub const LOBBY_PANEL: (f32, f32) = ((UI_W - SPLIT_PREVIEW.1) / 2.0, SPLIT_TOP);

/// `panel_hit` for the online lobby.
pub fn lobby_hit(p: Vec2) -> Option<(usize, i32)> {
    panel_hit(p, LOBBY_PANEL.0, LOBBY_PANEL.1)
}

/// The career dashboard's left column: a list of calendar events (`DASH_ROWS` visible at a time),
/// the career summary under it and a row of buttons. Left edge, width, first row's top, pitch and height.
pub const DASH_X: f32 = 12.0;
pub const DASH_W: f32 = 480.0;
pub const DASH_Y: f32 = 122.0;
pub const DASH_PITCH: f32 = 90.0;
pub const DASH_H: f32 = 84.0;
/// Event cards visible in the list.
pub const DASH_ROWS: usize = 5;
/// Top of the button row (56 high); the career summary ends above it.
pub const DASH_MENU_Y: f32 = 740.0;
/// The five dashboard buttons, left to right, and their width and gap.
pub const DASH_BTN_W: f32 = 89.0;
pub const DASH_BTN_GAP: f32 = 8.0;

/// What on the career dashboard is under the pointer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DashHit {
    /// A visible event row (0 = the top one shown).
    Row(usize),
    /// Race today's booked event.
    Race,
    Calendar,
    SkipDay,
    /// The garage: cars, upgrades and tuning.
    Garage,
    Menu,
}

/// Which dashboard item is under `p`.
pub fn cup_hit(p: Vec2) -> Option<DashHit> {
    if p.x < DASH_X || p.x > DASH_X + DASH_W {
        return None;
    }
    for i in 0..DASH_ROWS {
        let y = DASH_Y + i as f32 * DASH_PITCH;
        if p.y >= y && p.y <= y + DASH_H {
            return Some(DashHit::Row(i));
        }
    }
    if p.y >= DASH_MENU_Y && p.y <= DASH_MENU_Y + 56.0 {
        let i = ((p.x - DASH_X) / (DASH_BTN_W + DASH_BTN_GAP)) as usize;
        let inside = (p.x - DASH_X) - i as f32 * (DASH_BTN_W + DASH_BTN_GAP) <= DASH_BTN_W;
        if inside {
            return [
                DashHit::Race,
                DashHit::Calendar,
                DashHit::SkipDay,
                DashHit::Garage,
                DashHit::Menu,
            ]
            .get(i)
                .copied();
        }
    }
    None
}

/// The event dialog on the dashboard: left edge, top, width and height.
pub const DLG: (f32, f32, f32, f32) = (110.0, 14.0, UI_W - 220.0, 870.0);
/// Its Join and Close buttons: top, width, height, and the offset of each centre from the middle.
pub const DLG_BTN: (f32, f32, f32, f32, f32) = (820.0, 200.0, 56.0, -120.0, 120.0);
/// Top of the first race card in the dialog, the distance between cards and a card's height.
pub const DLG_ROW0: f32 = 14.0 + 256.0 - 14.0;
pub const DLG_ROW_PITCH: f32 = 80.0;
pub const DLG_ROW_H: f32 = 72.0;
/// Where the track picture sits when a race's track is shown: left, top, width, height.
pub const TRACK_VIEW: (f32, f32, f32, f32) = (192.0, 150.0, 640.0, 564.0);

/// The race card under `p` in the event dialog (0-based), for an event of `races` races.
pub fn dlg_row_hit(p: Vec2, races: u32) -> Option<usize> {
    if p.x < DLG.0 + 20.0 || p.x > DLG.0 + DLG.2 - 20.0 {
        return None;
    }
    (0..races as usize).find(|&k| {
        let y = DLG_ROW0 + k as f32 * DLG_ROW_PITCH;
        p.y >= y && p.y <= y + DLG_ROW_H
    })
}

/// A dialog button.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DlgHit {
    Join,
    Close,
}

/// Whether `p` is inside the event dialog.
/// The calendar panel: left, top, width, height.
pub const CAL_PANEL: (f32, f32, f32, f32) = (130.0, 80.0, UI_W - 260.0, 740.0);
/// The calendar's month buttons (width, height, top) and its Close button (width, height, top).
pub const CAL_NAV: (f32, f32, f32) = (130.0, 48.0, 96.0);
pub const CAL_CLOSE: (f32, f32, f32) = (180.0, 40.0, 774.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CalHit {
    Prev,
    Next,
    Close,
}

/// Left edges of the previous / next month buttons.
pub fn cal_nav_x() -> (f32, f32) {
    let (px, _, pw, _) = CAL_PANEL;
    (px + 20.0, px + pw - 20.0 - CAL_NAV.0)
}

/// The calendar button under `p`.
pub fn cal_hit(p: Vec2) -> Option<CalHit> {
    let (w, h, y) = CAL_NAV;
    let (lx, rx) = cal_nav_x();
    let on = |x: f32, y: f32, w: f32, h: f32| p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h;
    if on(lx, y, w, h) {
        Some(CalHit::Prev)
    } else if on(rx, y, w, h) {
        Some(CalHit::Next)
    } else if in_centered_rect(p, CAL_CLOSE.2, CAL_CLOSE.0, CAL_CLOSE.1) {
        Some(CalHit::Close)
    } else {
        None
    }
}

/// Whether `p` is inside the calendar panel.
pub fn in_calendar(p: Vec2) -> bool {
    let (x, y, w, h) = CAL_PANEL;
    p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h
}

pub fn in_dialog(p: Vec2) -> bool {
    p.x >= DLG.0 && p.x <= DLG.0 + DLG.2 && p.y >= DLG.1 && p.y <= DLG.1 + DLG.3
}

/// The dialog button under `p`.
pub fn dlg_hit(p: Vec2) -> Option<DlgHit> {
    let (y, w, h, jx, cx) = DLG_BTN;
    let mid = UI_W / 2.0;
    if p.y < y || p.y > y + h {
        return None;
    }
    if (p.x - (mid + jx)).abs() <= w / 2.0 {
        Some(DlgHit::Join)
    } else if (p.x - (mid + cx)).abs() <= w / 2.0 {
        Some(DlgHit::Close)
    } else {
        None
    }
}

pub const DIFFICULTIES: [&str; 3] = ["Easy", "Normal", "Hard"];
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
/// Options > Sound: the adjustable rows (music, effects); "Back" follows them.
pub const SOUND_ROWS: usize = 2;
/// Options > Sound: each volume runs from 0 to this many steps.
pub const VOLUME_STEPS: u32 = 10;

/// The loudness factor of a volume setting. Squared, so the steps sound evenly spaced to the ear.
pub fn volume_gain(steps: u32) -> f32 {
    let v = steps.min(VOLUME_STEPS) as f32 / VOLUME_STEPS as f32;
    v * v
}

/// How many particles to keep (spray, dust, splats, smears), and the share of the full amount.
pub const EFFECT_LEVELS: [&str; 3] = ["Full", "Reduced", "Minimal"];
pub const EFFECT_DETAIL: [f32; 3] = [1.0, 0.4, 0.1];
/// Graphics presets for slower devices, and what each sets: (tyre track distance, effects level).
pub const PRESETS: [&str; 3] = ["Normal", "Fast", "Fastest"];
pub const PRESET_VALUES: [(u32, usize); 3] = [(TRACK_DIST_DEFAULT, 0), (4000, 1), (0, 2)];
pub const AA_MODES: [&str; 3] = ["Off", "2x", "4x"];
pub const DISPLAY_MODES: [&str; 3] = ["Windowed", "Borderless Fullscreen", "Exclusive Fullscreen"];

/// What to show on top of the scene.
#[derive(Clone, PartialEq)]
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
    /// One bottom-right unit that follows the window edge: a round speedometer (needle at `speed`
    /// 0..1, red from `red` on) with the `gear` in it, the nitro tank bar (`nitro` 0..1) and the
    /// lines of text stacked under it. `half` pins it to the right edge of the left half of the
    /// window instead (split screen, player 2).
    Gauges {
        speed: f32,
        red: f32,
        gear: u32,
        nitro: f32,
        lines: Vec<String>,
        half: bool,
    },
    /// The showroom picture of the player's car, centred horizontally, top at `y`, with an optional
    /// caption along its bottom.
    Preview {
        y: f32,
        w: f32,
        h: f32,
        caption: Option<(String, Color)>,
    },
    /// A piece of the showroom picture at (x, y) on screen, `size` big: the pixel rectangle
    /// (left, top, right, bottom) of the picture to show in it.
    PreviewSlice {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        src: (f32, f32, f32, f32),
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shop_item_hits_itself() {
        use crate::car::{DIALS, DIAL_MAX, OPTIONS};
        for (t, &tab) in SHOWN_TABS.iter().enumerate() {
            let (x, y, w, h) = tab_rect(t);
            assert!(x >= 0.0 && x + w <= UI_W);
            for shown in SHOWN_TABS {
                assert_eq!(
                    shop_hit(Vec2::new(x + w / 2.0, y + h / 2.0), shown),
                    Some(ShopHit::Tab(tab))
                );
            }
        }
        for off in -1..=1 {
            let (x, y, w, h) = carousel_rect(off);
            assert_eq!(
                shop_hit(Vec2::new(x + w / 2.0, y + h / 2.0), 0),
                Some(ShopHit::Cat(off))
            );
        }
        for o in 0..OPTIONS {
            let c = option_pos(o) + Vec2::new(OPTION_CARD.0, CONTENT_H) / 2.0;
            assert_eq!(shop_hit(c, 0), Some(ShopHit::Option(o)));
            // (the tuning tab's dials may sit where the cards were; the card itself never hits)
            assert_ne!(shop_hit(c, 1), Some(ShopHit::Option(o)), "hidden on the tuning tab");
        }
        for d in 0..DIALS {
            let y = dial_y(d) + DIAL_Y.2 / 2.0;
            for v in 0..=DIAL_MAX {
                assert_eq!(
                    shop_hit(Vec2::new(dial_notch_x(v), y), 1),
                    Some(ShopHit::Dial(d, Some(v)))
                );
            }
            assert_eq!(shop_hit(Vec2::new(100.0, y), 1), Some(ShopHit::Dial(d, None)));
        }
        for tab in [0, 2] {
            for dir in [-1, 1] {
                let (x, y, w, h) = carousel_arrow_rect(tab, dir);
                let mid = Vec2::new(x + w / 2.0, y + h / 2.0);
                assert_eq!(shop_hit(mid, tab), Some(ShopHit::Arrow(dir)));
            }
        }
        let go = Vec2::new(UI_W / 2.0, RACE_BTN_Y + 10.0);
        assert_eq!(shop_hit(go, 0), Some(ShopHit::Race));
        assert_eq!(shop_hit(Vec2::new(2.0, 2.0), 0), None);
    }

    #[test]
    fn shop_fits_on_screen_without_overlap() {
        use crate::car::{DIALS, OPTIONS};
        let last = option_pos(OPTIONS - 1);
        assert!(option_pos(0).x >= 0.0 && last.x + OPTION_CARD.0 <= UI_W);
        assert!(PREVIEW.0 + PREVIEW.2 < TAB_Y && TAB_Y + TAB_SIZE.1 < PANEL_Y);
        let (_, y, _, h) = carousel_rect(0);
        assert!(y > PANEL_Y && y + h < DOTS_Y && DOTS_Y + 12.0 < CONTENT_Y);
        assert!(CONTENT_Y + CONTENT_H < PANEL_Y + PANEL_H);
        assert!(dial_y(0) > PANEL_Y);
        assert!(dial_y(DIALS - 1) + DIAL_Y.2 < PANEL_Y + PANEL_H);
        assert!(PANEL_Y + PANEL_H < RACE_BTN_Y);
        assert!(carousel_rect(-1).0 > 0.0 && carousel_rect(1).0 + CAR_SIDE.0 < UI_W);
        assert!(
            RACE_BTN_Y + RACE_BTN.1 + 40.0 < 896.0,
            "hint under the button fits"
        );
    }

    #[test]
    fn carousel_wraps() {
        assert_eq!(cat_at(0, -1), CATS - 1);
        assert_eq!(cat_at(CATS - 1, 1), 0);
    }

    #[test]
    fn every_lobby_row_hits_itself() {
        let (x, top) = LOBBY_PANEL;
        for i in 0..=LIVERY_ROWS {
            let y = top + LIVERY_PANEL.1 * i as f32 + 20.0;
            let want = |d| Some((i, if i == LIVERY_ROWS { 1 } else { d }));
            assert_eq!(lobby_hit(Vec2::new(x + 100.0, y)), want(-1));
            assert_eq!(lobby_hit(Vec2::new(x + LIVERY_PANEL.0 - 40.0, y)), want(1));
        }
        assert_eq!(lobby_hit(Vec2::new(2.0, 2.0)), None);
    }

    #[test]
    fn every_dashboard_card_hits_itself() {
        for i in 0..DASH_ROWS {
            let p = Vec2::new(DASH_X + 10.0, DASH_Y + i as f32 * DASH_PITCH + DASH_H / 2.0);
            assert_eq!(cup_hit(p), Some(DashHit::Row(i)));
        }
        let btn = |i: usize| {
            Vec2::new(
                DASH_X + i as f32 * (DASH_BTN_W + DASH_BTN_GAP) + DASH_BTN_W / 2.0,
                DASH_MENU_Y + 10.0,
            )
        };
        assert_eq!(cup_hit(btn(0)), Some(DashHit::Race));
        assert_eq!(cup_hit(btn(1)), Some(DashHit::Calendar));
        assert_eq!(cup_hit(btn(2)), Some(DashHit::SkipDay));
        assert_eq!(cup_hit(btn(3)), Some(DashHit::Garage));
        assert_eq!(cup_hit(btn(4)), Some(DashHit::Menu));
        assert_eq!(cup_hit(Vec2::new(2.0, 2.0)), None);
        assert_eq!(cup_hit(Vec2::new(900.0, 300.0)), None, "the driver table is not a button");
        let last = DASH_Y + (DASH_ROWS - 1) as f32 * DASH_PITCH + DASH_H;
        assert!(last < 576.0, "the career summary (top 576) fits below the list");
        assert!(DASH_X + 4.0 * (DASH_BTN_W + DASH_BTN_GAP) + DASH_BTN_W <= DASH_X + DASH_W);
    }

    #[test]
    fn every_menu_item_hits_itself() {
        let n = MENU_ITEMS.len();
        for i in 0..n {
            let p = Vec2::new(
                UI_W / 2.0,
                MENU_Y.0 + MENU_Y.1 * i as f32 - MENU_SIZE * 0.3,
            );
            assert_eq!(menu_hit(p, n), Some(i));
        }
        assert_eq!(menu_hit(Vec2::new(2.0, 2.0), n), None);
    }
}
