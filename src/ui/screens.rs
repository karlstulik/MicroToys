//! What each screen shows, as a list of `Hud` items.

use super::*;
use crate::car::*;
use crate::career::CUPS;
use crate::game::{Game, Mode, Page, State};
use crate::gfx::{Color, LIGHTGRAY, WHITE, YELLOW};
use crate::track::{UI_H, UI_W};

/// One car-choice panel with its top-left row at (`x`, `top`): a title, an arrow selector for each
/// of design, stripes and logo, a row of colour swatches for each of paint, stripe colour and logo
/// colour, and a final button. `sel` is the highlighted row (`LIVERY_ROWS` is the button; `None`
/// highlights nothing). Everything is a `Rect`, so it stacks above the plain text.
#[allow(clippy::too_many_arguments)]
fn livery_panel(
    out: &mut Vec<Hud>,
    x: f32,
    top: f32,
    title: &str,
    accent: Color,
    l: &Livery,
    sel: Option<usize>,
    last: (&str, Color),
) {
    let (w, pitch) = LIVERY_PANEL;
    let clear = Color::new(0.0, 0.0, 0.0, 0.0);
    let rect =
        |x, y, w, h, fill, border, radius, lines: Vec<(String, f32, Color)>, align| Hud::Rect {
            x,
            y,
            w,
            h,
            fill,
            border,
            radius,
            align,
            lines,
        };
    let text = |s: &str, size, col| vec![(s.to_string(), size, col)];
    out.push(rect(
        x,
        top - 52.0,
        w,
        pitch * (LIVERY_ROWS + 1) as f32 + 62.0,
        Color::new(0.06, 0.07, 0.10, 0.94),
        Some((accent, 4.0)),
        16.0,
        vec![],
        0,
    ));
    out.push(rect(
        x,
        top - 48.0,
        w,
        34.0,
        clear,
        None,
        0.0,
        text(title, 28.0, accent),
        0,
    ));
    // (label, chosen option, shown as swatches rather than an arrow selector)
    let rows = [
        ("Design", l.kind, false),
        ("Paint", l.paint, true),
        ("Stripes", l.stripe, false),
        ("Stripe col.", l.stripe_paint, true),
        ("Logo", l.logo, false),
        ("Logo col.", l.logo_paint, true),
    ];
    for (i, &(label, value, swatches)) in rows.iter().enumerate() {
        let y = top + pitch * i as f32;
        let on = sel == Some(i);
        let fill = if on {
            Color::new(0.2, 0.26, 0.42, 1.0)
        } else {
            Color::new(0.12, 0.13, 0.18, 1.0)
        };
        let label_col = if on { WHITE } else { LIGHTGRAY };
        out.push(rect(
            x + 8.0,
            y,
            w - 16.0,
            pitch - 8.0,
            fill,
            on.then_some((WHITE, 3.0)),
            10.0,
            text(label, 15.0, label_col),
            -1,
        ));
        let vx = x + 8.0 + 108.0;
        if swatches {
            for (j, (_, c)) in PAINTS.iter().enumerate() {
                let chosen = j == value;
                let (sw, sh) = if chosen { (24.0, 34.0) } else { (20.0, 26.0) };
                let border = if chosen {
                    (WHITE, 3.0)
                } else {
                    (Color::new(0.0, 0.0, 0.0, 0.6), 1.0)
                };
                let (sx, sy) = (
                    vx + 27.0 * j as f32 + (24.0 - sw) / 2.0,
                    y + (pitch - 8.0 - sh) / 2.0,
                );
                out.push(rect(sx, sy, sw, sh, *c, Some(border), 6.0, vec![], 0));
            }
        } else {
            let name = match i {
                0 => KIND_NAMES[value],
                2 => STRIPES[value].0,
                _ => LOGOS[value],
            };
            let box_ = |dx, w, fill, s: &str, size| {
                rect(
                    vx + dx,
                    y + 4.0,
                    w,
                    pitch - 16.0,
                    fill,
                    None,
                    8.0,
                    text(s, size, WHITE),
                    0,
                )
            };
            let arrow = Color::new(0.25, 0.3, 0.5, 1.0);
            out.push(box_(0.0, 34.0, arrow, "<", 24.0));
            out.push(box_(
                40.0,
                200.0,
                Color::new(0.06, 0.07, 0.10, 1.0),
                name,
                22.0,
            ));
            out.push(box_(246.0, 34.0, arrow, ">", 24.0));
        }
    }
    let y = top + pitch * LIVERY_ROWS as f32;
    let on = sel == Some(LIVERY_ROWS);
    out.push(rect(
        x + 8.0,
        y,
        w - 16.0,
        pitch - 4.0,
        last.1,
        on.then_some((WHITE, 3.0)),
        10.0,
        text(last.0, 22.0, WHITE),
        0,
    ));
}

/// Names of the rows on the shop's Paint tab.
const PAINT_LABELS: [&str; PAINT_ROWS] = ["Paint", "Stripes", "Stripe colour", "Logo", "Logo colour"];

impl Game {
    /// The middle of the shop's top row on the car carousel (where the car picture is elsewhere):
    /// the design in the middle, and what Enter does with it.
    fn car_headline(&self, out: &mut Vec<Hud>) {
        let k = self.shop_car;
        let driving = self.career.fleet.get(self.career.current).map(|c| c[0] as usize);
        let action = if driving == Some(k) {
            "You are driving this car - press Enter to upgrade and tune it".to_string()
        } else if self.owns_design(k) {
            "Enter: drive this car, then upgrade and tune it".to_string()
        } else if self.money >= CAR_PRICES[k] {
            format!("Enter: buy for ${}", CAR_PRICES[k])
        } else {
            format!("${} - not enough cash", CAR_PRICES[k])
        };
        let mut lines = vec![(KIND_NAMES[k].to_uppercase(), 34.0, Color::new(0.45, 0.8, 1.0, 1.0))];
        // Long lines are broken to fit the box (about 42 characters at 18-19 px).
        lines.extend(wrap(&action, 42).into_iter().map(|l| (l, 19.0, WHITE)));
        if self.career.fleet.is_empty() {
            lines.push(("You have no car yet - buy one to start".to_string(), 18.0, YELLOW));
        } else if !self.dash_msg.is_empty() {
            lines.extend(wrap(&self.dash_msg, 42).into_iter().map(|l| (l, 18.0, YELLOW)));
        }
        out.push(Hud::Rect {
            x: (UI_W - PREVIEW.1) / 2.0,
            y: PREVIEW.0,
            w: PREVIEW.1,
            h: PREVIEW.2,
            fill: Color::new(0.06, 0.07, 0.10, 0.92),
            border: Some((Color::new(0.3, 0.32, 0.4, 1.0), 3.0)),
            radius: 14.0,
            align: 0,
            lines,
        });
    }

    /// Whether `car` is driven by a person on this machine (split screen has two).
    fn is_player(&self, car: usize) -> bool {
        car == 0 || (car == 1 && self.mode == Mode::Split)
    }

    /// Cup standings table: one card per driver, best first, `w` wide at (`x`, `y`).
    pub fn career_table(&self, out: &mut Vec<Hud>, x: f32, y: f32, w: f32) {
        let names = self.car_names();
        let cols = self.car_colors();
        let rows: Vec<_> = self
            .career
            .order()
            .iter()
            .map(|&car| {
                let pts = format!("{} pts", self.career.points[car]);
                (names[car].to_string(), cols[car], pts, self.is_player(car))
            })
            .collect();
        table(out, x, y, w, &rows);
    }

    /// Results of the race just finished: one card per car in finishing order, `w` wide at
    /// (`x`, `y`).
    pub fn race_table(&self, out: &mut Vec<Hud>, x: f32, y: f32, w: f32) {
        let names = self.car_names();
        let cols = self.car_colors();
        // Online, while others are still racing, only the cars that have finished are listed.
        let partial = self.mode == Mode::Online && !self.net_over;
        let rows: Vec<_> = self
            .race_order
            .iter()
            .filter(|&&c| !partial || self.cars[c].place.is_some())
            .map(|&car| (names[car].to_string(), cols[car], String::new(), self.is_player(car)))
            .collect();
        table(out, x, y, w, &rows);
    }

    /// The online lobby: everyone's car on a turntable, this player's car panel on the left (like
    /// the garage), the list of players on the right, and the address to give friends.
    fn lobby_hud(&self, out: &mut Vec<Hud>) {
        use crate::net::{Net, MAX_PLAYERS};
        let host = matches!(self.net, Some(Net::Host(_)));
        let (players, you) = self.lobby_players();
        let me = &players[you];
        let clear = Color::new(0.0, 0.0, 0.0, 0.0);
        let dark = Color::new(0.12, 0.13, 0.18, 1.0);
        let rect = |x, y, w, h, fill, border, lines: Vec<(String, f32, Color)>, align| Hud::Rect {
            x,
            y,
            w,
            h,
            fill,
            border,
            radius: 10.0,
            align,
            lines,
        };

        out.push(Hud::Preview {
            y: SPLIT_PREVIEW.0,
            w: SPLIT_PREVIEW.1,
            h: SPLIT_PREVIEW.2,
            caption: Some((
                if host {
                    format!(
                        "HOSTING AN ONLINE RACE  -  {} of {MAX_PLAYERS} players",
                        players.len()
                    )
                } else {
                    "ONLINE RACE".to_string()
                },
                YELLOW,
            )),
        });

        // Left: this player's car, with the start button at the bottom.
        let (x, top) = LOBBY_PANEL;
        let last = if host {
            ("START RACE", Color::new(0.1, 0.65, 0.25, 1.0))
        } else {
            ("WAITING FOR THE HOST", Color::new(0.2, 0.22, 0.28, 1.0))
        };
        livery_panel(
            out,
            x,
            top,
            "YOUR CAR",
            me.color(),
            me,
            Some(self.lobby_sel),
            last,
        );

        // Right: the players, in grid order, each with a swatch of their paint.
        let (cx, cw) = (
            x + LIVERY_PANEL.0 + 16.0,
            SPLIT_PREVIEW.1 - LIVERY_PANEL.0 - 16.0,
        );
        let ch = LIVERY_PANEL.1 * (LIVERY_ROWS + 1) as f32 + 62.0;
        out.push(rect(
            cx,
            top - 52.0,
            cw,
            ch,
            Color::new(0.06, 0.07, 0.10, 0.94),
            Some((YELLOW, 4.0)),
            vec![],
            0,
        ));
        out.push(rect(
            cx,
            top - 48.0,
            cw,
            34.0,
            clear,
            None,
            vec![("PLAYERS".into(), 28.0, YELLOW)],
            0,
        ));
        let row_h = 56.0;
        for slot in 0..MAX_PLAYERS {
            let y = top + (row_h + 6.0) * slot as f32;
            let Some(l) = players.get(slot) else {
                let lines = vec![(
                    "waiting for a player...".to_string(),
                    20.0,
                    Color::new(0.5, 0.52, 0.58, 1.0),
                )];
                out.push(rect(
                    cx + 8.0,
                    y,
                    cw - 16.0,
                    row_h,
                    Color::new(0.09, 0.1, 0.14, 1.0),
                    None,
                    lines,
                    0,
                ));
                continue;
            };
            let tag = match (slot == 0, slot == you) {
                (true, true) => "  HOST (you)",
                (true, false) => "  HOST",
                (false, true) => "  (you)",
                _ => "",
            };
            let lines = vec![
                (format!("Player {}{tag}", slot + 1), 22.0, WHITE),
                (
                    format!("{}, {}", KIND_NAMES[l.kind], PAINTS[l.paint].0),
                    16.0,
                    LIGHTGRAY,
                ),
            ];
            let border = (slot == you).then_some((YELLOW, 3.0));
            out.push(rect(cx + 8.0, y, cw - 16.0, row_h, dark, border, lines, -1));
            out.push(rect(
                cx + cw - 16.0 - 46.0,
                y + 10.0,
                30.0,
                row_h - 20.0,
                l.color(),
                Some((WHITE, 2.0)),
                vec![],
                0,
            ));
        }
        // Below the list: how to join (host), or how the connection is going (guest).
        let info_y = top + (row_h + 6.0) * MAX_PLAYERS as f32 + 4.0;
        let note = Color::new(0.75, 0.78, 0.85, 1.0);
        let lines = match (self.host_address(), &self.net) {
            (Some(addr), Some(Net::Host(h))) => vec![
                ("Friends on your network join with".to_string(), 16.0, note),
                (addr, 30.0, WHITE),
                (
                    format!(
                        "Over the internet: forward UDP port {} on your router",
                        h.port
                    ),
                    15.0,
                    note,
                ),
            ],
            _ => vec![(self.lobby_status(), 20.0, WHITE)],
        };
        out.push(rect(
            cx + 8.0,
            info_y,
            cw - 16.0,
            top + ch - 52.0 - info_y - 8.0,
            clear,
            None,
            lines,
            0,
        ));

        let hint = if host {
            "Up/Down: choose   Left/Right or click: change   Start button / Enter: race   Esc: leave"
        } else {
            "Up/Down: choose   Left/Right or click: change   Esc: leave"
        };
        out.push(Hud::CenterAt {
            s: hint.into(),
            y: UI_H - 24.0,
            size: 20.0,
            col: LIGHTGRAY,
        });
    }

