//! Career mode: four cups of increasing difficulty, points per race, cup standings, progress saved to disk.

use crate::car::MAX_LEVEL;

/// Decoration style on the right of a cup's banner.
#[derive(Clone, Copy)]
pub enum Deco {
    /// Rising speed bars.
    Bars,
    /// Chequered flag.
    Checker,
    /// Grid of dots.
    Dots,
    /// Wide racing stripes.
    Stripes,
}

/// Marketing look of a cup's banner.
pub struct Banner {
    /// Big title line.
    pub title: &'static str,
    pub tagline: &'static str,
    pub sponsor: &'static str,
    /// Roman numeral on the emblem.
    pub emblem: &'static str,
    /// Background colour, accent colour and text colour (RGB).
    pub bg: [f32; 3],
    pub accent: [f32; 3],
    pub text: [f32; 3],
    pub deco: Deco,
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
            sponsor: "Crumbs & Co.",
            emblem: "I",
            bg: [0.36, 0.17, 0.06],
            accent: [0.93, 0.55, 0.22],
            text: [1.0, 0.92, 0.80],
            deco: Deco::Bars,
        },
    },
    Cup {
        name: "Silver Cup",
        races: 4,
        banner: Banner {
            title: "CHROME CHALLENGE",
            tagline: "Fast, shiny and out for blood",
            sponsor: "Turbo Spoon Racing",
            emblem: "II",
            bg: [0.13, 0.19, 0.30],
            accent: [0.72, 0.82, 0.95],
            text: [0.92, 0.96, 1.0],
            deco: Deco::Checker,
        },
    },
    Cup {
        name: "Gold Cup",
        races: 4,
        banner: Banner {
            title: "GOLDEN GRAND PRIX",
            tagline: "Glory, trophies and flying crumbs",
            sponsor: "Royal Marmalade",
            emblem: "III",
            bg: [0.38, 0.27, 0.02],
            accent: [1.0, 0.82, 0.15],
            text: [1.0, 0.97, 0.75],
            deco: Deco::Dots,
        },
    },
    Cup {
        name: "Champion Cup",
        races: 5,
        banner: Banner {
            title: "APEX INVITATIONAL",
            tagline: "Only the best survive the finale",
            sponsor: "Nitro Cola",
            emblem: "IV",
            bg: [0.30, 0.04, 0.20],
            accent: [1.0, 0.30, 0.62],
            text: [1.0, 0.88, 0.95],
            deco: Deco::Stripes,
        },
    },
];

/// Championship points by finishing place.
pub const POINTS: [u32; 4] = [10, 6, 3, 1];

const SAVE_FILE: &str = "career.sav";

/// Where the save text lives: a file next to the game, or the browser's `localStorage` on the web.
#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(target_arch = "wasm32")]
mod store {
    use super::SAVE_FILE;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read() -> Option<String> {
        storage()?.get_item(SAVE_FILE).ok()?
    }

    pub fn write(text: &str) -> std::io::Result<()> {
        storage()
            .and_then(|s| s.set_item(SAVE_FILE, text).ok())
            .ok_or_else(|| std::io::Error::other("localStorage is not available"))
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
    pub money: u32,
    pub upgrades: [u32; crate::car::UPGRADE_COUNT],
    /// The player's car design, paint, stripe and stripe paint (see `car::Livery`).
    pub livery: [u32; crate::car::LIVERY_FIELDS],
}

impl Career {
    pub fn new() -> Self {
        Career {
            unlocked: 1,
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
            "unlocked={}\nbest={}\nactive={}\nrace={}\npoints={}\nmoney={}\nupgrades={}\nlivery={}\n",
            self.unlocked,
            list(&self.best),
            self.active.map_or(-1, |c| c as i32),
            self.race,
            list(&self.points),
            self.money,
            list(&self.upgrades),
            list(&self.livery)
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
                "livery" => {
                    // Older saves hold fewer fields; the rest stay at their defaults.
                    let n: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    for (slot, l) in c.livery.iter_mut().zip(n) {
                        *slot = l;
                    }
                }
                "money" => c.money = v.parse().ok()?,
                "upgrades" => {
                    // Older saves hold only the first four levels; the rest start at 0.
                    let n: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    for (slot, l) in c.upgrades.iter_mut().zip(n) {
                        *slot = l.min(MAX_LEVEL);
                    }
                }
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

/// AI driver skill (0..=1) of rival `i` (0..3) in race `race` of cup `cup`: Bronze rivals are
/// beginners, the Champion Cup ones are experts, and each cup ramps up race by race to a
/// tougher finale. All rivals drive stock cars, so this is the only thing that makes them harder.
pub fn rival_skill(cup: usize, race: u32, i: usize) -> f32 {
    let ramp = race as f32 / CUPS[cup].races as f32;
    let finale = (race + 1 == CUPS[cup].races) as u32 as f32;
    (cup as f32 * 0.28 + ramp * 0.12 + finale * 0.04 + [0.0, 0.04, 0.02][i % 3]).clamp(0.0, 1.0)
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
            money: 4321,
            upgrades: [1, 2, 3, 4, 5, 0, 1, 2],
            livery: [4, 7, 2, 1, 3, 5],
        };
        let back = Career::parse(&c.to_save_text()).expect("parses");
        assert_eq!(back.unlocked, 3);
        assert_eq!(back.best, c.best);
        assert_eq!(back.active, Some(2));
        assert_eq!(back.race, 1);
        assert_eq!(back.points, c.points);
        assert_eq!(back.money, 4321);
        assert_eq!(back.upgrades, c.upgrades);
        assert_eq!(back.livery, [4, 7, 2, 1, 3, 5]);
    }

    #[test]
    fn parse_clamps_out_of_range_values() {
        let c = Career::parse(
            "unlocked=99
active=7
race=50
upgrades=9,9,9,9,9,9,9,9
",
        )
        .expect("parses");
        assert_eq!(c.unlocked, CUPS.len());
        assert_eq!(c.active, None, "unknown cup is dropped");
        assert!(c.upgrades.iter().all(|&l| l == MAX_LEVEL));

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
    fn parse_accepts_old_saves_with_four_upgrades() {
        let c = Career::parse(
            "upgrades=1,2,3,4
",
        )
        .expect("parses");
        assert_eq!(c.upgrades, [1, 2, 3, 4, 0, 0, 0, 0]);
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
    fn rivals_get_harder_but_stay_in_range() {
        for (cup, info) in CUPS.iter().enumerate() {
            for race in 0..info.races {
                for i in 0..3 {
                    assert!((0.0..=1.0).contains(&rival_skill(cup, race, i)));
                }
            }
        }
        assert!(rival_skill(3, 0, 0) > rival_skill(0, 0, 0));
    }

    #[test]
    fn ordinals() {
        assert_eq!(ordinal(0), "");
        assert_eq!(ordinal(2), "2nd");
        assert_eq!(ordinal(10), "4th");
    }
}
