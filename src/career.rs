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
    /// Base upgrade level of the rivals in this cup.
    pub rival_lvl: u32,
    pub banner: Banner,
}

pub const CUPS: [Cup; 4] = [
    Cup {
        name: "Bronze Cup",
        races: 3,
        rival_lvl: 0,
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
        rival_lvl: 1,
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
        rival_lvl: 2,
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
        rival_lvl: 3,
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
}

impl Career {
    pub fn new() -> Self {
        Career { unlocked: 1, ..Default::default() }
    }

    pub fn exists() -> bool {
        std::path::Path::new(SAVE_FILE).exists()
    }

    pub fn save(&self) {
        let list = |v: &[u32]| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        let s = format!(
            "unlocked={}\nbest={}\nactive={}\nrace={}\npoints={}\nmoney={}\nupgrades={}\n",
            self.unlocked,
            list(&self.best),
            self.active.map_or(-1, |c| c as i32),
            self.race,
            list(&self.points),
            self.money,
            list(&self.upgrades)
        );
        let _ = std::fs::write(SAVE_FILE, s);
    }

    pub fn load() -> Option<Career> {
        let text = std::fs::read_to_string(SAVE_FILE).ok()?;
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
                "active" => c.active = v.parse::<i32>().ok().filter(|&n| n >= 0 && (n as usize) < CUPS.len()).map(|n| n as usize),
                "race" => c.race = v.parse().ok()?,
                "points" => c.points = arr(v)?,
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
        self.order().iter().position(|&i| i == 0).unwrap() as u32 + 1
    }
}

/// Upgrade level of rival `i` (0..3) in race `race` (0-based) of cup `cup`.
pub fn rival_level(cup: usize, race: u32, i: usize) -> u32 {
    let finale = race + 1 == CUPS[cup].races && cup > 0;
    (CUPS[cup].rival_lvl + [0, 1, 0][i % 3] + finale as u32).min(MAX_LEVEL)
}

/// AI driver skill (0..=1) of rival `i` (0..3) in race `race` of cup `cup`: Bronze rivals are
/// beginners, the Champion Cup ones are experts, and each cup ramps up race by race.
pub fn rival_skill(cup: usize, race: u32, i: usize) -> f32 {
    let ramp = race as f32 / CUPS[cup].races as f32;
    (cup as f32 * 0.28 + ramp * 0.12 + [0.0, 0.04, 0.02][i % 3]).clamp(0.0, 1.0)
}

/// Cash for finishing in `place` (1-based) in a race of cup `cup`.
pub fn prize(cup: usize, place: usize) -> u32 {
    crate::PRIZES[(place - 1).min(crate::PRIZES.len() - 1)] * (2 + cup as u32) / 2
}

/// Bonus cash for finishing a cup in `rank`.
pub fn cup_bonus(cup: usize, rank: u32) -> u32 {
    match rank {
        1 => 1500 * (cup as u32 + 1),
        2 => 600 * (cup as u32 + 1),
        _ => 0,
    }
}

pub fn ordinal(n: u32) -> &'static str {
    ["", "1st", "2nd", "3rd", "4th"][n.min(4) as usize]
}