    /// The two-player car choice: both cars on the turntable and a panel for each player.
    fn split_select_hud(&self, out: &mut Vec<Hud>) {
        out.push(Hud::Preview {
            y: SPLIT_PREVIEW.0,
            w: SPLIT_PREVIEW.1,
            h: SPLIT_PREVIEW.2,
            caption: None,
        });
        for p in 0..2 {
            let l = if p == 0 { &self.livery } else { &self.livery2 };
            let ready = self.split_ready[p];
            let last = if ready {
                ("READY!  (nitro key: undo)", Color::new(0.1, 0.6, 0.25, 1.0))
            } else {
                (
                    "Ready? press right / nitro",
                    Color::new(0.2, 0.22, 0.28, 1.0),
                )
            };
            let sel = (!ready).then_some(self.split_sel[p]);
            let title = format!("PLAYER {}", p + 1);
            livery_panel(
                out,
                split_panel_x(1 - p),
                SPLIT_TOP,
                &title,
                self.car_colors()[p],
                l,
                sel,
                last,
            );
        }
        out.push(Hud::CenterAt {
            s: "Gas / Brake: choose a row   Steer: change it   Nitro key: ready".into(),
            y: UI_H - 36.0,
            size: 20.0,
            col: LIGHTGRAY,
        });
        out.push(Hud::CenterAt {
            s: "P1: arrows + Right Shift   P2: WASD + Left Shift   Esc: back".into(),
            y: UI_H - 10.0,
            size: 20.0,
            col: LIGHTGRAY,
        });
    }

