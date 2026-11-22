//! Career mode: four cups of increasing difficulty, points per race, cup standings, progress saved to disk.

/// Marketing look of a cup's banner.
pub struct Banner {
    /// Big title line.
    pub title: &'static str,
    pub tagline: &'static str,
    /// Roman numeral on the emblem.
    pub emblem: &'static str,
    /// Background colour, accent colour and text colour (RGB).
    pub bg: [f32; 3],
    pub accent: [f32; 3],
    pub text: [f32; 3],
}

pub struct Cup {
    pub name: &'static str,
    pub races: u32,
    pub banner: Banner,
}

pub const CUPS: [Cup; 4] = [
    Cup {
        name: "Bronze Cup",
        races: 3,
        banner: Banner {
            title: "ROOKIE RUMBLE",
            tagline: "Every legend starts on the carpet",
            emblem: "I",
            bg: [0.36, 0.17, 0.06],
            accent: [0.93, 0.55, 0.22],
            text: [1.0, 0.92, 0.80],
        },
    },
    Cup {
        name: "Silver Cup",
        races: 4,
        banner: Banner {
            title: "CHROME CHALLENGE",
            tagline: "Fast, shiny and out for blood",
            emblem: "II",
            bg: [0.13, 0.19, 0.30],
            accent: [0.72, 0.82, 0.95],
            text: [0.92, 0.96, 1.0],
        },
    },
    Cup {
        name: "Gold Cup",
        races: 4,
        banner: Banner {
            title: "GOLDEN GRAND PRIX",
            tagline: "Glory, trophies and flying crumbs",
            emblem: "III",
            bg: [0.38, 0.27, 0.02],
            accent: [1.0, 0.82, 0.15],
            text: [1.0, 0.97, 0.75],
        },
    },
    Cup {
        name: "Champion Cup",
        races: 5,
        banner: Banner {
            title: "APEX INVITATIONAL",
            tagline: "Only the best survive the finale",
            emblem: "IV",
            bg: [0.30, 0.04, 0.20],
            accent: [1.0, 0.30, 0.62],
            text: [1.0, 0.88, 0.95],
        },
    },
];

/// Championship points by finishing place.
pub const POINTS: [u32; 4] = [10, 6, 3, 1];

const SAVE_FILE: &str = "career.sav";

/// Where the save text lives: a file next to the game.
mod store {
    use super::SAVE_FILE;

    pub fn read() -> Option<String> {
        std::fs::read_to_string(SAVE_FILE).ok()
    }

    /// The text goes to a temporary file first and is then renamed over the old save, so a crash
    /// mid-write never leaves a half-written save.
    pub fn write(text: &str) -> std::io::Result<()> {
        let tmp = format!("{SAVE_FILE}.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, SAVE_FILE)
    }
}

#[derive(Clone, Default)]
pub struct Career {
    /// Number of cups open to enter (at least 1).
    pub unlocked: usize,
    /// Best final cup rank per cup (0 = never completed).
    pub best: [u32; 4],
    /// The cup being raced and how many of its races are done; `None` between cups.
    pub active: Option<usize>,
    pub race: u32,
    /// Championship points of the cars (0 = player, 1..=3 = rivals).
    pub points: [u32; 4],
    /// The three AI drivers (indices into `drivers::ROSTER`) racing this cup as cars 1..=3.
    pub field: [u32; 3],
    pub money: u32,
    /// The player's career totals for the scoreboard: races finished and races won.
    pub races: u32,
    pub wins: u32,
    /// The player's car design, paint, stripe and stripe paint (see `car::Livery`).
    pub livery: [u32; crate::car::LIVERY_FIELDS],
    /// Parts owned and fitted plus the tuning dials (see `car::Tune`).
    pub tune: [u32; crate::car::TUNE_FIELDS],
    /// Difficulty chosen for this career: 0 Easy, 1 Normal, 2 Hard (shifts the rivals' ranks).
    pub difficulty: usize,
}

impl Career {
    pub fn new() -> Self {
        Career {
            difficulty: 1,
            unlocked: 1,
            field: [0, 1, 2],
            tune: crate::car::Tune::default().to_array(),
            ..Default::default()
        }
    }

    pub fn exists() -> bool {
        store::read().is_some()
    }

    /// Write the career to the save file. The text goes to a temporary file first and is then
    /// renamed over the old save, so a crash mid-write never leaves a half-written save.
    pub fn save(&self) -> std::io::Result<()> {
        store::write(&self.to_save_text())
    }

