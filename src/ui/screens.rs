//! What each screen shows, as a list of `Hud` items.

use super::*;
use crate::car::*;
use crate::career::CUPS;
use crate::game::{Game, Mode, Page, State, RIVALS};
use crate::gfx::{Color, LIGHTGRAY, WHITE, YELLOW};
use crate::track::SCREEN_W;

impl Game {
    /// Cup standings table: one row per driver, best first, starting at baseline `y0`.
    pub fn career_table(&self, out: &mut Vec<Hud>, y0: f32) {
        let names = ["You", RIVALS[0].0, RIVALS[1].0, RIVALS[2].0];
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
        let names = ["You", RIVALS[0].0, RIVALS[1].0, RIVALS[2].0];
        let cols = self.car_colors();
        for (row, &car) in self.race_order.iter().enumerate() {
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

    /// What to show on top of the scene this frame.
    pub fn hud(&self) -> Vec<Hud> {
        let mut out = vec![];
        if let Some(sel) = self.menu {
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
                Page::Controls => {
                    out.push(Hud::CenterAt {
                        s: "Controls".into(),
                        y: 380.0,
                        size: 36.0,
                        col: YELLOW,
                    });
                    out.push(Hud::CenterAt {
                        s: STICK_HINTS[self.touch_stick].into(),
                        y: 590.0,
                        size: 24.0,
                        col: WHITE,
                    });
                }
                Page::Difficulty => out.push(Hud::CenterAt {
                    s: "Difficulty".into(),
                    y: 380.0,
                    size: 36.0,
                    col: YELLOW,
                }),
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
            for (i, item) in items.iter().enumerate() {
                let (s, col) = if i == sel {
                    (format!("> {} <", item), WHITE)
                } else {
                    (item.to_string(), LIGHTGRAY)
                };
                out.push(Hud::CenterAt {
                    s,
                    y: MENU_Y.0 + MENU_Y.1 * i as f32,
                    size: MENU_SIZE,
                    col,
                });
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
            for (i, label) in ["Resume", "Quit to main menu"].iter().enumerate() {
                let (s, col) = if i == self.pause_sel {
                    (format!("> {} <", label), WHITE)
                } else {
                    (label.to_string(), LIGHTGRAY)
                };
                out.push(Hud::CenterAt {
                    s,
                    y: PAUSE_ITEMS[i].0,
                    size: PAUSE_ITEMS[i].1,
                    col,
                });
            }
            out.push(Hud::CenterAt {
                s: "Up/Down or mouse: choose   Enter/click: select   Esc: resume".into(),
                y: 580.0,
                size: 20.0,
                col: LIGHTGRAY,
            });
            if self.mode == Mode::Career {
                out.push(Hud::CenterAt {
                    s: "Career progress is saved after every race".into(),
                    y: 530.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
            }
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
                | State::CupSelect
                | State::CupResults
        ) {
            // The shop has a lot of small text, so it dims the track more.
            out.push(Hud::Dim(if matches!(self.state, State::Shop) { 0.85 } else { 0.65 }));
        }
        let career_cup = if self.mode == Mode::Career {
            self.career.active
        } else {
            None
        };
        if let Some(cup) = career_cup {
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
                // Who you are up against and how they drive, over a dimmed track so it reads.
                out.push(Hud::Dim(0.6));
                for (row, (name, _, personality)) in RIVALS.iter().enumerate() {
                    let col = &self.car_colors()[row + 1];
                    out.push(Hud::CenterAt {
                        s: format!("{name}: {}", personality.blurb()),
                        y: 472.0 + 36.0 * row as f32,
                        size: 28.0,
                        col: Color::new(0.0, 0.0, 0.0, 0.85),
                    });
                    out.push(Hud::CenterAt {
                        s: format!("{name}: {}", personality.blurb()),
                        y: 470.0 + 36.0 * row as f32,
                        size: 28.0,
                        col: *col,
                    });
                }
            }
            State::Race => {
                // Driving against the flow of the circuit: laps will not count until they turn.
                // (it flashes, so it is hard to miss)
                if player.wrong_way() && (player.wrong_way_t * 3.0) as i32 % 3 != 2 {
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
                out.push(Hud::Center {
                    s: format!(
                        "Finished {}!  +${}",
                        self.cars[0].place.unwrap_or(4),
                        self.last_prize
                    ),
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
                let label = if last {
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
                out.push(Hud::CenterAt {
                    s: "CHOOSE YOUR CAR".into(),
                    y: GARAGE_Y.0 - 62.0,
                    size: 44.0,
                    col: YELLOW,
                });
                let l = &self.livery;
                let rows = [
                    ("Design", KIND_NAMES[l.kind], None),
                    ("Paint", PAINTS[l.paint].0, Some(PAINTS[l.paint].1)),
                    ("Stripes", STRIPES[l.stripe].0, None),
                    (
                        "Stripe colour",
                        PAINTS[l.stripe_paint].0,
                        Some(PAINTS[l.stripe_paint].1),
                    ),
                    ("Logo", LOGOS[l.logo], None),
                    (
                        "Logo colour",
                        PAINTS[l.logo_paint].0,
                        Some(PAINTS[l.logo_paint].1),
                    ),
                ];
                for (i, (label, value, paint)) in rows.iter().enumerate() {
                    let sel = self.garage_sel == i;
                    let s = if sel {
                        format!("> {label}:  < {value} > <")
                    } else {
                        format!("{label}:  {value}")
                    };
                    // Colour rows are written in the colour itself (lifted so black stays legible).
                    let k = if sel { 1.0 } else { 0.7 };
                    let col = match paint {
                        Some(c) => Color::new(
                            (c.r.max(0.4) * k).min(1.0),
                            (c.g.max(0.4) * k).min(1.0),
                            (c.b.max(0.4) * k).min(1.0),
                            1.0,
                        ),
                        None if sel => WHITE,
                        None => LIGHTGRAY,
                    };
                    out.push(Hud::CenterAt {
                        s,
                        y: GARAGE_Y.0 + GARAGE_Y.1 * i as f32,
                        size: GARAGE_SIZE,
                        col,
                    });
                }
                out.push(Hud::Button {
                    dx: 0.0,
                    y: GARAGE_BTN_Y,
                    w: RACE_BTN.0,
                    h: RACE_BTN.1,
                    label: "CONTINUE".into(),
                    col: Color::new(0.1, 0.65, 0.25, 1.0),
                    selected: self.garage_sel == LIVERY_ROWS,
                });
                out.push(Hud::CenterAt {
                    s: "Up/Down: choose   Left/Right or click: change   Enter: continue".into(),
                    y: GARAGE_BTN_Y + RACE_BTN.1 + 34.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
            }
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
            State::Shop => {
                // Name the part just bought under the car, fading out.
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
                out.push(Hud::CenterAt {
                    s: format!("Cash: ${}", self.money),
                    y: tune_row_y(0) - 36.0,
                    size: 26.0,
                    col: YELLOW,
                });
                let green = Color::new(0.45, 0.95, 0.5, 1.0);
                for slot in 0..SLOTS {
                    let sel = self.shop_sel == slot;
                    let v = self.tune_view[slot];
                    let p = &PARTS[slot][v];
                    let fitted = self.tune.fitted[slot] as usize == v;
                    let (tag, col) = if fitted {
                        ("FITTED".to_string(), green)
                    } else if self.tune.is_owned(slot, v) {
                        ("owned".to_string(), LIGHTGRAY)
                    } else if self.money >= p.price {
                        (format!("${} - Enter to buy", p.price), YELLOW)
                    } else {
                        (
                            format!("${} - not enough cash", p.price),
                            Color::new(0.9, 0.4, 0.35, 1.0),
                        )
                    };
                    let col = if sel {
                        col
                    } else {
                        Color::new(col.r * 0.75, col.g * 0.75, col.b * 0.75, 1.0)
                    };
                    let s = if sel {
                        format!("> {}:  < {} >   {}", SLOT_NAMES[slot], p.name, tag)
                    } else {
                        format!("{}:  {}   {}", SLOT_NAMES[slot], p.name, tag)
                    };
                    out.push(Hud::CenterAt {
                        s,
                        y: tune_row_y(slot),
                        size: TUNE_SIZE,
                        col,
                    });
                }
                for d in 0..DIALS {
                    let row = SLOTS + d;
                    let sel = self.shop_sel == row;
                    let bar: String = (0..=DIAL_MAX)
                        .map(|i| if i == self.tune.dial[d] { "#" } else { "-" })
                        .collect::<Vec<_>>()
                        .join(" ");
                    let (lo, hi) = DIAL_ENDS[d];
                    let s = if sel {
                        format!("> {}   {lo}  < {bar} >  {hi}", DIAL_NAMES[d])
                    } else {
                        format!("{}   {lo}  {bar}  {hi}", DIAL_NAMES[d])
                    };
                    out.push(Hud::CenterAt {
                        s,
                        y: tune_row_y(row),
                        size: TUNE_SIZE,
                        col: if sel { WHITE } else { LIGHTGRAY },
                    });
                }
                // What the selected part does, or the net effect of everything fitted.
                let hint = if self.shop_sel < SLOTS {
                    PARTS[self.shop_sel][self.tune_view[self.shop_sel]]
                        .hint
                        .to_string()
                } else {
                    let m = self.tune.mods();
                    let pc = |x: f32| format!("{:+.0}%", (x - 1.0) * 100.0);
                    format!(
                        "Acceleration {}   Top speed {}   Grip {}   Steering {}",
                        pc(m.accel),
                        pc(m.top),
                        pc(m.grip),
                        pc(m.turn)
                    )
                };
                out.push(Hud::CenterAt {
                    s: hint,
                    y: tune_row_y(TUNE_ROWS - 1) + 52.0,
                    size: 24.0,
                    col: WHITE,
                });
                out.push(Hud::Button {
                    dx: 0.0,
                    y: TUNE_BTN_Y,
                    w: RACE_BTN.0,
                    h: RACE_BTN.1,
                    label: "START RACE".into(),
                    col: Color::new(0.1, 0.65, 0.25, 1.0),
                    selected: self.shop_sel == TUNE_ROWS,
                });
                out.push(Hud::CenterAt {
                    s: "Up/Down: choose   Left/Right: swap part or turn dial   Enter: buy".into(),
                    y: TUNE_BTN_Y + RACE_BTN.1 + 30.0,
                    size: 22.0,
                    col: LIGHTGRAY,
                });
            }
        }
        out
    }
}