    /// What to show on top of the scene this frame.
    pub fn hud(&self) -> Vec<Hud> {
        let mut out = vec![];
        if let Some(sel) = self.menu.or(self.pause_opts) {
            if self.splash {
                out.push(Hud::Splash);
                return out;
            }
            if !self.menu_open {
                // Title screen: the demo race, the name and a prompt.
                title(&mut out, "MicroToys", 200.0, 110.0, YELLOW);
                out.push(chip_center(UI_H - 120.0, "Press any key to start", 26.0, WHITE, YELLOW));
                version_tag(&mut out);
                return out;
            }
            out.push(Hud::Dim(0.6));
            title(&mut out, "MicroToys", 280.0, 110.0, YELLOW);
            if self.page == Page::Main {
                version_tag(&mut out);
            }
            let items = self.menu_items();
            let n = items.len();
            let heading: Option<String> = match self.page {
                Page::Main => None,
                Page::Options => Some("Options".into()),
                Page::Display => Some("Display".into()),
                Page::Controls => Some("Controls".into()),
                Page::Keyboard => Some("Keyboard".into()),
                Page::Graphics => Some("Graphics".into()),
                Page::Difficulty => Some("Difficulty".into()),
                Page::Multiplayer => Some("Multiplayer".into()),
                Page::Join => Some("Join Online Game".into()),
                Page::Career if self.save_exists => Some(self.save_info.clone()),
                Page::Career => Some("Race through four cups to become champion".into()),
                Page::Help => Some("How to drive".into()),
            };
            // One card holds the heading, the page's own text and the buttons.
            let (first, bw, _) = menu_button(0, n);
            let (last, _, bh) = menu_button(n - 1, n);
            let top = if heading.is_some() { 316.0 } else { first - 18.0 };
            // Help's lines of keys are wider than the buttons.
            let pw = if self.page == Page::Help { 680.0 } else { bw + 56.0 };
            let px = (UI_W - pw) / 2.0;
            out.push(boxed(px, top, pw, last + bh + 18.0 - top, PANEL, Some((PANEL_EDGE, 2.0)), 18.0));
            if let Some(h) = heading {
                // The heading is the card's title row, with a rule under it. Long headings (the
                // career's save summary) are set smaller to stay inside the card.
                let size = if text_w(&h, 26.0) > pw - 48.0 { 20.0 } else { 26.0 };
                out.push(label(px, top + 8.0, pw, 38.0, 0, &h, size, YELLOW));
                out.push(boxed(px + 24.0, top + 50.0, pw - 48.0, 2.0, PANEL_EDGE, None, 1.0));
            }
            let note = |out: &mut Vec<Hud>, s: &str, y: f32, col: Color| {
                out.push(Hud::CenterAt {
                    s: s.to_string(),
                    y,
                    size: 21.0,
                    col,
                })
            };
            let warn = Color::new(1.0, 0.45, 0.35, 1.0);
            match self.page {
                Page::Keyboard => {
                    note(&mut out, "Player 1 and 2 are two key sets; both drive your car", 836.0, WHITE);
                    note(&mut out, "Enter on a key row, then press the new key (Esc cancels)", 862.0, MUTED);
                }
                Page::Graphics => {
                    note(&mut out, "Left / Right to change. Tyre tracks: pixels of driving (0 = none)", 800.0, MUTED);
                }
                Page::Multiplayer => {
                    note(&mut out, "Split screen: Player 1 arrows + Right Shift nitro", 700.0, WHITE);
                    note(&mut out, "Player 2 WASD + Left Shift nitro", 728.0, WHITE);
                    if !self.net_msg.is_empty() {
                        note(&mut out, &self.net_msg, 780.0, warn);
                    }
                }
                Page::Join => {
                    note(&mut out, "Type the host's address (digits, . and :), Enter to connect", 700.0, WHITE);
                    note(&mut out, &format!("The port is optional (default {})", crate::net::PORT), 728.0, MUTED);
                    if !self.net_msg.is_empty() {
                        note(&mut out, &self.net_msg, 780.0, warn);
                    }
                }
                Page::Help => {
                    for (i, line) in HELP_LINES.iter().enumerate() {
                        // The long line of extra keys is split so it fits in the card.
                        for (j, part) in line.split("   ").enumerate() {
                            let row = i + j + (i > 3) as usize * 2;
                            let col = if i >= 4 { MUTED } else { WHITE };
                            note(&mut out, part, 400.0 + 34.0 * row as f32, col);
                        }
                    }
                }
                _ => {}
            }
            // Rows that change with Left / Right show arrows when chosen.
            let adjustable = |i: usize| match self.page {
                Page::Graphics => i + 1 < n,
                Page::Keyboard => i == 0,
                _ => false,
            };
            for (i, item) in items.iter().enumerate() {
                let (y, w, h) = menu_button(i, n);
                let back = matches!(item.as_str(), "Back" | "Quit");
                let label = if i == sel && adjustable(i) {
                    format!("<  {item}  >")
                } else {
                    item.clone()
                };
                out.push(Hud::Button {
                    dx: 0.0,
                    y,
                    w,
                    h,
                    label,
                    col: if back { BTN_BACK } else { BTN },
                    selected: i == sel,
                });
            }
            if self.page != Page::Keyboard {
                note(&mut out, "Arrows / mouse: choose     Enter / click: select     Esc: back", UI_H - 20.0, MUTED);
            }
            return out;
        }
        let t = |s: String, x: f32, y: f32, size: f32, col: Color| Hud::Text { s, x, y, size, col };
        if self.paused {
            out.push(Hud::Dim(0.6));
            title(&mut out, "PAUSED", 340.0, 90.0, YELLOW);
            let (first, bw, _) = pause_button(0);
            let (last, _, bh) = pause_button(PAUSE_ITEMS.len() - 1);
            let pw = bw + 56.0;
            out.push(boxed((UI_W - pw) / 2.0, first - 22.0, pw, last + bh - first + 44.0, PANEL, Some((PANEL_EDGE, 2.0)), 18.0));
            for (i, label) in ["Resume", "Options", "Quit to main menu"].iter().enumerate() {
                let (y, w, h) = pause_button(i);
                out.push(Hud::Button {
                    dx: 0.0,
                    y,
                    w,
                    h,
                    label: label.to_string(),
                    col: if i == 2 { BTN_BACK } else { BTN },
                    selected: i == self.pause_sel,
                });
            }
            if self.mode == Mode::Career {
                out.push(Hud::CenterAt {
                    s: "Career progress is saved after every race".into(),
                    y: 620.0,
                    size: 21.0,
                    col: MUTED,
                });
            }
            out.push(Hud::CenterAt {
                s: "Arrows / mouse: choose     Enter / click: select     Esc: resume".into(),
                y: 660.0,
                size: 20.0,
                col: MUTED,
            });
            return out;
        }
        // The tuner can start with no cars on the map at all.
        if self.cars.is_empty() {
            out.push(t(
                "Test drive  no cars yet: press Add car".into(),
                10.0,
                24.0,
                28.0,
                WHITE,
            ));
            return out;
        }
        let player = &self.cars[0];
        let order = self.standings();
        let pos = order.iter().position(|&i| i == 0).map_or(1, |p| p + 1);
        if matches!(
            self.state,
            State::Results
                | State::Shop
                | State::Garage
                | State::SplitSelect
                | State::CupSelect
                | State::CupResults
                | State::Lobby
        ) {
            // The shop has a lot of small text, so it dims the track more (not at all when the
            // menu is hidden, so the next track shows clearly).
            let shop = matches!(self.state, State::Shop);
            if !(shop && self.shop_hidden) {
                out.push(Hud::Dim(if shop { 0.8 } else { 0.65 }));
            }
        }
        let career_cup = if self.mode == Mode::Career {
            self.career.active
        } else {
            None
        };
        let split = self.mode == Mode::Split;
        let mut info = [String::new(), String::new()];
        // (lap, place) per player, shown under the gauges.
        let mut stat = [(1u32, 1u32); 2];
        if matches!(self.state, State::Shop) && (self.shop_hidden || self.mode == Mode::Quick) {
            // Menu hidden: the cash box goes too, only the Show menu button (in `shop_hud`) stays.
            // Quick play has no money, so no cash box either.
        } else if matches!(self.state, State::Shop) {
            // Cash, bottom right, level with the race button.
            out.push(Hud::Rect {
                x: UI_W - 12.0 - 220.0,
                y: RACE_BTN_Y,
                w: 220.0,
                h: RACE_BTN.1,
                fill: Color::new(0.07, 0.08, 0.12, 0.96),
                border: Some((Color::new(0.8, 0.7, 0.2, 1.0), 2.0)),
                radius: 12.0,
                align: 0,
                lines: vec![(format!("Cash ${}", self.money), 28.0, YELLOW)],
            });
        } else if self.solo {
            // Test drive: just the speed, no laps, places or cash.
            let s = format!("Test drive   Speed {}", player.speed.max(0.0) as i32);
            out.push(chip(10.0, 8.0, &s, 22.0, WHITE, PANEL_EDGE));
        } else if split {
            if matches!(self.state, State::Race | State::Countdown(_)) {
                for i in 0..2 {
                    let car = &self.cars[i];
                    let place = order.iter().position(|&c| c == i).map_or(1, |p| p + 1);
                    info[i] = format!("P{}", i + 1);
                    stat[i] = ((car.lap + 1).min(LAPS), place as u32);
                }
            }
        } else if let Some(cup) = career_cup {
            let race = (self.career.race + 1).min(CUPS[cup].races);
            info[0] = format!("{} {}/{}", CUPS[cup].name, race, CUPS[cup].races);
        } else if self.mode == Mode::Career {
            out.push(chip(10.0, 8.0, &format!("Career   ${}", self.money), 22.0, YELLOW, PANEL_EDGE));
        } else if self.mode == Mode::Online {
            if matches!(
                self.state,
                State::Race | State::Countdown(_) | State::Results
            ) {
                info[0] = "Online".to_string();
            }
        } else {
            info[0] = format!("Race {}", self.race_no + 1);
        }
        if !split {
            stat[0] = ((player.lap + 1).min(LAPS), pos as u32);
        }

        // Race info and gauges (speedometer, nitro tank) sit at the bottom corner of each
        // player's view; outside a race the info line stays at the top.
        let racing = !self.solo && matches!(self.state, State::Race | State::Countdown(_));
        for i in 0..2 {
            if info[i].is_empty() {
                continue;
            }
            let x = if split {
                10.0 + (1 - i) as f32 * UI_W / 2.0 + if i == 0 { 8.0 } else { 0.0 }
            } else {
                10.0
            };
            let s = std::mem::take(&mut info[i]);
            out.push(chip(x, 8.0, &s, if split { 20.0 } else { 22.0 }, WHITE, PANEL_EDGE));
            if racing {
                // The minimap fills the bottom-left corner; the gauges sit at the right edge.
                gauges(&mut out, &self.cars[i], split && i == 1, stat[i]);
            }
        }

        match &self.state {
            State::Countdown(c) => {
                // A start light: red, amber, then green on the last second.
                let n = c.ceil() as i32;
                let light = match n {
                    1 => Color::new(0.15, 0.75, 0.3, 1.0),
                    2 => Color::new(0.95, 0.6, 0.1, 1.0),
                    _ => Color::new(0.85, 0.15, 0.15, 1.0),
                };
                let d = 160.0;
                out.push(Hud::Rect {
                    x: (UI_W - d) / 2.0,
                    y: 110.0,
                    w: d,
                    h: d,
                    fill: shade(light, 0.85),
                    border: Some((WHITE, 5.0)),
                    radius: d / 2.0,
                    align: 0,
                    lines: vec![(format!("{n}"), 110.0, WHITE)],
                });
            }
            State::Race => {
                // Driving against the flow of the circuit: laps will not count until they turn.
                // (it flashes, so it is hard to miss)
                for i in 0..2.min(self.cars.len()).saturating_mul(split as usize) {
                    let c = &self.cars[i];
                    if c.wrong_way() && (c.wrong_way_t * 3.0) as i32 % 3 != 2 {
                        out.push(t(
                            format!("P{} WRONG WAY!", i + 1),
                            20.0 + (1 - i) as f32 * UI_W / 2.0,
                            180.0,
                            40.0,
                            Color::new(1.0, 0.2, 0.15, 1.0),
                        ));
                    }
                }
                // A drift held for a moment: how much nitro it has earned so far.
                if !split && !player.wrong_way() && player.drift_t > 0.4 && player.drift > 0.2 {
                    let share = player.drift_gain / player.nitro_capacity().max(0.01);
                    let glow = 0.6 + 0.4 * player.drift.min(1.0);
                    for (dy, col) in [
                        (2.0, Color::new(0.0, 0.0, 0.0, 0.8)),
                        (0.0, Color::new(1.0, 0.55 * glow + 0.25, 0.15, 1.0)),
                    ] {
                        out.push(Hud::CenterAt {
                            s: format!("DRIFT  +{:.0}% nitro", 100.0 * share),
                            y: 200.0 + dy,
                            size: 34.0,
                            col,
                        });
                    }
                }
                // Air off a ramp: the nitro the jump has earned so far.
                if !split && !player.wrong_way() && player.air_show > 0.0 && player.air_gain > 0.0 {
                    let share = player.air_gain / player.nitro_capacity().max(0.01);
                    let a = (player.air_show / 0.5).min(1.0);
                    for (dy, col) in [
                        (2.0, Color::new(0.0, 0.0, 0.0, 0.8 * a)),
                        (0.0, Color::new(0.35, 0.85, 1.0, a)),
                    ] {
                        out.push(Hud::CenterAt {
                            s: format!("AIR  +{:.0}% nitro", 100.0 * share),
                            y: 250.0 + dy,
                            size: 34.0,
                            col,
                        });
                    }
                }
                if !split && player.wrong_way() && (player.wrong_way_t * 3.0) as i32 % 3 != 2 {
                    for (dy, col) in [
                        (3.0, Color::new(0.0, 0.0, 0.0, 0.9)),
                        (0.0, Color::new(1.0, 0.2, 0.15, 1.0)),
                    ] {
                        out.push(Hud::CenterAt {
                            s: "WRONG WAY!".to_string(),
                            y: 180.0 + dy,
                            size: 84.0,
                            col,
                        });
                        out.push(Hud::CenterAt {
                            s: "Turn around - laps will not count".to_string(),
                            y: 232.0 + dy,
                            size: 30.0,
                            col,
                        });
                    }
                }
            }
            State::Results => {
                let by = self.next_btn_y();
                let winner = self.car_names()[self.race_order.first().copied().unwrap_or(0)];
                let online = self.mode == Mode::Online;
                let place = if online {
                    self.race_order.iter().position(|&c| c == 0).map_or(4, |p| p + 1) as u32
                } else {
                    self.cars[0].place.unwrap_or(4) as u32
                };
                let (headline, col) = if split {
                    (format!("{winner} wins!"), MEDALS[0])
                } else {
                    let col = MEDALS.get(place as usize - 1).copied().unwrap_or(WHITE);
                    (format!("You finished {}!", crate::career::ordinal(place)), col)
                };
                let last = career_cup.is_some_and(|c| self.career.race >= CUPS[c].races);
                let rows = self.race_order.len().max(4) as f32;
                let cw = if career_cup.is_some() { 860.0 } else { 500.0 };
                let x0 = (UI_W - cw) / 2.0;
                let ty = 300.0;
                out.push(boxed(x0, 110.0, cw, ty + 46.0 * rows + 14.0 - 110.0, PANEL, Some((col, 3.0)), 18.0));
                title(&mut out, &headline, 180.0, 50.0, col);
                if !split && !online && self.last_prize > 0 {
                    out.push(chip_center(200.0, &format!("Prize  +${}", self.last_prize), 22.0, YELLOW, YELLOW));
                }
                let head = |out: &mut Vec<Hud>, x: f32, w: f32, s: &str| {
                    out.push(label(x, ty - 42.0, w, 34.0, -1, s, 22.0, MUTED));
                };
                if career_cup.is_some() {
                    let w = cw / 2.0 - 30.0;
                    head(&mut out, x0 + 20.0, w, "RACE RESULT");
                    self.race_table(&mut out, x0 + 20.0, ty, w);
                    head(&mut out, x0 + cw / 2.0 + 10.0, w, "CUP STANDINGS");
                    self.career_table(&mut out, x0 + cw / 2.0 + 10.0, ty, w);
                } else {
                    head(&mut out, x0 + 30.0, cw - 60.0, "RACE RESULT");
                    self.race_table(&mut out, x0 + 30.0, ty, cw - 60.0);
                }
                let host = matches!(self.net, Some(crate::net::Net::Host(_)));
                let waiting = online && (!self.net_over || !host);
                let label = if online && !self.net_over {
                    "Waiting for the others..."
                } else if online && !host {
                    "Waiting for the host..."
                } else if split || online {
                    "Race Again"
                } else if last {
                    "Cup Results"
                } else {
                    "Continue to Shop"
                };
                out.push(Hud::Button {
                    dx: 0.0,
                    y: by,
                    w: NEXT_BTN.1,
                    h: NEXT_BTN.2,
                    label: label.into(),
                    col: if waiting { BTN_BACK } else { Color::new(0.1, 0.6, 0.25, 1.0) },
                    selected: !waiting,
                });
                if !waiting {
                    out.push(Hud::CenterAt {
                        s: "Enter / click".into(),
                        y: by + NEXT_BTN.2 + 34.0,
                        size: 20.0,
                        col: MUTED,
                    });
                }
            }
            State::CupResults => {
                let cw = 620.0;
                let x0 = (UI_W - cw) / 2.0;
                let accent = career_cup.or(self.career.active).map_or(YELLOW, |c| {
                    let a = CUPS[c].banner.accent;
                    Color::new(a[0], a[1], a[2], 1.0)
                });
                out.push(boxed(x0, 110.0, cw, CUP_BTN_Y - 30.0 - 110.0, PANEL, Some((accent, 3.0)), 18.0));
                title(&mut out, "CUP RESULTS", 180.0, 50.0, YELLOW);
                for (i, line) in self.cup_msg.iter().enumerate() {
                    out.push(Hud::CenterAt {
                        s: line.clone(),
                        y: 236.0 + 34.0 * i as f32,
                        size: if i == 0 { 28.0 } else { 24.0 },
                        col: if i == 0 { accent } else { WHITE },
                    });
                }
                self.career_table(&mut out, x0 + 40.0, 390.0, cw - 80.0);
                out.push(Hud::Button {
                    dx: 0.0,
                    y: CUP_BTN_Y,
                    w: NEXT_BTN.1,
                    h: NEXT_BTN.2,
                    label: "Continue".into(),
                    col: Color::new(0.1, 0.6, 0.25, 1.0),
                    selected: true,
                });
                out.push(Hud::CenterAt {
                    s: "Enter / click".into(),
                    y: CUP_BTN_Y + NEXT_BTN.2 + 34.0,
                    size: 20.0,
                    col: MUTED,
                });
            }
            State::Garage => {
                out.push(Hud::Preview {
                    y: PREVIEW.0,
                    w: PREVIEW.1,
                    h: PREVIEW.2,
                    caption: None,
                });
                let (x, top) = GARAGE_PANEL;
                let sel = Some(self.garage_sel);
                livery_panel(
                    &mut out,
                    x,
                    top,
                    "CHOOSE YOUR CAR",
                    self.car_colors()[0],
                    &self.livery,
                    sel,
                    ("CONTINUE", Color::new(0.1, 0.65, 0.25, 1.0)),
                );
                out.push(Hud::CenterAt {
                    s: "Up/Down: choose   Left/Right or click: change   Enter: continue".into(),
                    y: top + LIVERY_PANEL.1 * (LIVERY_ROWS + 1) as f32 + 40.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
            }
            State::SplitSelect => self.split_select_hud(&mut out),
            State::Lobby => self.lobby_hud(&mut out),
            State::CupSelect => self.dashboard_hud(&mut out),
            State::Shop => self.shop_hud(&mut out),
        }
        out
    }
}

impl Game {
    /// The three drivers of the cup, as a strip along the bottom of the shop (right of the
    /// minimap, under the hint): name, level, style and a small bar for each skill.
    fn rivals_strip(&self, out: &mut Vec<Hud>) {
        let panel = Color::new(0.07, 0.08, 0.12, 0.96);
        let (x0, y0, gap) = (196.0, 818.0, 8.0);
        let (w, h) = ((UI_W - 12.0 - x0 - 2.0 * gap) / 3.0, 70.0);
        out.push(label(x0, y0 - 18.0, 300.0, 16.0, -1, if self.career.active.is_some() { "YOUR RIVALS THIS CUP" } else { "YOUR RIVALS THIS RACE" }, 13.0, LIGHTGRAY));
        let short = ["PAC", "BRK", "COR", "RAC", "OFF", "NOS"];
        for (n, &di) in self.career.field.iter().enumerate() {
            let d = &self.drivers.list[di as usize];
            let x = x0 + n as f32 * (w + gap);
            out.push(boxed(x, y0, w, h, panel, Some((PAINTS[d.paint].1, 2.0)), 8.0));
            let style = match d.personality {
                Personality::Steady => "Steady",
                Personality::Madman => "Madman",
                Personality::Hurricane => "Smooth",
                Personality::Jammin => "Defensive",
            };
            out.push(label(x + 8.0, y0 + 4.0, 118.0, 22.0, -1, d.name, 18.0, WHITE));
            let lv = format!("Lv {}   {}%", d.level, (d.overall() * 100.0).round());
            out.push(label(x + 8.0, y0 + 26.0, 118.0, 18.0, -1, &lv, 13.0, LIGHTGRAY));
            out.push(label(x + 8.0, y0 + 44.0, 118.0, 18.0, -1, style, 13.0, LIGHTGRAY));
            // Skill bars in two columns of three, to the right of the text.
            for (a, name) in short.iter().enumerate() {
                let bx = x + 132.0 + (a / 3) as f32 * 68.0;
                let by = y0 + 5.0 + (a % 3) as f32 * 21.0;
                out.push(label(bx, by, 28.0, 16.0, -1, name, 12.0, LIGHTGRAY));
                out.push(boxed(bx + 28.0, by + 4.0, 34.0, 8.0, Color::new(0.25, 0.27, 0.33, 1.0), None, 4.0));
                out.push(boxed(
                    bx + 28.0,
                    by + 4.0,
                    34.0 * d.skills[a].clamp(0.03, 1.0),
                    8.0,
                    Color::new(0.35, 0.85, 0.45, 1.0),
                    None,
                    4.0,
                ));
            }
        }
    }

    /// The career lobby as a dashboard: the tournaments and the single race on the left, a summary
    /// of your career under them, and every driver ranked on the right.
    fn dashboard_hud(&self, out: &mut Vec<Hud>) {
        let panel = Color::new(0.07, 0.08, 0.12, 0.96);
        let blue = Color::new(0.20, 0.40, 0.55, 0.9);
        out.push(Hud::CenterAt {
            s: "CAREER".into(),
            y: 56.0,
            size: 44.0,
            col: YELLOW,
        });
        out.push(label(DASH_X + 4.0, 82.0, DASH_W, 24.0, -1, "EVENTS", 18.0, LIGHTGRAY));

        // --- Left: the calendar's events as promo cards, soonest first, in a scrolling list ---
        let career = &self.career;
        let my_tier = self.player_tier();
        let list = career.sorted_events(my_tier);
        let green = Color::new(0.5, 1.0, 0.6, 1.0);
        for r in 0..DASH_ROWS {
            let Some(&ei) = list.get(self.dash_top + r) else {
                break;
            };
            let e = career.events[ei];
            let y = DASH_Y + r as f32 * DASH_PITCH;
            let selected = self.cup_sel == self.dash_top + r;
            let closed = !e.full && e.start <= career.day;
            let locked = !e.full && !closed && !e.allows(my_tier);
            let (title, _tagline, emblem, bg, accent, text) = match e.cup {
                Some(c) => {
                    let b = &CUPS[c].banner;
                    let col = |v: [f32; 3]| Color::new(v[0], v[1], v[2], 1.0);
                    (b.title, b.tagline, b.emblem, col(b.bg), col(b.accent), col(b.text))
                }
                None => {
                    // Single races rotate through a few promo lines.
                    const SINGLES: [(&str, &str); 4] = [
                        ("SPRINT SHOWDOWN", "One lap-dash, three rivals, no mercy"),
                        ("CRUMB DASH", "Fast, loose and full of biscuit dust"),
                        ("CARPET CLASH", "Winner takes the shag pile"),
                        ("SOFA SLALOM", "Short, sharp and over in a flash"),
                    ];
                    let (t, g) = SINGLES[e.start as usize % SINGLES.len()];
                    (
                        t,
                        g,
                        "R",
                        Color::new(0.07, 0.24, 0.17, 1.0),
                        Color::new(0.45, 0.95, 0.55, 1.0),
                        Color::new(0.9, 1.0, 0.92, 1.0),
                    )
                }
            };
            let k = if closed || locked { 0.45 } else { 1.0 };
            let tone = |c: Color| Color::new(c.r * k, c.g * k, c.b * k, 1.0);
            let (bg, accent, text) = (tone(bg), tone(accent), tone(text));
            let lift = if selected { 1.3 } else { 0.85 };
            let border = if selected {
                (WHITE, 4.0)
            } else if e.full {
                (YELLOW, 3.0)
            } else {
                (accent, 2.0)
            };
            out.push(boxed(
                DASH_X,
                y,
                DASH_W,
                DASH_H,
                Color::new(bg.r * lift, bg.g * lift, bg.b * lift, 1.0),
                Some(border),
                14.0,
            ));
            // A compact promo card: emblem, title and dates; the rest is in the event's dialog.
            out.push(boxed(DASH_X + 12.0, y + 14.0, 56.0, 56.0, bg, Some((accent, 3.0)), 28.0));
            out.push(label(DASH_X + 12.0, y + 14.0, 56.0, 56.0, 0, emblem, 26.0, accent));
            out.push(label(DASH_X + 80.0, y + 12.0, 290.0, 30.0, -1, title, 23.0, text));
            let when = if e.races() == 1 {
                crate::career::weekday_date(e.start)
            } else {
                format!(
                    "{} - {}",
                    crate::career::weekday_date(e.start),
                    crate::career::weekday_date(e.end())
                )
            };
            out.push(label(DASH_X + 80.0, y + 48.0, 260.0, 22.0, -1, &when, 15.0, accent));
            // Right: length on top, a status pill under it.
            let races = e.races();
            let len = format!("{} RACE{}", races, if races == 1 { "" } else { "S" });
            let bc = if closed { LIGHTGRAY } else { YELLOW };
            // Level with the title, as the status pill is with the dates.
            out.push(label(DASH_X + DASH_W - 130.0, y + 15.0, 118.0, 24.0, 0, &len, 17.0, bc));
            let (status, fill, scol) = if e.full {
                (
                    if e.start == career.day { "TODAY!" } else { "BOOKED" },
                    Color::new(0.35, 0.28, 0.02, 1.0),
                    YELLOW,
                )
            } else if closed {
                ("CLOSED", Color::new(0.2, 0.2, 0.22, 1.0), LIGHTGRAY)
            } else if locked {
                ("TIER LOCKED", Color::new(0.3, 0.06, 0.06, 1.0), Color::new(1.0, 0.45, 0.4, 1.0))
            } else {
                ("OPEN", Color::new(0.04, 0.3, 0.12, 1.0), green)
            };
            out.push(boxed(DASH_X + DASH_W - 130.0, y + 46.0, 118.0, 26.0, fill, Some((scol, 2.0)), 13.0));
            out.push(label(DASH_X + DASH_W - 130.0, y + 46.0, 118.0, 26.0, 0, status, 14.0, scol));
        }
        // A scroll bar beside the list: the thumb shows which part of the events is in view.
        if list.len() > DASH_ROWS {
            let track = DASH_ROWS as f32 * DASH_PITCH - 6.0;
            let thumb = (track * DASH_ROWS as f32 / list.len() as f32).max(24.0);
            let off = (track - thumb) * self.dash_top as f32 / (list.len() - DASH_ROWS) as f32;
            let bx = DASH_X + DASH_W + 4.0;
            out.push(boxed(bx, DASH_Y, 6.0, track, Color::new(0.15, 0.16, 0.2, 1.0), None, 3.0));
            out.push(boxed(bx, DASH_Y + off, 6.0, thumb, LIGHTGRAY, None, 3.0));
            out.push(label(
                DASH_X,
                80.0,
                DASH_W,
                24.0,
                1,
                &format!("{} events - scroll for more", list.len()),
                14.0,
                LIGHTGRAY,
            ));
        }

        // --- Left: your career at a glance ---
        let board = self.scoreboard();
        let rank = board.iter().position(|r| r.player).map_or(1, |p| p + 1);
        let won = self.career.best.iter().filter(|&&b| b == 1).count();
        let booked = match career.today_event() {
            Some(i) => (format!("Race today: {}!", career.events[i].name()), Color::new(0.5, 1.0, 0.6, 1.0)),
            None => match career
                .events
                .iter()
                .filter(|e| e.full && e.start > career.day)
                .min_by_key(|e| e.start)
            {
                Some(e) => (
                    format!(
                        "Next: {} on {} (in {} days)",
                        e.name(),
                        crate::career::short_date(e.start),
                        e.start - career.day
                    ),
                    WHITE,
                ),
                None => ("Nothing booked - join an event".to_string(), LIGHTGRAY),
            },
        };
        out.push(Hud::Rect {
            x: DASH_X,
            y: 576.0,
            w: DASH_W,
            h: 152.0,
            fill: panel,
            border: Some((Color::new(0.3, 0.32, 0.4, 1.0), 2.0)),
            radius: 12.0,
            align: -1,
            lines: vec![
                (format!("TODAY  {}", crate::career::date_text(career.day)), 22.0, YELLOW),
                (booked.0, 19.0, booked.1),
                (format!("Cash ${}   Ranked {} of {}", self.money, rank, board.len()), 19.0, WHITE),
                (
                    format!("{} races   {} wins   {} cups won", self.career.races, self.career.wins, won),
                    17.0,
                    LIGHTGRAY,
                ),
            ],
        });
        let has_race = career.today_event().is_some();
        for (i, (name, col, sel)) in [
            // Faded while nothing is booked for today.
            (
                "Race",
                if has_race {
                    Color::new(0.2, 0.55, 0.25, 1.0)
                } else {
                    Color::new(0.2, 0.3, 0.22, 0.4)
                },
                has_race,
            ),
            ("Calendar", Color::new(0.25, 0.4, 0.6, 1.0), false),
            ("Skip Day", Color::new(0.55, 0.4, 0.15, 1.0), false),
            ("Garage", Color::new(0.4, 0.3, 0.55, 1.0), false),
            ("Menu", Color::new(0.3, 0.3, 0.4, 1.0), false),
        ]
        .into_iter()
        .enumerate()
        {
            let cx = DASH_X + i as f32 * (DASH_BTN_W + DASH_BTN_GAP) + DASH_BTN_W / 2.0;
            let hover = self.mouse.and_then(cup_hit).is_some_and(|h| {
                h == [DashHit::Race, DashHit::Calendar, DashHit::SkipDay, DashHit::Garage, DashHit::Menu][i]
            }) && (i != 0 || has_race);
            // Drawn as boxes rather than `Button`s so every label is the same size (a button
            // shrinks a long label to fit, which made the row uneven).
            let lit = sel || hover;
            let k = if lit { 1.0 } else { 0.7 };
            let fill = Color::new(col.r * k, col.g * k, col.b * k, col.a);
            let edge = if lit { (WHITE, 3.0) } else { (Color::new(0.78, 0.78, 0.78, col.a), 2.0) };
            let text = if lit { YELLOW } else { Color::new(1.0, 1.0, 1.0, col.a.max(0.5)) };
            out.push(Hud::Rect {
                x: cx - DASH_BTN_W / 2.0,
                y: DASH_MENU_Y,
                w: DASH_BTN_W,
                h: 56.0,
                fill,
                border: Some(edge),
                radius: 28.0,
                align: 0,
                lines: vec![(name.to_string(), 14.0, text)],
            });
        }

        // --- Right: all the drivers, most wins first ---
        let (px, pw) = (504.0, UI_W - 12.0 - 504.0);
        out.push(boxed(px, 80.0, pw, 712.0, panel, Some((Color::new(0.3, 0.32, 0.4, 1.0), 2.0)), 12.0));
        out.push(label(px + 12.0, 84.0, 300.0, 24.0, -1, "ALL DRIVERS", 18.0, LIGHTGRAY));
        // Left edge, width and alignment of the rank, name, level, races, wins and cash columns.
        let cols = [(514.0, 34.0, 1), (562.0, 134.0, -1), (700.0, 46.0, 1), (750.0, 56.0, 1), (810.0, 50.0, 1), (866.0, 126.0, 1)];
        for (c, h) in cols.iter().zip(["#", "Driver", "Lv", "Races", "Wins", "Cash"]) {
            out.push(label(c.0, 108.0, c.1, 20.0, c.2, h, 14.0, LIGHTGRAY));
        }
        for (i, r) in board.iter().enumerate() {
            let y = 132.0 + i as f32 * 31.0;
            if r.player {
                out.push(boxed(px + 4.0, y - 1.0, pw - 8.0, 29.0, blue, None, 6.0));
            }
            let col = if r.player { YELLOW } else { WHITE };
            let cells = [
                (i + 1).to_string(),
                r.name.to_string(),
                r.level.map_or("-".to_string(), |l| l.to_string()),
                r.races.to_string(),
                r.wins.to_string(),
                format!("${}", r.money),
            ];
            for (c, s) in cols.iter().zip(&cells) {
                out.push(label(c.0, y, c.1, 26.0, c.2, s, 20.0, col));
            }
        }
        if !self.dash_msg.is_empty() {
            out.push(Hud::CenterAt {
                s: self.dash_msg.clone(),
                y: 822.0,
                size: 22.0,
                col: YELLOW,
            });
        }
        out.push(Hud::CenterAt {
            s: "Up/Down: scroll   Enter: join   R: race   N: skip day   C: calendar   G: garage   M: menu".into(),
            y: 852.0,
            size: 17.0,
            col: LIGHTGRAY,
        });
        // A dialog shades the dashboard behind it, so its own text is the only text that reads.
        if self.cal_open || self.ev_dialog.is_some() {
            out.push(boxed(-2000.0, 0.0, UI_W + 4000.0, UI_H, Color::new(0.0, 0.0, 0.0, 0.7), None, 0.0));
        }
        if self.cal_open {
            self.calendar_hud(out);
        }
        if let Some(i) = self.ev_dialog {
            self.event_dialog_hud(out, i);
        }
    }

    /// The dialog for one event: its promo banner, who may enter and what each race pays by place,
    /// which depends on the tier of the rivals in that race.
    fn event_dialog_hud(&self, out: &mut Vec<Hud>, i: usize) {
        let Some(&e) = self.career.events.get(i) else {
            return;
        };
        let career = &self.career;
        let (x0, y0, w, h) = DLG;
        let tier_col = [
            Color::new(0.65, 0.75, 0.85, 1.0),
            Color::new(0.5, 0.9, 0.55, 1.0),
            Color::new(1.0, 0.65, 0.25, 1.0),
            Color::new(0.95, 0.45, 0.85, 1.0),
        ];
        let col = |v: [f32; 3]| Color::new(v[0], v[1], v[2], 1.0);
        let (title, tagline, emblem, bg, accent, text) = match e.cup {
            Some(c) => {
                let b = &CUPS[c].banner;
                (b.title, b.tagline, b.emblem, col(b.bg), col(b.accent), col(b.text))
            }
            None => (
                "SINGLE RACE",
                "One race against three rivals - prize money, no points",
                "R",
                Color::new(0.07, 0.24, 0.17, 1.0),
                Color::new(0.45, 0.95, 0.55, 1.0),
                Color::new(0.9, 1.0, 0.92, 1.0),
            ),
        };
        let panel = Color::new(0.05, 0.06, 0.10, 1.0);
        out.push(boxed(x0, y0, w, h, panel, Some((accent, 4.0)), 18.0));
        // Promo banner.
        out.push(boxed(x0 + 16.0, y0 + 16.0, w - 32.0, 128.0, bg, Some((accent, 3.0)), 14.0));
        out.push(boxed(x0 + 34.0, y0 + 36.0, 88.0, 88.0, panel, Some((accent, 4.0)), 44.0));
        out.push(label(x0 + 34.0, y0 + 36.0, 88.0, 88.0, 0, emblem, 40.0, accent));
        out.push(label(x0 + 146.0, y0 + 22.0, w - 180.0, 48.0, -1, title, 38.0, text));
        out.push(label(x0 + 146.0, y0 + 70.0, w - 180.0, 26.0, -1, tagline, 18.0, accent));
        let when = if e.races() == 1 {
            crate::career::weekday_date(e.start)
        } else {
            format!("{} - {}", crate::career::weekday_date(e.start), crate::career::weekday_date(e.end()))
        };
        out.push(label(
            x0 + 146.0,
            y0 + 98.0,
            w - 180.0,
            26.0,
            -1,
            &format!("{}   |   {} race{}", when, e.races(), if e.races() == 1 { "" } else { "s" }),
            18.0,
            text,
        ));
        // Who may enter.
        let tier = self.player_tier();
        let ok = e.allows(tier);
        let (yes, no) = (Color::new(0.5, 1.0, 0.6, 1.0), Color::new(1.0, 0.45, 0.4, 1.0));
        out.push(label(x0 + 30.0, y0 + 156.0, 360.0, 28.0, -1, &format!("ENTRY: {}", e.entry_text()), 20.0, YELLOW));
        out.push(label(
            x0 + 400.0,
            y0 + 156.0,
            w - 430.0,
            28.0,
            1,
            &format!("You are {} tier{}", crate::career::TIERS[tier], if ok { "" } else { " - cannot enter" }),
            20.0,
            if ok { yes } else { no },
        ));
        // When it is announced, joinable and starts, and how long its races are.
        let left = e.start.saturating_sub(career.day);
        let starts = match left {
            0 => "starts today".to_string(),
            1 => "starts tomorrow".to_string(),
            n => format!("starts in {n} days"),
        };
        let info = format!(
            "Announced {}  |  Join by {}  |  {}  |  {} laps a race",
            crate::career::short_date(e.appears),
            crate::career::short_date(e.start.saturating_sub(1)),
            starts,
            crate::car::LAPS
        );
        out.push(label(x0 + 30.0, y0 + 186.0, w - 60.0, 24.0, -1, &info, 16.0, LIGHTGRAY));
        // Winnings table: one roomy card per race. Click one to see its track.
        let ty = y0 + 218.0;
        let cols = [(34.0, 44.0, -1), (84.0, 150.0, -1), (240.0, 190.0, 0), (446.0, 78.0, 1), (526.0, 78.0, 1), (606.0, 78.0, 1), (686.0, 78.0, 1)];
        for (c, hd) in cols.iter().zip(["Race", "Day", "Rivals", "1st", "2nd", "3rd", "4th"]) {
            out.push(label(x0 + c.0, ty, c.1, 20.0, c.2, hd, 15.0, LIGHTGRAY));
        }
        let hover_row = self.mouse.and_then(|p| dlg_row_hit(p, e.races()));
        for k in 0..e.races() {
            let y = DLG_ROW0 + k as f32 * DLG_ROW_PITCH;
            let t = e.race_tier(k);
            let tc = tier_col[t];
            let lit = hover_row == Some(k as usize);
            out.push(boxed(
                x0 + 20.0,
                y,
                w - 40.0,
                DLG_ROW_H,
                blend(Color::new(0.11, 0.12, 0.17, 1.0), tc, if lit { 0.22 } else { 0.06 }),
                Some((if lit { WHITE } else { tc }, if lit { 3.0 } else { 1.0 })),
                12.0,
            ));
            // First line: race number, day, rivals and the prizes.
            let line1 = y + 8.0;
            out.push(label(x0 + cols[0].0, line1, cols[0].1, 32.0, -1, &format!("{}", k + 1), 24.0, YELLOW));
            out.push(label(x0 + cols[1].0, line1, cols[1].1, 32.0, -1, &crate::career::weekday_date(e.start + k), 19.0, WHITE));
            out.push(boxed(
                x0 + cols[2].0,
                line1,
                cols[2].1,
                32.0,
                Color::new(tc.r * 0.25, tc.g * 0.25, tc.b * 0.25, 1.0),
                Some((tc, 2.0)),
                16.0,
            ));
            out.push(label(
                x0 + cols[2].0,
                line1,
                cols[2].1,
                32.0,
                0,
                &format!("{}  x{:.1}", crate::career::TIERS[t], crate::career::TIER_PAY[t] as f32 / 100.0),
                16.0,
                tc,
            ));
            for (p, c) in cols[3..].iter().enumerate() {
                let c1 = if p == 0 { YELLOW } else { WHITE };
                out.push(label(x0 + c.0, line1, c.1, 32.0, c.2, &format!("${}", e.race_prize(k, p + 1)), 19.0, c1));
            }
            // Second line: the race's theme.
            {
                let m = e.race_map(k);
                let theme = crate::track::spec::THEME_NAMES[m.theme];
                out.push(label(x0 + 34.0, y + 46.0, 360.0, 22.0, -1, &format!("Theme: {theme}"), 15.0, LIGHTGRAY));
                out.push(label(x0 + 400.0, y + 46.0, w - 440.0, 22.0, 1, "Click to view the track >", 14.0, YELLOW));
            }
        }
        // Totals and rules.
        let by = DLG_ROW0 + e.races() as f32 * DLG_ROW_PITCH + 6.0;
        let pts = crate::career::POINTS;
        let lines = match e.cup {
            Some(c) => vec![
                format!(
                    "Championship points per race: 1st {}   2nd {}   3rd {}   4th {}",
                    pts[0], pts[1], pts[2], pts[3]
                ),
                format!(
                    "Cup bonus: 1st ${}   2nd ${}   (top two unlocks the next cup)",
                    crate::career::cup_bonus(c, 1),
                    crate::career::cup_bonus(c, 2)
                ),
                format!("Win every race and the cup for ${}", e.top_prize()),
            ],
            None => vec![format!("Win it for ${}  -  no championship points", e.top_prize())],
        };
        for (n, l) in lines.iter().enumerate() {
            out.push(label(x0 + 30.0, by + n as f32 * 26.0, w - 60.0, 24.0, -1, l, 17.0, WHITE));
        }
        out.push(label(
            x0 + 30.0,
            DLG_BTN.0 - 70.0,
            w - 60.0,
            22.0,
            -1,
            "Joining books these days. A booked event you do not start on its first day is missed.",
            15.0,
            LIGHTGRAY,
        ));
        // Why it cannot be joined (or what just went wrong), and the buttons.
        let problem = if e.full { None } else { career.join_problem(i, Some(tier)) };
        let msg = if !self.dlg_msg.is_empty() {
            self.dlg_msg.clone()
        } else {
            problem.map(String::from).unwrap_or_default()
        };
        if !msg.is_empty() {
            out.push(label(x0 + 30.0, DLG_BTN.0 - 44.0, w - 60.0, 28.0, 0, &msg, 20.0, no));
        }
        let hover = self.mouse.and_then(dlg_hit);
        out.push(Hud::Button {
            dx: DLG_BTN.3,
            y: DLG_BTN.0,
            w: DLG_BTN.1,
            h: DLG_BTN.2,
            label: if e.full { "Leave Event" } else { "Join Event" }.into(),
            col: if e.full {
                Color::new(0.6, 0.2, 0.2, 1.0)
            } else if problem.is_some() {
                Color::new(0.3, 0.3, 0.32, 1.0)
            } else {
                Color::new(0.2, 0.55, 0.25, 1.0)
            },
            selected: (e.full && !e.started) || problem.is_none() || hover == Some(DlgHit::Join),
        });
        out.push(Hud::Button {
            dx: DLG_BTN.4,
            y: DLG_BTN.0,
            w: DLG_BTN.1,
            h: DLG_BTN.2,
            label: "Close".into(),
            col: Color::new(0.3, 0.3, 0.4, 1.0),
            selected: hover == Some(DlgHit::Close),
        });
        if let Some(k) = self.ev_preview {
            // The chosen race's track, over the whole dialog (the picture itself is an image node
            // the minimap plugin places at `TRACK_VIEW`).
            let m = e.race_map(k);
            let t = e.race_tier(k);
            out.push(boxed(x0, y0, w, h, panel, Some((accent, 4.0)), 18.0));
            out.push(label(
                x0 + 30.0,
                y0 + 22.0,
                w - 60.0,
                48.0,
                0,
                &format!("RACE {} - {}", k + 1, title),
                34.0,
                accent,
            ));
            let theme = crate::track::spec::THEME_NAMES[m.theme];
            let details = format!("Theme: {theme}");
            out.push(label(x0 + 30.0, y0 + 80.0, w - 60.0, 28.0, 0, &details, 18.0, LIGHTGRAY));
            let (vx, vy, vw, vh) = TRACK_VIEW;
            out.push(boxed(vx - 6.0, vy - 6.0, vw + 12.0, vh + 12.0, Color::new(0.02, 0.02, 0.04, 1.0), Some((accent, 3.0)), 8.0));
            let below = vy + vh + 22.0;
            out.push(label(
                x0 + 30.0,
                below,
                w - 60.0,
                28.0,
                0,
                &format!(
                    "Rivals: {} tier   |   1st ${}   2nd ${}   3rd ${}   4th ${}",
                    crate::career::TIERS[t],
                    e.race_prize(k, 1),
                    e.race_prize(k, 2),
                    e.race_prize(k, 3),
                    e.race_prize(k, 4)
                ),
                19.0,
                WHITE,
            ));
            out.push(label(
                x0 + 30.0,
                DLG_BTN.0 + 14.0,
                w - 60.0,
                28.0,
                0,
                "Click anywhere or press Backspace to go back",
                18.0,
                YELLOW,
            ));
        }
    }

    /// The calendar overlay: one month as a grid with the booked events marked.
    fn calendar_hud(&self, out: &mut Vec<Hud>) {
        use crate::career::{month_view, MONTHS, WEEKDAYS};
        let career = &self.career;
        let mv = month_view(career.day, self.cal_month);
        let (x0, y0, w, h) = CAL_PANEL;
        out.push(boxed(x0, y0, w, h, Color::new(0.05, 0.06, 0.10, 1.0), Some((YELLOW, 3.0)), 16.0));
        out.push(Hud::CenterAt {
            s: format!("{} {}", MONTHS[mv.month as usize - 1], mv.year),
            y: y0 + 52.0,
            size: 40.0,
            col: YELLOW,
        });
        let (cw, ch, gx, gy) = ((w - 40.0) / 7.0, 88.0, x0 + 20.0, y0 + 130.0);
        for (i, d) in WEEKDAYS.iter().enumerate() {
            out.push(label(gx + i as f32 * cw, gy - 28.0, cw, 24.0, 0, d, 16.0, LIGHTGRAY));
        }
        for d in 0..mv.days {
            let cell = mv.weekday + d as usize;
            let (col, row) = (cell % 7, cell / 7);
            let (x, y) = (gx + col as f32 * cw, gy + row as f32 * ch);
            let day = mv.first + d as i64;
            let ev = (day >= 0).then(|| career.booked_on(day as u32)).flatten();
            let past = day < career.day as i64;
            let today = day == career.day as i64;
            let fill = match ev {
                Some(e) => {
                    let a = event_color(e);
                    Color::new(a.r * 0.6, a.g * 0.6, a.b * 0.6, 1.0)
                }
                None => Color::new(0.12, 0.13, 0.18, 1.0),
            };
            let border = if today { (WHITE, 4.0) } else { (Color::new(0.25, 0.27, 0.35, 1.0), 1.0) };
            out.push(boxed(x + 2.0, y + 2.0, cw - 4.0, ch - 4.0, fill, Some(border), 8.0));
            let dim = if past { LIGHTGRAY } else { WHITE };
            out.push(label(x + 8.0, y + 4.0, 40.0, 24.0, -1, &(d + 1).to_string(), 18.0, dim));
            if let Some(e) = ev {
                let name = e.name().split(' ').next().unwrap_or("");
                out.push(label(x + 2.0, y + 34.0, cw - 4.0, 22.0, 0, name, 15.0, WHITE));
                let k = day as u32 - e.start + 1;
                out.push(label(x + 2.0, y + 56.0, cw - 4.0, 22.0, 0, &format!("{}/{}", k, e.races()), 15.0, YELLOW));
            }
        }
        // The booked events still to come, soonest first.
        let mut next: Vec<_> = career.events.iter().filter(|e| e.full && e.end() >= career.day).collect();
        next.sort_by_key(|e| e.start);
        let text = if next.is_empty() {
            "No races booked yet".to_string()
        } else {
            let list: Vec<String> = next
                .iter()
                .take(4)
                .map(|e| format!("{} {}", crate::career::short_date(e.start), e.name()))
                .collect();
            format!("Coming up: {}", list.join("   "))
        };
        // Clear of the Close button under it.
        out.push(label(x0 + 20.0, y0 + h - 104.0, w - 40.0, 28.0, 0, &text, 18.0, WHITE));
        let hit = self.mouse.and_then(cal_hit);
        let (nw, nh, ny) = CAL_NAV;
        let (lx, rx) = cal_nav_x();
        let blue = Color::new(0.25, 0.4, 0.6, 1.0);
        for (x, name, which) in [(lx, "< Prev", CalHit::Prev), (rx, "Next >", CalHit::Next)] {
            out.push(Hud::Button {
                dx: x + nw / 2.0 - UI_W / 2.0,
                y: ny,
                w: nw,
                h: nh,
                label: name.into(),
                col: blue,
                selected: hit == Some(which),
            });
        }
        out.push(Hud::Button {
            dx: 0.0,
            y: CAL_CLOSE.2,
            w: CAL_CLOSE.0,
            h: CAL_CLOSE.1,
            label: "Close".into(),
            col: Color::new(0.3, 0.3, 0.4, 1.0),
            selected: hit == Some(CalHit::Close),
        });
    }
}

/// The shared look of menus, dialogs and race cards: a dark card with a cool edge.
const PANEL: Color = Color::new(0.06, 0.07, 0.10, 0.92);
const PANEL_EDGE: Color = Color::new(0.3, 0.32, 0.4, 1.0);
/// A row inside a panel, and the dim text of hints and secondary values.
const ROW: Color = Color::new(0.12, 0.13, 0.18, 0.96);
const MUTED: Color = Color::new(0.62, 0.65, 0.72, 1.0);
/// Menu buttons: an ordinary entry, and Back / Quit / Leave.
const BTN: Color = Color::new(0.16, 0.36, 0.78, 1.0);
const BTN_BACK: Color = Color::new(0.32, 0.34, 0.42, 1.0);
/// Gold, silver and bronze for the top three places.
const MEDALS: [Color; 3] = [
    Color::new(1.0, 0.82, 0.2, 1.0),
    Color::new(0.8, 0.84, 0.9, 1.0),
    Color::new(0.85, 0.55, 0.3, 1.0),
];

/// Width of `s` in the UI font (monospaced) at `size`.
/// The game version (`version::label`), small in the top-right corner of the title screen and the
/// main menu.
fn version_tag(out: &mut Vec<Hud>) {
    let s = crate::version::label();
    let size = 18.0;
    out.push(Hud::Text {
        x: UI_W - text_w(&s, size) - 14.0,
        y: 26.0,
        s,
        size,
        col: MUTED,
    });
}

fn text_w(s: &str, size: f32) -> f32 {
    s.chars().count() as f32 * size * 0.6
}

/// A big title centred across the window, baseline at `y`, with a drop shadow so it reads over
/// any scenery.
fn title(out: &mut Vec<Hud>, s: &str, y: f32, size: f32, col: Color) {
    let off = (size * 0.06).max(2.0);
    for (dy, c) in [(off, Color::new(0.0, 0.0, 0.0, 0.85)), (0.0, col)] {
        out.push(Hud::CenterAt {
            s: s.to_string(),
            y: y + dy,
            size,
            col: c,
        });
    }
}

/// A rounded label sized to its text, top-left at `x`,`y`: the race info and page headings.
fn chip(x: f32, y: f32, s: &str, size: f32, col: Color, edge: Color) -> Hud {
    Hud::Rect {
        x,
        y,
        w: text_w(s, size) + 28.0,
        h: size * 1.5,
        fill: PANEL,
        border: Some((edge, 2.0)),
        radius: size * 0.75,
        align: 0,
        lines: vec![(s.to_string(), size, col)],
    }
}

/// `chip` centred across the window.
fn chip_center(y: f32, s: &str, size: f32, col: Color, edge: Color) -> Hud {
    chip((UI_W - text_w(s, size) - 28.0) / 2.0, y, s, size, col, edge)
}

/// A results table: one card per row from top `y`, `w` wide at `x`. Each row is (name, its car
/// colour, the right-hand value, whether it is a player's car). The place number is gold, silver
/// or bronze for the top three, and players' rows get a yellow edge.
fn table(out: &mut Vec<Hud>, x: f32, y: f32, w: f32, rows: &[(String, Color, String, bool)]) {
    let (h, pitch) = (40.0, 46.0);
    for (i, (name, col, right, me)) in rows.iter().enumerate() {
        let ry = y + pitch * i as f32;
        let edge = if *me { Some((YELLOW, 2.0)) } else { None };
        out.push(boxed(x, ry, w, h, ROW, edge, 10.0));
        let place = MEDALS.get(i).copied().unwrap_or(LIGHTGRAY);
        out.push(label(x + 6.0, ry, 40.0, h, 0, &format!("{}", i + 1), 26.0, place));
        // The car's colour as a stripe, then the name.
        out.push(boxed(x + 48.0, ry + 8.0, 8.0, h - 16.0, *col, None, 4.0));
        let name_col = if *me { YELLOW } else { WHITE };
        out.push(label(x + 64.0, ry, w - 170.0, h, -1, name, 24.0, name_col));
        if !right.is_empty() {
            out.push(label(x + w - 120.0, ry, 112.0, h, 1, right, 22.0, MUTED));
        }
    }
}

/// `a` moved `t` of the way towards `b`.
fn blend(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, 1.0)
}

/// An event's colour: its cup's accent, or green for a single race.
fn event_color(e: &crate::career::Event) -> Color {
    match e.cup {
        Some(c) => {
            let a = CUPS[c].banner.accent;
            Color::new(a[0], a[1], a[2], 1.0)
        }
        None => Color::new(0.45, 0.95, 0.55, 1.0),
    }
}

/// A colour scaled towards black.
fn shade(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, 1.0)
}