    /// The save file's contents: one `key=value` line per field.
    fn to_save_text(&self) -> String {
        let list = |v: &[u32]| {
            v.iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            "unlocked={}\nbest={}\nactive={}\nrace={}\npoints={}\nfield={}\nmoney={}\nraces={}\nwins={}\nlivery={}\ntune={}\ndifficulty={}\n",
            self.unlocked,
            list(&self.best),
            self.active.map_or(-1, |c| c as i32),
            self.race,
            list(&self.points),
            list(&self.field),
            self.money,
            self.races,
            self.wins,
            list(&self.livery),
            list(&self.tune),
            self.difficulty
        )
    }

    /// Read the save file; `None` if there is none or it is damaged.
    pub fn load() -> Option<Career> {
        Career::parse(&store::read()?)
    }

    /// Parse save text, clamping values into range. Unknown keys are ignored; a malformed line
    /// rejects the whole save.
    fn parse(text: &str) -> Option<Career> {
        let mut c = Career::new();
        let arr = |v: &str| -> Option<[u32; 4]> {
            let n: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            n.try_into().ok()
        };
        for line in text.lines() {
            let (k, v) = line.split_once('=')?;
            match k {
                "unlocked" => c.unlocked = v.parse::<usize>().ok()?.clamp(1, CUPS.len()),
                "best" => c.best = arr(v)?,
                "active" => {
                    c.active = v
                        .parse::<i32>()
                        .ok()
                        .filter(|&n| n >= 0 && (n as usize) < CUPS.len())
                        .map(|n| n as usize)
                }
                "race" => c.race = v.parse().ok()?,
                "points" => c.points = arr(v)?,
                "field" => {
                    let n: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    let f: [u32; 3] = n.try_into().ok()?;
                    if f.iter().any(|&d| d as usize >= crate::drivers::DRIVERS) {
                        return None;
                    }
                    c.field = f;
                }
                "livery" => {
                    // Older saves hold fewer fields; the rest stay at their defaults.
                    let n: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    for (slot, l) in c.livery.iter_mut().zip(n) {
                        *slot = l;
                    }
                }
                "tune" => {
                    // Saves from before tuning have no such line and keep the stock car.
                    let n: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    for (slot, l) in c.tune.iter_mut().zip(n) {
                        *slot = l;
                    }
                }
                "difficulty" => c.difficulty = v.parse::<usize>().ok()?.min(2),
                "money" => c.money = v.parse().ok()?,
                "races" => c.races = v.parse().ok()?,
                "wins" => c.wins = v.parse().ok()?,
                _ => {}
            }
        }
        // A race count past the end of the active cup would never finish it.
        if let Some(cup) = c.active {
            c.race = c.race.min(CUPS[cup].races);
        }
        Some(c)
    }

    /// Car indices ordered by championship points (ties favour the lower index, so the player).
    pub fn order(&self) -> [usize; 4] {
        let mut o = [0, 1, 2, 3];
        o.sort_by(|&a, &b| self.points[b].cmp(&self.points[a]));
        o
    }

