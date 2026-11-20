//! What each screen shows, as a list of `Hud` items.

use super::*;
use crate::car::*;
use crate::career::CUPS;
use crate::game::{Game, Mode, Page, State, RIVALS};
use crate::gfx::{Color, LIGHTGRAY, WHITE, YELLOW};
use crate::track::{SCREEN_H, SCREEN_W};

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

impl Game {
    /// Cup standings table: one row per driver, best first, starting at baseline `y0`.
    pub fn career_table(&self, out: &mut Vec<Hud>, y0: f32) {
        let names = self.car_names();
        let cols = self.car_colors();
        for (row, &car) in self.career.order().iter().enumerate() {
            let s = format!(
                "{}.  {:<10} {:>3} pts",
                row + 1,
                names[car],
                self.career.points[car]
            );
            out.push(Hud::CenterAt {
                s,
                y: y0 + 40.0 * row as f32,
                size: 32.0,
                col: cols[car],
            });
        }
    }

    /// Results of the race just finished: one row per car in finishing order, left edge at `x`.
    pub fn race_table(&self, out: &mut Vec<Hud>, x: f32, y0: f32) {
        let names = self.car_names();
        let cols = self.car_colors();
        // Online, while others are still racing, only the cars that have finished are listed.
        let partial = self.mode == Mode::Online && !self.net_over;
        let finished = self
            .race_order
            .iter()
            .filter(|&&c| !partial || self.cars[c].place.is_some());
        for (row, &car) in finished.enumerate() {
            let s = format!("{}.  {}", row + 1, names[car]);
            out.push(Hud::Text {
                s,
                x,
                y: y0 + 40.0 * row as f32,
                size: 32.0,
                col: cols[car],
            });
        }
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
            y: SCREEN_H - 24.0,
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
            y: SCREEN_H - 36.0,
            size: 20.0,
            col: LIGHTGRAY,
        });
        out.push(Hud::CenterAt {
            s: "P1: arrows + Right Shift   P2: WASD + Left Shift   Esc: back".into(),
            y: SCREEN_H - 10.0,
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
                return out; // just the race until a key is pressed
            }
            out.push(Hud::Dim(0.75));
            out.push(Hud::CenterAt {
                s: "MicroToys".into(),
                y: 280.0,
                size: 110.0,
                col: YELLOW,
            });
            let items = self.menu_items();
            match self.page {
                Page::Options => out.push(Hud::CenterAt {
                    s: "Options".into(),
                    y: 380.0,
                    size: 36.0,
                    col: YELLOW,
                }),
                Page::Display => out.push(Hud::CenterAt {
                    s: "Display".into(),
                    y: 380.0,
                    size: 36.0,
                    col: YELLOW,
                }),
                Page::Controls => out.push(Hud::CenterAt {
                    s: "Controls".into(),
                    y: 380.0,
                    size: 36.0,
                    col: YELLOW,
                }),
                Page::Keyboard => {
                    out.push(Hud::CenterAt {
                        s: "Keyboard".into(),
                        y: 380.0,
                        size: 36.0,
                        col: YELLOW,
                    });
                    out.push(Hud::CenterAt {
                        s: "Player 1 and 2 are two key sets; both drive your car".into(),
                        y: 836.0,
                        size: 20.0,
                        col: WHITE,
                    });
                    out.push(Hud::CenterAt {
                        s: "Enter on a key row, then press the new key (Esc cancels)".into(),
                        y: 860.0,
                        size: 20.0,
                        col: WHITE,
                    });
                }
                Page::Graphics => {
                    out.push(Hud::CenterAt {
                        s: "Graphics".into(),
                        y: 380.0,
                        size: 36.0,
                        col: YELLOW,
                    });
                    out.push(Hud::CenterAt {
                        s: "Left / Right to change. Tyre tracks: pixels of driving (0 = none)"
                            .into(),
                        y: 800.0,
                        size: 22.0,
                        col: WHITE,
                    });
                }
                Page::Difficulty => out.push(Hud::CenterAt {
                    s: "Difficulty".into(),
                    y: 380.0,
                    size: 36.0,
                    col: YELLOW,
                }),
                Page::Multiplayer => {
                    out.push(Hud::CenterAt {
                        s: "Multiplayer".into(),
                        y: 380.0,
                        size: 36.0,
                        col: YELLOW,
                    });
                    out.push(Hud::CenterAt {
                        s: "Split screen: Player 1 arrows, Right Shift nitro   Player 2 WASD, Left Shift nitro"
                            .into(),
                        y: 730.0,
                        size: 22.0,
                        col: WHITE,
                    });
                    if !self.net_msg.is_empty() {
                        out.push(Hud::CenterAt {
                            s: self.net_msg.clone(),
                            y: 790.0,
                            size: 26.0,
                            col: Color::new(1.0, 0.45, 0.35, 1.0),
                        });
                    }
                }
                Page::Join => {
                    out.push(Hud::CenterAt {
                        s: "Join Online Game".into(),
                        y: 380.0,
                        size: 36.0,
                        col: YELLOW,
                    });
                    out.push(Hud::CenterAt {
                        s: "Type the host's address (digits, . and :), Enter to connect".into(),
                        y: 730.0,
                        size: 22.0,
                        col: WHITE,
                    });
                    out.push(Hud::CenterAt {
                        s: format!("The port is optional (default {})", crate::net::PORT),
                        y: 760.0,
                        size: 22.0,
                        col: LIGHTGRAY,
                    });
                    if !self.net_msg.is_empty() {
                        out.push(Hud::CenterAt {
                            s: self.net_msg.clone(),
                            y: 810.0,
                            size: 26.0,
                            col: Color::new(1.0, 0.45, 0.35, 1.0),
                        });
                    }
                }
                Page::Career if self.save_exists => {
                    out.push(Hud::CenterAt {
                        s: self.save_info.clone(),
                        y: 380.0,
                        size: 30.0,
                        col: YELLOW,
                    });
                }
                Page::Career => out.push(Hud::CenterAt {
                    s: "Race through four cups to become champion".into(),
                    y: 380.0,
                    size: 30.0,
                    col: YELLOW,
                }),
                Page::Help => {
                    out.push(Hud::CenterAt {
                        s: "Controls".into(),
                        y: 380.0,
                        size: 36.0,
                        col: YELLOW,
                    });
                    for (i, line) in HELP_LINES.iter().enumerate() {
                        out.push(Hud::CenterAt {
                            s: line.to_string(),
                            y: 505.0 + 26.0 * i as f32,
                            size: 22.0,
                            col: WHITE,
                        });
                    }
                }
                Page::Main => {}
            }
            let (y0, pitch, size) = menu_layout(items.len());
            for (i, item) in items.iter().enumerate() {
                let y = y0 + pitch * i as f32;
                let (s, col) = if i == sel {
                    (format!("> {} <", item), WHITE)
                } else {
                    (item.to_string(), LIGHTGRAY)
                };
                out.push(Hud::CenterAt { s, y, size, col });
            }
            return out;
        }
        let t = |s: String, x: f32, y: f32, size: f32, col: Color| Hud::Text { s, x, y, size, col };
        if self.paused {
            out.push(Hud::Dim(0.75));
            out.push(Hud::CenterAt {
                s: "PAUSED".into(),
                y: 360.0,
                size: 90.0,
                col: YELLOW,
            });
            for (i, label) in ["Resume", "Options", "Quit to main menu"]
                .iter()
                .enumerate()
            {
                let (y, size) = PAUSE_ITEMS[i];
                let (s, col) = if i == self.pause_sel {
                    (format!("> {} <", label), WHITE)
                } else {
                    (label.to_string(), LIGHTGRAY)
                };
                out.push(Hud::CenterAt { s, y, size, col });
            }
            out.push(Hud::CenterAt {
                s: "Up/Down or mouse: choose   Enter/click: select   Esc: resume".into(),
                y: 640.0,
                size: 20.0,
                col: LIGHTGRAY,
            });
            if self.mode == Mode::Career {
                out.push(Hud::CenterAt {
                    s: "Career progress is saved after every race".into(),
                    y: 600.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
            }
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
            // The shop has a lot of small text, so it dims the track more.
            out.push(Hud::Dim(if matches!(self.state, State::Shop) {
                0.8
            } else {
                0.65
            }));
        }
        let career_cup = if self.mode == Mode::Career {
            self.career.active
        } else {
            None
        };
        let split = self.mode == Mode::Split;
        if matches!(self.state, State::Shop) {
            // The shop draws its own cash display.
        } else if self.solo {
            // Test drive: just the speed, no laps, places or cash.
            out.push(t(
                format!("Test drive  Speed {}", player.speed.max(0.0) as i32),
                10.0,
                24.0,
                28.0,
                WHITE,
            ));
        } else if split {
            if matches!(self.state, State::Race | State::Countdown(_)) {
                for i in 0..2 {
                    let car = &self.cars[i];
                    let place = order.iter().position(|&c| c == i).map_or(1, |p| p + 1);
                    out.push(t(
                        format!(
                            "P{}  Lap {}/{}  Pos {}/4  Nitro {}",
                            i + 1,
                            (car.lap + 1).min(LAPS),
                            LAPS,
                            place,
                            car.nitro_charges().ceil() as u32
                        ),
                        10.0 + (1 - i) as f32 * SCREEN_W / 2.0 + if i == 0 { 8.0 } else { 0.0 },
                        24.0,
                        24.0,
                        WHITE,
                    ));
                }
            }
        } else if let Some(cup) = career_cup {
            let race = (self.career.race + 1).min(CUPS[cup].races);
            out.push(t(
                format!(
                    "{} {}/{}  Lap {}/{}  Pos {}/4  Nitro {}  ${}",
                    CUPS[cup].name,
                    race,
                    CUPS[cup].races,
                    (player.lap + 1).min(LAPS),
                    LAPS,
                    pos,
                    player.nitro_charges().ceil() as u32,
                    self.money
                ),
                10.0,
                24.0,
                28.0,
                WHITE,
            ));
        } else if self.mode == Mode::Career {
            out.push(t(
                format!("Career  ${}", self.money),
                10.0,
                24.0,
                28.0,
                WHITE,
            ));
        } else if self.mode == Mode::Online {
            if matches!(
                self.state,
                State::Race | State::Countdown(_) | State::Results
            ) {
                out.push(t(
                    format!(
                        "Online  Lap {}/{}  Pos {}/4  Nitro {}",
                        (player.lap + 1).min(LAPS),
                        LAPS,
                        pos,
                        player.nitro_charges().ceil() as u32
                    ),
                    10.0,
                    24.0,
                    28.0,
                    WHITE,
                ));
            }
        } else {
            out.push(t(
                format!(
                    "Race {}  Lap {}/{}  Pos {}/4  Nitro {}  ${}",
                    self.race_no + 1,
                    (player.lap + 1).min(LAPS),
                    LAPS,
                    pos,
                    player.nitro_charges().ceil() as u32,
                    self.money
                ),
                10.0,
                24.0,
                28.0,
                WHITE,
            ));
        }

        match &self.state {
            State::Countdown(c) => {
                out.push(Hud::Center {
                    s: format!("{}", c.ceil() as i32),
                    size: 120.0,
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
                            20.0 + (1 - i) as f32 * SCREEN_W / 2.0,
                            180.0,
                            40.0,
                            Color::new(1.0, 0.2, 0.15, 1.0),
                        ));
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
                out.push(Hud::Center {
                    s: if split {
                        format!("{winner} wins!")
                    } else if online {
                        let place = self
                            .race_order
                            .iter()
                            .position(|&c| c == 0)
                            .map_or(4, |p| p + 1);
                        format!("Finished {place}!")
                    } else {
                        format!(
                            "Finished {}!  +${}",
                            self.cars[0].place.unwrap_or(4),
                            self.last_prize
                        )
                    },
                    size: 48.0,
                });
                let last = career_cup.is_some_and(|c| self.career.race >= CUPS[c].races);
                if career_cup.is_some() {
                    let mid = SCREEN_W / 2.0;
                    out.push(Hud::Text {
                        s: "Race result".into(),
                        x: mid - 400.0,
                        y: 270.0,
                        size: 30.0,
                        col: YELLOW,
                    });
                    self.race_table(&mut out, mid - 400.0, 320.0);
                    out.push(Hud::Text {
                        s: "Cup standings".into(),
                        x: mid + 20.0,
                        y: 270.0,
                        size: 30.0,
                        col: YELLOW,
                    });
                    for (row, &car) in self.career.order().iter().enumerate() {
                        let names = ["You", RIVALS[0].0, RIVALS[1].0, RIVALS[2].0];
                        let cols = self.car_colors();
                        let s = format!(
                            "{}.  {:<10} {:>3} pts",
                            row + 1,
                            names[car],
                            self.career.points[car]
                        );
                        out.push(Hud::Text {
                            s,
                            x: mid + 20.0,
                            y: 320.0 + 40.0 * row as f32,
                            size: 32.0,
                            col: cols[car],
                        });
                    }
                } else {
                    out.push(Hud::CenterAt {
                        s: "Race result".into(),
                        y: 270.0,
                        size: 30.0,
                        col: YELLOW,
                    });
                    self.race_table(&mut out, SCREEN_W / 2.0 - 100.0, 320.0);
                }
                let host = matches!(self.net, Some(crate::net::Net::Host(_)));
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
                    col: Color::new(0.15, 0.45, 0.9, 1.0),
                    selected: true,
                });
                out.push(Hud::CenterAt {
                    s: "Enter / click".into(),
                    y: by + NEXT_BTN.2 + 34.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
            }
            State::CupResults => {
                out.push(Hud::Center {
                    s: "CUP RESULTS".into(),
                    size: 48.0,
                });
                for (i, line) in self.cup_msg.iter().enumerate() {
                    out.push(Hud::CenterAt {
                        s: line.clone(),
                        y: 270.0 + 38.0 * i as f32,
                        size: 32.0,
                        col: if i == 0 { YELLOW } else { WHITE },
                    });
                }
                self.career_table(&mut out, 420.0);
                out.push(Hud::Button {
                    dx: 0.0,
                    y: 560.0,
                    w: NEXT_BTN.1,
                    h: NEXT_BTN.2,
                    label: "Continue".into(),
                    col: Color::new(0.15, 0.45, 0.9, 1.0),
                    selected: true,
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
            State::CupSelect => {
                out.push(Hud::Center {
                    s: "CAREER".into(),
                    size: 56.0,
                });
                out.push(Hud::CenterAt {
                    s: format!("Cash: ${}", self.money),
                    y: 250.0,
                    size: 30.0,
                    col: YELLOW,
                });
                for (i, cup) in CUPS.iter().enumerate() {
                    let _ = cup;
                    out.push(Hud::Banner {
                        y: CUP_ROW_Y + i as f32 * CUP_ROW.0,
                        cup: i,
                        open: i < self.career.unlocked,
                        best: self.career.best[i],
                        selected: self.cup_sel == i,
                    });
                }
                out.push(Hud::Button {
                    dx: 0.0,
                    y: CUP_BACK_Y,
                    w: 400.0,
                    h: 56.0,
                    label: "Main Menu".into(),
                    col: Color::new(0.3, 0.3, 0.4, 1.0),
                    selected: self.cup_sel == CUPS.len(),
                });
                out.push(Hud::CenterAt {
                    s: "Finish top two in a cup to unlock the next one".into(),
                    y: CUP_BACK_Y + 56.0 + 36.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
                out.push(Hud::CenterAt {
                    s: "Up/Down or mouse: choose   Enter / click: enter".into(),
                    y: CUP_BACK_Y + 56.0 + 66.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
            }
            State::Shop => self.shop_hud(&mut out),
        }
        out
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

impl Game {
    /// The shop: the car on its turntable between a bar chart of its stats and a description of
    /// what the cursor is on, a panel of option chips for every part slot, a slider for each
    /// tuning dial, and the Race button.
    fn shop_hud(&self, out: &mut Vec<Hud>) {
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
        out.push(Hud::Preview {
            y: PREVIEW.0,
            w: PREVIEW.1,
            h: PREVIEW.2,
            caption,
        });

        // Stat bars: what the car is like now, and how the part under the cursor would change it.
        let now = self.tune.mods().stats();
        let next = self.preview_tune().mods().stats();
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
            let y = PREVIEW.0 + 6.0 + 28.0 * i as f32;
            out.push(label(14.0, y - 3.0, 122.0, 24.0, -1, name, 16.0, LIGHTGRAY));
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
        let mut lines = vec![(format!("Cash  ${}", self.money), 22.0, YELLOW)];
        let accent = if sel < SLOTS { SLOT_COLORS[sel] } else { grey };
        if sel < SLOTS {
            let o = self.tune_view[sel];
            let p = &PARTS[sel][o];
            lines.push((format!("{} - {}", SLOT_NAMES[sel], p.name), 22.0, WHITE));
            let status = if self.tune.fitted[sel] as usize == o {
                ("Installed".to_string(), green)
            } else if self.tune.is_owned(sel, o) {
                ("Owned - Enter to fit".to_string(), LIGHTGRAY)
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
            lines.push((
                format!("{} <-> {}", DIAL_ENDS[d].0, DIAL_ENDS[d].1),
                17.0,
                LIGHTGRAY,
            ));
            lines.push((
                "Free to change. Left / Right to turn.".to_string(),
                17.0,
                LIGHTGRAY,
            ));
        } else {
            lines.push(("Ready?".to_string(), 22.0, WHITE));
            lines.push((
                "Your parts and settings are saved.".to_string(),
                17.0,
                LIGHTGRAY,
            ));
        }
        out.push(Hud::Rect {
            x: SCREEN_W - 12.0 - 244.0,
            y: PREVIEW.0,
            w: 244.0,
            h: PREVIEW.2,
            fill: panel,
            border: Some((shade(accent, 0.8), 2.0)),
            radius: 12.0,
            align: -1,
            lines,
        });

        // One panel per slot, with a chip for each option.
        for slot in 0..SLOTS {
            let p = panel_pos(slot);
            let col = SLOT_COLORS[slot];
            let here = sel == slot;
            let border = if here {
                (shade(col, 0.9), 3.0)
            } else {
                (grey, 2.0)
            };
            out.push(boxed(p.x, p.y, PANEL.0, PANEL.1, panel, Some(border), 12.0));
            out.push(label(
                p.x + 6.0,
                p.y + 3.0,
                300.0,
                26.0,
                -1,
                &SLOT_NAMES[slot].to_uppercase(),
                20.0,
                col,
            ));
            for o in 0..OPTIONS {
                let c = chip_pos(slot, o);
                let part = &PARTS[slot][o];
                let fitted = self.tune.fitted[slot] as usize == o;
                let owned = self.tune.is_owned(slot, o);
                let cursor = here && self.tune_view[slot] == o;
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
                } else if self.money >= part.price {
                    (format!("${}", part.price), YELLOW)
                } else {
                    (format!("${}", part.price), red)
                };
                out.push(Hud::Rect {
                    x: c.x,
                    y: c.y,
                    w: CHIP.0,
                    h: CHIP.1,
                    fill,
                    border: Some(border),
                    radius: 10.0,
                    align: 0,
                    lines: vec![
                        (
                            part.name.to_string(),
                            18.0,
                            if owned { WHITE } else { LIGHTGRAY },
                        ),
                        (status, 16.0, scol),
                    ],
                });
            }
        }

        // Sliders for the tuning dials.
        let orange = Color::new(1.0, 0.65, 0.2, 1.0);
        out.push(boxed(
            12.0,
            DIAL_Y.0 - 10.0,
            SCREEN_W - 24.0,
            DIAL_Y.1 * DIALS as f32 + 10.0,
            panel,
            Some((grey, 2.0)),
            12.0,
        ));
        for d in 0..DIALS {
            let y = dial_y(d);
            let here = sel == SLOTS + d;
            let v = self.tune.dial[d];
            if here {
                out.push(boxed(
                    16.0,
                    y - 2.0,
                    SCREEN_W - 32.0,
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
                200.0,
                DIAL_Y.2,
                -1,
                DIAL_NAMES[d],
                24.0,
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
            label: "START RACE".into(),
            col: Color::new(0.1, 0.65, 0.25, 1.0),
            selected: sel == TUNE_ROWS,
        });
        out.push(Hud::CenterAt {
            s: "Arrows / mouse: choose   Enter / click: fit or buy".into(),
            y: RACE_BTN_Y + RACE_BTN.1 + 34.0,
            size: 20.0,
            col: LIGHTGRAY,
        });
    }
}