/// A box with no text.
fn boxed(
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
fn label(x: f32, y: f32, w: f32, h: f32, align: i32, s: &str, size: f32, col: Color) -> Hud {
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

/// A small picture of part slot `slot` in a square of side `sz` at `x`,`y`, built from rounded
/// boxes (there are no image assets): engine block, tyre, spring, wing, car body, nitro bottle.
fn slot_icon(out: &mut Vec<Hud>, slot: usize, x: f32, y: f32, sz: f32, col: Color) {
    let dark = shade(col, 0.45);
    let light = Color::new(
        (col.r + 0.45).min(1.0),
        (col.g + 0.45).min(1.0),
        (col.b + 0.45).min(1.0),
        1.0,
    );
    let mut r = |ux: f32, uy: f32, uw: f32, uh: f32, c: Color, rad: f32| {
        out.push(boxed(x + ux * sz, y + uy * sz, uw * sz, uh * sz, c, None, rad * sz));
    };
    match slot {
        0 => {
            // Engine: block, three pistons, a pulley and an exhaust.
            r(0.15, 0.40, 0.70, 0.45, col, 0.08);
            for i in 0..3 {
                r(0.22 + i as f32 * 0.21, 0.16, 0.14, 0.28, light, 0.04);
            }
            r(0.02, 0.52, 0.16, 0.22, dark, 0.08);
            r(0.84, 0.52, 0.14, 0.12, dark, 0.04);
        }
        1 => {
            // Tyre: rubber, rim and hub.
            r(0.04, 0.04, 0.92, 0.92, dark, 0.46);
            r(0.22, 0.22, 0.56, 0.56, col, 0.28);
            r(0.40, 0.40, 0.20, 0.20, light, 0.10);
        }
        2 => {
            // Suspension: a spring between two plates.
            r(0.18, 0.06, 0.64, 0.10, light, 0.04);
            r(0.18, 0.84, 0.64, 0.10, light, 0.04);
            for i in 0..5 {
                r(0.24 + (i % 2) as f32 * 0.12, 0.20 + i as f32 * 0.125, 0.40, 0.07, col, 0.035);
            }
        }
        3 => {
            // Aero: a wing on its stand with end plates.
            r(0.04, 0.16, 0.92, 0.18, col, 0.06);
            r(0.04, 0.06, 0.08, 0.40, light, 0.03);
            r(0.88, 0.06, 0.08, 0.40, light, 0.03);
            r(0.46, 0.34, 0.08, 0.30, dark, 0.02);
            r(0.26, 0.64, 0.48, 0.24, dark, 0.10);
        }
        4 => {
            // Body: side view of a car.
            r(0.05, 0.46, 0.90, 0.28, col, 0.12);
            r(0.28, 0.22, 0.44, 0.30, light, 0.10);
            r(0.14, 0.62, 0.22, 0.22, dark, 0.11);
            r(0.64, 0.62, 0.22, 0.22, dark, 0.11);
        }
        _ => {
            // Nitro: a bottle with a flame trailing from it.
            let flame = Color::new(1.0, 0.65, 0.2, 1.0);
            r(0.30, 0.28, 0.34, 0.64, col, 0.10);
            r(0.40, 0.10, 0.14, 0.20, light, 0.04);
            r(0.36, 0.04, 0.22, 0.08, dark, 0.03);
            r(0.66, 0.50, 0.30, 0.12, flame, 0.06);
            r(0.66, 0.70, 0.22, 0.09, flame, 0.04);
        }
    }
}

/// Race gauges: a round speedometer (scale runs to 1.6x top speed so nitro does not pin it, red
/// past 1.2x) with the gear in it, the nitro tank bar under it, then the place (big) and the lap.
fn gauges(out: &mut Vec<Hud>, car: &Car, half: bool, (lap, place): (u32, u32)) {
    let cap = car.nitro_capacity();
    out.push(Hud::Gauges {
        speed: (car.speed / (1.6 * car.top_speed())).clamp(0.0, 1.0),
        red: 0.75,
        gear: car.gear(),
        nitro: if cap > 0.0 { car.nitro_fuel / cap } else { 0.0 },
        lines: vec![
            crate::career::ordinal(place).to_string(),
            format!("Lap {}/{}", lap, LAPS),
        ],
        half,
    });
}

/// A small picture for the Tuning tab: three sliders with their knobs.
fn tuning_icon(out: &mut Vec<Hud>, x: f32, y: f32, sz: f32, col: Color) {
    for (i, knob) in [0.3_f32, 0.7, 0.45].into_iter().enumerate() {
        let ty = y + (0.12 + i as f32 * 0.32) * sz;
        out.push(boxed(x, ty + 0.05 * sz, sz, 0.1 * sz, shade(col, 0.5), None, 0.05 * sz));
        out.push(boxed(x + (knob - 0.12) * sz, ty - 0.02 * sz, 0.24 * sz, 0.24 * sz, col, None, 0.12 * sz));
    }
}

/// Break `s` into lines of at most `n` characters, at spaces.
fn wrap(s: &str, n: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.len() + 1 + word.len() <= n => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

impl Game {
    /// The shop: the car on its turntable between a bar chart of its stats and a description of
    /// what the cursor is on, a carousel of categories with the options (or the
    /// tuning sliders) of the chosen one below it, and the Race button.
    fn shop_hud(&self, out: &mut Vec<Hud>) {
        let (mx, my, mw, mh) = crate::ui::MENU_BTN;
        out.push(Hud::Rect {
            x: mx,
            y: my,
            w: mw,
            h: mh,
            fill: Color::new(0.07, 0.08, 0.12, 0.96),
            border: Some((Color::new(0.45, 0.45, 0.55, 1.0), 2.0)),
            radius: 8.0,
            align: 0,
            lines: vec![(
                if self.saved_race.is_some() {
                    "BACK TO RACE [Tab]"
                } else if self.shop_hidden {
                    "SHOW MENU [Tab]"
                } else {
                    "HIDE MENU [Tab]"
                }
                .to_string(),
                16.0,
                WHITE,
            )],
        });
        if self.shop_hidden {
            return;
        }
        let green = Color::new(0.45, 0.95, 0.5, 1.0);
        let red = Color::new(0.95, 0.4, 0.35, 1.0);
        let grey = Color::new(0.3, 0.32, 0.4, 1.0);
        let panel = Color::new(0.07, 0.08, 0.12, 0.96);
        let sel = self.shop_sel;

        // The car, with a caption naming the part just fitted.
        let caption = (self.shop_flash > 0.0).then(|| {
            let i = self.shop_last;
            let c = SLOT_COLORS[i];
            let a = (self.shop_flash / FLASH_TIME * 2.0).min(1.0);
            (
                format!(
                    "{} FITTED!",
                    PARTS[i][self.tune.fitted[i] as usize].name.to_uppercase()
                ),
                Color::new(c.r, c.g, c.b, a),
            )
        });
        if self.shop_tab != 2 {
            out.push(Hud::Preview {
                y: PREVIEW.0,
                w: PREVIEW.1,
                h: PREVIEW.2,
                caption,
            });
        } else {
            self.car_headline(out);
        }

        // Stat bars: what the car is like now, and how the part under the cursor would change it.
        let kind = self.livery.kind;
        let (now, next) = if self.shop_tab == 2 && self.mode == Mode::Career {
            // Browsing cars: the design under the cursor (the car you own, or a stock one) beside
            // the one you drive.
            let k = self.shop_car;
            let shown = self.fleet_car(k).map_or_else(Tune::default, |c| c.1);
            (
                if self.career.fleet.is_empty() { Tune::default().mods().stats() } else { self.tune.mods_for(kind).stats() },
                shown.mods_for(k).stats(),
            )
        } else {
            (self.tune.mods_for(kind).stats(), self.preview_tune().mods_for(kind).stats())
        };
        let (bx, bw) = (136.0, 124.0);
        out.push(boxed(
            12.0,
            PREVIEW.0,
            260.0,
            PREVIEW.2,
            panel,
            Some((grey, 2.0)),
            12.0,
        ));
        for (i, name) in STAT_NAMES.iter().enumerate() {
            let y = PREVIEW.0 + 6.0 + 24.0 * i as f32;
            out.push(label(22.0, y - 3.0, 108.0, 24.0, -1, name, 15.0, LIGHTGRAY));
            out.push(boxed(
                bx,
                y + 3.0,
                bw,
                12.0,
                Color::new(0.16, 0.17, 0.22, 1.0),
                None,
                6.0,
            ));
            let (lo, hi) = (now[i].min(next[i]), now[i].max(next[i]));
            let blue = Color::new(0.4, 0.65, 1.0, 1.0);
            if lo > 0.01 {
                out.push(boxed(bx, y + 3.0, bw * lo, 12.0, blue, None, 6.0));
            }
            if hi - lo > 0.01 {
                let c = if next[i] > now[i] { green } else { red };
                out.push(boxed(
                    bx + bw * lo,
                    y + 3.0,
                    bw * (hi - lo),
                    12.0,
                    c,
                    None,
                    3.0,
                ));
            }
        }

        // What the cursor is on.
        let mut lines = vec![];
        let accent = if sel < SLOTS { SLOT_COLORS[sel] } else { grey };
        if sel < SLOTS {
            let o = self.tune_view[sel];
            let p = &PARTS[sel][o];
            lines.push((format!("{} - {}", SLOT_NAMES[sel], p.name), 22.0, WHITE));
            let status = if self.tune.fitted[sel] as usize == o {
                ("Installed".to_string(), green)
            } else if self.tune.is_owned(sel, o) {
                ("Owned - Enter to fit".to_string(), LIGHTGRAY)
            } else if self.mode == Mode::Quick {
                ("Free - Enter to fit".to_string(), YELLOW)
            } else if self.money >= p.price {
                (format!("${} - Enter to buy", p.price), YELLOW)
            } else {
                (format!("${} - not enough cash", p.price), red)
            };
            lines.push((status.0, 18.0, status.1));
            lines.push((p.hint.to_string(), 17.0, LIGHTGRAY));
        } else if sel < TUNE_ROWS {
            let d = sel - SLOTS;
            lines.push((DIAL_NAMES[d].to_string(), 22.0, WHITE));
            for l in wrap(crate::car::DIAL_HINTS[d], 27) {
                lines.push((l, 16.0, LIGHTGRAY));
            }
        } else if sel == TUNE_ROWS + 3 {
            let r = self.shop_paint;
            lines.push((PAINT_LABELS[r].to_string(), 22.0, WHITE));
            for l in wrap("Left / Right or click to change. Your car shows it at once.", 27) {
                lines.push((l, 16.0, LIGHTGRAY));
            }
        } else if sel == TUNE_ROWS + 2 {
            let k = self.shop_car;
            lines.push((KIND_NAMES[k].to_string(), 22.0, WHITE));
            let status = if self.owns_design(k) {
                ("Owned".to_string(), green)
            } else if self.money >= CAR_PRICES[k] {
                (format!("${} - Enter to buy", CAR_PRICES[k]), YELLOW)
            } else {
                (format!("${} - not enough cash", CAR_PRICES[k]), red)
            };
            lines.push((status.0, 18.0, status.1));
            for l in wrap(KIND_INFO[k], 27) {
                lines.push((l, 16.0, LIGHTGRAY));
            }
        } else {
            lines.push(("Ready?".to_string(), 22.0, WHITE));
            lines.push((
                "Your parts and settings are saved.".to_string(),
                17.0,
                LIGHTGRAY,
            ));
        }
        out.push(Hud::Rect {
            x: UI_W - 12.0 - 244.0,
            y: PREVIEW.0,
            w: 244.0,
            h: PREVIEW.2,
            fill: panel,
            border: Some((shade(accent, 0.8), 2.0)),
            radius: 12.0,
            align: -1,
            lines,
        });

        // The parent selector: Upgrades (carousel and options) or Tuning (dials), over one card
        // that holds the chosen tab's content.
        let orange = Color::new(1.0, 0.65, 0.2, 1.0);
        let ups = self.shop_tab == 0;
        let tab_cols = [YELLOW, orange, Color::new(0.45, 0.8, 1.0, 1.0), Color::new(1.0, 0.5, 0.75, 1.0)];
        let ntabs = tab_count();
        // (On the car carousel the tabs show once the car in the middle is one you own.)
        let tabs_shown = self.shop_tab != 2 || self.owns_design(self.shop_car);
        for (slot, t) in SHOWN_TABS.into_iter().enumerate().filter(|_| tabs_shown) {
            let (x, y, w, h) = tab_rect(slot, ntabs);
            let col = tab_cols[t];
            let on = t == self.shop_tab;
            let border = if on && self.shop_row == 0 {
                (WHITE, 4.0)
            } else if on {
                (shade(col, 0.9), 3.0)
            } else {
                (grey, 2.0)
            };
            out.push(Hud::Rect {
                x,
                y,
                w,
                h,
                fill: if on { shade(col, 0.28) } else { panel },
                border: Some(border),
                radius: 12.0,
                align: 0,
                lines: vec![(TABS[t].to_string(), 24.0, if on { col } else { shade(col, 0.55) })],
            });
            let ic = if on { col } else { shade(col, 0.55) };
            if t == 0 {
                slot_icon(out, 0, x + 16.0, y + (h - 32.0) / 2.0, 32.0, ic);
            } else if t == 3 {
                slot_icon(out, 3, x + 16.0, y + (h - 32.0) / 2.0, 32.0, ic);
            } else {
                tuning_icon(out, x + 16.0, y + (h - 32.0) / 2.0, 32.0, ic);
            }
        }
        let tcol = tab_cols[self.shop_tab];
        out.push(boxed(
            12.0,
            PANEL_Y,
            UI_W - 24.0,
            PANEL_H,
            Color::new(0.04, 0.05, 0.08, 0.96),
            Some((shade(tcol, 0.7), 2.0)),
            14.0,
        ));

        // The carousel: the category under the cursor in the middle, its neighbours dimmed.
        let cat = self.shop_cat;
        for off in (-1..=1).filter(|_| ups) {
            let (x, y, w, h) = carousel_rect(off);
            let c = cat_at(cat, off);
            let col = SLOT_COLORS[c];
            let mid = off == 0;
            let lines = if mid {
                let sub = format!("Fitted: {}", PARTS[c][self.tune.fitted[c] as usize].name);
                vec![
                    (SLOT_NAMES[c].to_uppercase(), 34.0, col),
                    (sub, 16.0, LIGHTGRAY),
                ]
            } else {
                vec![(SLOT_NAMES[c].to_string(), 22.0, shade(col, 0.6))]
            };
            let border = if mid && self.shop_row == 1 {
                (WHITE, 4.0)
            } else if mid {
                (shade(col, 0.9), 3.0)
            } else {
                (grey, 2.0)
            };
            out.push(Hud::Rect {
                x,
                y,
                w,
                h,
                fill: if mid { shade(col, 0.2) } else { panel },
                border: Some(border),
                radius: 14.0,
                align: if mid { 0 } else { 1 },
                lines,
            });
            if mid {
                slot_icon(out, c, x + 18.0, y + (h - 52.0) / 2.0, 52.0, col);
            } else {
                slot_icon(out, c, x + 14.0, y + (h - 38.0) / 2.0, 38.0, shade(col, 0.6));
            }
        }
        for c in (0..CATS).filter(|_| ups) {
            let (d, gap) = (10.0, 22.0);
            let x = (UI_W - gap * (CATS - 1) as f32) / 2.0 + gap * c as f32 - d / 2.0;
            let col = if c == cat { SLOT_COLORS[c] } else { grey };
            out.push(boxed(x, DOTS_Y, d, d, col, None, d / 2.0));
        }

        if ups {
            // One card per option of the shown part slot.
            let col = SLOT_COLORS[cat];
            for o in 0..OPTIONS {
                let c = option_pos(o);
                let part = &PARTS[cat][o];
                let fitted = self.tune.fitted[cat] as usize == o;
                let owned = self.tune.is_owned(cat, o);
                let cursor = self.shop_row == 2 && self.tune_view[cat] == o;
                let fill = if fitted {
                    shade(col, 0.32)
                } else if owned {
                    Color::new(0.15, 0.16, 0.21, 1.0)
                } else {
                    Color::new(0.09, 0.10, 0.13, 1.0)
                };
                let border = if cursor {
                    (WHITE, 4.0)
                } else if fitted {
                    (col, 3.0)
                } else {
                    (grey, 2.0)
                };
                let (status, scol) = if fitted {
                    ("INSTALLED".to_string(), green)
                } else if owned {
                    ("OWNED".to_string(), LIGHTGRAY)
                } else if self.mode == Mode::Quick {
                    ("FREE".to_string(), YELLOW)
                } else if self.money >= part.price {
                    (format!("${}", part.price), YELLOW)
                } else {
                    (format!("${}", part.price), red)
                };
                let mut lines = vec![
                    (String::new(), 40.0, WHITE),
                    (
                        part.name.to_string(),
                        24.0,
                        if owned { WHITE } else { LIGHTGRAY },
                    ),
                    (status, 19.0, scol),
                ];
                for l in wrap(part.hint, 34) {
                    lines.push((l, 15.0, LIGHTGRAY));
                }
                out.push(Hud::Rect {
                    x: c.x,
                    y: c.y,
                    w: OPTION_CARD.0,
                    h: CONTENT_H,
                    fill,
                    border: Some(border),
                    radius: 14.0,
                    align: 0,
                    lines,
                });
                slot_icon(out, cat, c.x + (OPTION_CARD.0 - 54.0) / 2.0, c.y + 14.0, 54.0, col);
                // Tier pips: how far up the range this option is.
                for k in 0..OPTIONS {
                    let on = k <= o;
                    out.push(boxed(
                        c.x + OPTION_CARD.0 - 18.0 - 14.0 * (OPTIONS - 1 - k) as f32,
                        c.y + 12.0,
                        10.0,
                        10.0,
                        if on { col } else { grey },
                        None,
                        3.0,
                    ));
                }
            }
        }
        if self.shop_tab == 2 {
            // The Cars tab: a carousel of the designs, each card showing its own rotating car.
            let sel_kind = self.shop_car;
            let driving = self.career.fleet.get(self.career.current).map(|c| c[0] as usize);
            let car_col = Color::new(0.45, 0.8, 1.0, 1.0);
            let (tw, th) = (crate::showroom::SHOW_TEX.0 as f32, crate::showroom::SHOW_TEX.1 as f32);
            for off in -1..=1 {
                let (x, y, w, h, pic) = car_card_rect(off);
                let k = (sel_kind as i32 + off).rem_euclid(KINDS as i32) as usize;
                let mid = off == 0;
                let have = self.owns_design(k);
                let border = if mid && self.shop_row == 6 {
                    (WHITE, 4.0)
                } else if mid {
                    (shade(car_col, 0.9), 3.0)
                } else {
                    (grey, 2.0)
                };
                out.push(Hud::Rect {
                    x,
                    y,
                    w,
                    h,
                    fill: if mid { shade(car_col, 0.2) } else { panel },
                    border: Some(border),
                    radius: 14.0,
                    align: 0,
                    lines: vec![],
                });
                // This card's third of the showroom picture, cropped to the card's shape.
                let slice_w = tw / 3.0;
                let slice_h = slice_w / CAR_PIC_ASPECT;
                let top = crate::showroom::CARS_PIC_CENTER * th - slice_h / 2.0;
                let u = (off + 1) as f32 * slice_w;
                out.push(Hud::PreviewSlice {
                    x: x + 4.0,
                    y: y + 4.0,
                    w: w - 8.0,
                    h: pic,
                    src: (u, top, u + slice_w, top + slice_h),
                });
                let strip = h - pic - 8.0;
                let sub = if driving == Some(k) {
                    ("DRIVING".to_string(), green)
                } else if have {
                    ("Owned".to_string(), green)
                } else {
                    (format!("${}", CAR_PRICES[k]), if self.money >= CAR_PRICES[k] { YELLOW } else { red })
                };
                let lines = if mid {
                    vec![(KIND_NAMES[k].to_uppercase(), 24.0, car_col), (sub.0, 16.0, sub.1)]
                } else {
                    vec![(KIND_NAMES[k].to_string(), 18.0, shade(car_col, 0.7)), (sub.0, 14.0, sub.1)]
                };
                out.push(Hud::Rect {
                    x: x + 4.0,
                    y: y + 4.0 + pic,
                    w: w - 8.0,
                    h: strip,
                    fill: Color::new(0.0, 0.0, 0.0, 0.0),
                    border: None,
                    radius: 0.0,
                    align: 0,
                    lines,
                });
            }
        }
        if self.shop_tab == 3 {
            // The car's colours and decals, one row each.
            let a = self.livery.to_array();
            for r in 0..PAINT_ROWS {
                let y = dial_y(r);
                let here = self.shop_row == 7 && self.shop_paint == r;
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
                out.push(label(28.0, y, 200.0, DIAL_Y.2, -1, PAINT_LABELS[r], 22.0, if here { WHITE } else { LIGHTGRAY }));
                let value = a[r + 1] as usize;
                if matches!(r, 0 | 2 | 4) {
                    for (j, (_, c)) in PAINTS.iter().enumerate() {
                        let chosen = j == value;
                        let (sw, sh) = if chosen { (32.0, DIAL_Y.2) } else { (26.0, 26.0) };
                        let sx = PAINT_X.0 + PAINT_X.1 * j as f32 + (PAINT_X.1 - 6.0 - sw) / 2.0;
                        let border = if chosen { (WHITE, 3.0) } else { (Color::new(0.0, 0.0, 0.0, 0.6), 1.0) };
                        out.push(boxed(sx, y + (DIAL_Y.2 - sh) / 2.0, sw, sh, *c, Some(border), 6.0));
                    }
                } else {
                    let name = if r == 1 { STRIPES[value].0 } else { LOGOS[value] };
                    let arrow = Color::new(0.25, 0.3, 0.5, 1.0);
                    out.push(Hud::Rect {
                        x: PAINT_X.0,
                        y,
                        w: 36.0,
                        h: DIAL_Y.2,
                        fill: arrow,
                        border: None,
                        radius: 8.0,
                        align: 0,
                        lines: vec![("<".to_string(), 24.0, WHITE)],
                    });
                    out.push(Hud::Rect {
                        x: PAINT_X.0 + 44.0,
                        y,
                        w: 220.0,
                        h: DIAL_Y.2,
                        fill: Color::new(0.1, 0.11, 0.15, 1.0),
                        border: None,
                        radius: 8.0,
                        align: 0,
                        lines: vec![(name.to_string(), 22.0, WHITE)],
                    });
                    out.push(Hud::Rect {
                        x: PAINT_X.0 + 272.0,
                        y,
                        w: 36.0,
                        h: DIAL_Y.2,
                        fill: arrow,
                        border: None,
                        radius: 8.0,
                        align: 0,
                        lines: vec![(">".to_string(), 24.0, WHITE)],
                    });
                }
            }
        }
        if self.shop_tab == 1 {
            // Sliders for the tuning dials.
            for d in 0..DIALS {
                let y = dial_y(d);
                let here = self.shop_row == 3 && self.shop_dial == d;
                let v = self.tune.dial[d];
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
                let (lo, hi) = DIAL_ENDS[d];
                let ty = y + (DIAL_Y.2 - 8.0) / 2.0;
                out.push(label(
                    28.0,
                    y,
                    190.0,
                    DIAL_Y.2,
                    -1,
                    DIAL_NAMES[d],
                    22.0,
                    if here { WHITE } else { LIGHTGRAY },
                ));
                out.push(label(
                    DIAL_X.0 - 156.0,
                    y,
                    140.0,
                    DIAL_Y.2,
                    1,
                    lo,
                    17.0,
                    LIGHTGRAY,
                ));
                out.push(label(
                    DIAL_X.0 + DIAL_X.1 + 16.0,
                    y,
                    160.0,
                    DIAL_Y.2,
                    -1,
                    hi,
                    17.0,
                    LIGHTGRAY,
                ));
                out.push(boxed(
                    DIAL_X.0,
                    ty,
                    DIAL_X.1,
                    8.0,
                    Color::new(0.2, 0.21, 0.27, 1.0),
                    None,
                    4.0,
                ));
                // The track fills from the neutral middle out to the knob.
                let (a, b) = (v.min(DIAL_MID), v.max(DIAL_MID));
                if a != b {
                    let (xa, xb) = (dial_notch_x(a), dial_notch_x(b));
                    out.push(boxed(xa, ty, xb - xa, 8.0, orange, None, 4.0));
                }
                for n in 0..=DIAL_MAX {
                    out.push(boxed(
                        dial_notch_x(n) - 2.0,
                        y + (DIAL_Y.2 - 18.0) / 2.0,
                        4.0,
                        18.0,
                        if n == DIAL_MID { LIGHTGRAY } else { grey },
                        None,
                        2.0,
                    ));
                }
                let kx = dial_notch_x(v);
                out.push(boxed(
                    kx - 13.0,
                    y + (DIAL_Y.2 - 26.0) / 2.0,
                    26.0,
                    26.0,
                    if here {
                        WHITE
                    } else {
                        Color::new(0.85, 0.87, 0.92, 1.0)
                    },
                    Some((orange, 3.0)),
                    13.0,
                ));
            }
        }

        // The next track's map is drawn in the bottom-left corner by the minimap plugin.
        out.push(Hud::Rect {
            x: 16.0,
            y: 746.0,
            w: 96.0,
            h: 20.0,
            fill: Color::new(0.0, 0.0, 0.0, 0.6),
            border: None,
            radius: 6.0,
            align: 0,
            lines: vec![("NEXT TRACK".to_string(), 13.0, WHITE)],
        });
        out.push(Hud::Button {
            dx: 0.0,
            y: RACE_BTN_Y,
            w: RACE_BTN.0,
            h: RACE_BTN.1,
            label: if self.shop_garage { "DONE" } else { "START RACE" }.into(),
            col: Color::new(0.1, 0.65, 0.25, 1.0),
            selected: sel == TUNE_ROWS,
        });
        if self.shop_can_go_back() {
            out.push(Hud::Button {
                dx: BACK_BTN.2,
                y: RACE_BTN_Y,
                w: BACK_BTN.0,
                h: BACK_BTN.1,
                label: "BACK".into(),
                col: Color::new(0.45, 0.45, 0.55, 1.0),
                selected: sel == TUNE_ROWS + 1,
            });
        }
        // Centred in the space right of the minimap (bottom-left corner), so it never runs over it.
        out.push(label(
            226.0,
            RACE_BTN_Y + RACE_BTN.1 + 12.0,
            UI_W - 238.0 - 164.0,
            26.0,
            0,
            "Left/Right: browse   Up/Down: move   Enter/click: fit, buy or race",
            16.0,
            MUTED,
        ));
        if self.mode == Mode::Career && !self.shop_garage {
            self.rivals_strip(out);
        }
    }
}