    /// The player's rank in the cup, 1..=4.
    pub fn rank(&self) -> u32 {
        self.order()
            .iter()
            .position(|&i| i == 0)
            .map_or(1, |p| p as u32 + 1)
    }
}

/// Which part of the driver ranking (best = 0, as `start..end`) each cup's rivals come from:
/// Bronze meets the weaker half of the world, the Champion Cup the best.
pub const FIELD_RANKS: [(usize, usize); 4] = [(11, 20), (7, 16), (3, 12), (0, 9)];

/// The same for quick play, by difficulty (easy, normal, hard).
pub const QUICK_RANKS: [(usize, usize); 3] = [(10, 20), (5, 15), (0, 10)];

/// A rank window moved by the career difficulty: Easy meets weaker drivers (higher ranks),
/// Hard meets the cup's own window. The width stays the same and the window stays inside the 20 drivers.
pub fn shifted_ranks(window: (usize, usize), difficulty: usize) -> (usize, usize) {
    let shift = [8isize, 4, 0][difficulty.min(2)];
    let width = window.1 - window.0;
    let lo = (window.0 as isize + shift).clamp(0, (crate::drivers::DRIVERS - width) as isize) as usize;
    (lo, lo + width)
}

/// Base cash for 1st..4th place (quick play pays exactly this).
pub const PRIZES: [u32; 4] = [1000, 600, 300, 100];

/// Base cash for finishing in `place` (1-based); places past the table pay the last entry.
pub fn base_prize(place: usize) -> u32 {
    PRIZES[place.saturating_sub(1).min(PRIZES.len() - 1)]
}

/// Cash for finishing in `place` (1-based) in a race of cup `cup`.
pub fn prize(cup: usize, place: usize) -> u32 {
    base_prize(place) * (2 + cup as u32) / 2
}

/// Bonus cash for finishing a cup in `rank`.
pub fn cup_bonus(cup: usize, rank: u32) -> u32 {
    match rank {
        1 => 1500 * (cup as u32 + 1),
        2 => 600 * (cup as u32 + 1),
        _ => 0,
    }
}

/// "1st".."4th" for a place; "" for 0 (no result yet).
pub fn ordinal(n: u32) -> &'static str {
    ["", "1st", "2nd", "3rd", "4th"][n.min(4) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_text_round_trips() {
        let c = Career {
            unlocked: 3,
            best: [1, 2, 0, 0],
            active: Some(2),
            race: 1,
            points: [16, 12, 6, 3],
            field: [7, 12, 19],
            money: 4321,
            races: 9,
            wins: 4,
            livery: [4, 7, 2, 1, 3, 5],
            tune: [1, 0, 2, 0, 1, 2, 3, 1, 7, 1, 5, 7, 2, 5, 3, 3, 3, 3, 3],
        };
        let back = Career::parse(&c.to_save_text()).expect("parses");
        assert_eq!(back.unlocked, 3);
        assert_eq!(back.best, c.best);
        assert_eq!(back.active, Some(2));
        assert_eq!(back.race, 1);
        assert_eq!(back.points, c.points);
        assert_eq!(back.field, [7, 12, 19]);
        assert_eq!(back.money, 4321);
        assert_eq!((back.races, back.wins), (9, 4));
        assert_eq!(back.livery, [4, 7, 2, 1, 3, 5]);
        assert_eq!(back.tune, c.tune);
    }

    #[test]
    fn old_saves_keep_the_stock_tune() {
        let c = Career::parse("money=5\n").expect("parses");
        assert_eq!(c.tune, crate::car::Tune::default().to_array());
    }

    #[test]
    fn parse_clamps_out_of_range_values() {
        let c = Career::parse(
            "unlocked=99
active=7
race=50
",
        )
        .expect("parses");
        assert_eq!(c.unlocked, CUPS.len());
        assert_eq!(c.active, None, "unknown cup is dropped");

        let c = Career::parse(
            "unlocked=0
active=0
race=50
",
        )
        .expect("parses");
        assert_eq!(c.unlocked, 1, "the first cup is always open");
        assert_eq!(c.race, CUPS[0].races);
    }

    #[test]
    fn parse_rejects_damaged_saves() {
        assert!(
            Career::parse(
                "unlocked
"
            )
            .is_none(),
            "line without '='"
        );
        assert!(
            Career::parse(
                "money=lots
"
            )
            .is_none(),
            "non-numeric value"
        );
        assert!(
            Career::parse(
                "points=1,2,3
"
            )
            .is_none(),
            "too few points"
        );
    }

    #[test]
    fn standings_favour_the_player_on_ties() {
        let mut c = Career::new();
        c.points = [6, 10, 6, 1];
        assert_eq!(c.order(), [1, 0, 2, 3]);
        assert_eq!(c.rank(), 2);
    }

    #[test]
    fn prizes_scale_with_cup_and_never_underflow() {
        assert_eq!(base_prize(1), 1000);
        assert_eq!(base_prize(4), 100);
        assert_eq!(
            base_prize(9),
            100,
            "places past the table pay the last entry"
        );
        assert_eq!(base_prize(0), 1000, "place 0 does not underflow");
        assert_eq!(prize(0, 1), 1000);
        assert_eq!(prize(2, 1), 2000);
        assert_eq!(cup_bonus(1, 1), 3000);
        assert_eq!(cup_bonus(1, 3), 0);
    }

    #[test]
    fn rivals_come_from_harder_ranks_each_cup() {
        for w in FIELD_RANKS.iter().chain(&QUICK_RANKS) {
            assert!(w.1 - w.0 >= 3 && w.1 <= crate::drivers::DRIVERS);
        }
        assert!(FIELD_RANKS[3].0 < FIELD_RANKS[0].0);
        assert!(QUICK_RANKS[2].0 < QUICK_RANKS[0].0);
    }

    #[test]
    fn ordinals() {
        assert_eq!(ordinal(0), "");
        assert_eq!(ordinal(2), "2nd");
        assert_eq!(ordinal(10), "4th");
    }
}
