//! The building blocks every garage tab (Cars, Upgrades, Tuning, Paint) is drawn with, so they
//! look and behave alike: panels, selectable cards, arrow buttons, carousel dots and setting rows.

use super::screens::shade;
use super::*;
use crate::gfx::{Color, WHITE};
use crate::track::UI_W;

/// The fill of a garage panel or an unselected card.
pub(super) const GARAGE_FILL: Color = Color::new(0.07, 0.08, 0.12, 0.96);
/// The outline of anything not selected, and the colour of spare dots and notches.
pub(super) const GARAGE_EDGE: Color = Color::new(0.3, 0.32, 0.4, 1.0);
/// Corner radius of panels, cards and arrow buttons.
const RADIUS: f32 = 14.0;

/// A box with no text.
pub(super) fn boxed(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill: Color,
    border: Option<(Color, f32)>,
    radius: f32,
) -> Hud {
    Hud::Rect {
        x,
        y,
        w,
        h,
        fill,
        border,
        radius,
        align: 0,
        lines: vec![],
    }
}

/// Text with no box behind it, in a `w` x `h` cell whose top-left corner is `x`,`y`.
#[allow(clippy::too_many_arguments)]
pub(super) fn label(x: f32, y: f32, w: f32, h: f32, align: i32, s: &str, size: f32, col: Color) -> Hud {
    Hud::Rect {
        x,
        y,
        w,
        h,
        fill: Color::new(0.0, 0.0, 0.0, 0.0),
        border: None,
        radius: 0.0,
        align,
        lines: vec![(s.to_string(), size, col)],
    }
}

/// A garage panel outlined in `edge`, holding `lines` (aligned as in `Hud::Rect`).
pub(super) fn panel(
    (x, y, w, h): (f32, f32, f32, f32),
    edge: Color,
    align: i32,
    lines: Vec<(String, f32, Color)>,
) -> Hud {
    Hud::Rect {
        x,
        y,
        w,
        h,
        fill: GARAGE_FILL,
        border: Some((edge, 2.0)),
        radius: RADIUS,
        align,
        lines,
    }
}

/// How a selectable card (tab, carousel card, option) stands out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CardLook {
    /// The keyboard or pointer is on it: a thick white outline.
    Cursor,
    /// Chosen (the open tab, the middle card, the fitted part): outlined in its own colour.
    Active,
    Idle,
}

impl CardLook {
    pub(super) fn of(cursor: bool, active: bool) -> Self {
        match (cursor, active) {
            (true, _) => Self::Cursor,
            (_, true) => Self::Active,
            _ => Self::Idle,
        }
    }

    /// The outline of a card whose own colour is `col`.
    fn border(self, col: Color) -> (Color, f32) {
        match self {
            Self::Cursor => (WHITE, 4.0),
            Self::Active => (shade(col, 0.9), 3.0),
            Self::Idle => (GARAGE_EDGE, 2.0),
        }
    }
}

/// A selectable card of colour `col`, filled with `fill`.
pub(super) fn card(
    (x, y, w, h): (f32, f32, f32, f32),
    col: Color,
    look: CardLook,
    fill: Color,
    align: i32,
    lines: Vec<(String, f32, Color)>,
) -> Hud {
    Hud::Rect {
        x,
        y,
        w,
        h,
        fill,
        border: Some(look.border(col)),
        radius: RADIUS,
        align,
        lines,
    }
}

/// An arrow button pointing left (`dir` < 0) or right; it lights up under the pointer.
pub(super) fn arrow_button(
    (x, y, w, h): (f32, f32, f32, f32),
    dir: i32,
    mouse: Option<Vec2>,
) -> Hud {
    let over = mouse.is_some_and(|p| p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h);
    let (fill, border) = if over {
        (Color::new(0.35, 0.42, 0.68, 1.0), (WHITE, 3.0))
    } else {
        (Color::new(0.25, 0.3, 0.5, 1.0), (GARAGE_EDGE, 2.0))
    };
    Hud::Rect {
        x,
        y,
        w,
        h,
        fill,
        border: Some(border),
        radius: RADIUS.min(h / 4.0),
        align: 0,
        lines: vec![(if dir < 0 { "<" } else { ">" }.to_string(), h.min(88.0) / 2.0, WHITE)],
    }
}

/// What both garage carousels have besides their cards: an arrow button on each side (level with
/// the middle card of tab `tab`) and a row of `count` dots at `dots_y` with dot `at` lit in `col`.
pub(super) fn carousel_nav(
    out: &mut Vec<Hud>,
    tab: usize,
    mouse: Option<Vec2>,
    (at, count, col): (usize, usize, Color),
    dots_y: f32,
) {
    for dir in [-1, 1] {
        out.push(arrow_button(carousel_arrow_rect(tab, dir), dir, mouse));
    }
    let (d, gap) = (10.0, 22.0);
    for i in 0..count {
        let x = (UI_W - gap * (count - 1) as f32) / 2.0 + gap * i as f32 - d / 2.0;
        let fill = if i == at { col } else { GARAGE_EDGE };
        out.push(boxed(x, dots_y, d, d, fill, None, d / 2.0));
    }
}

/// Setting row `r` of a list (a paint choice or a tuning dial): the highlight when the cursor is
/// `here`, and the name on the left.
pub(super) fn setting_row(out: &mut Vec<Hud>, r: usize, name: &str, here: bool) {
    let y = dial_y(r);
    if here {
        out.push(boxed(
            16.0,
            y - 2.0,
            UI_W - 32.0,
            DIAL_Y.2 + 4.0,
            Color::new(1.0, 1.0, 1.0, 0.07),
            Some((WHITE, 2.0)),
            10.0,
        ));
    }
    let col = if here { WHITE } else { crate::gfx::LIGHTGRAY };
    out.push(label(28.0, y, 200.0, DIAL_Y.2, -1, name, 22.0, col));
}
