//! Career mode: four cups of increasing difficulty, points per race, cup standings, progress saved to disk.

use crate::car::MAX_LEVEL;

pub struct Cup {
    pub name: &'static str,
    pub races: u32,
    /// Base upgrade level of the rivals in this cup.
    pub rival_lvl: u32,
}

pub const CUPS: [Cup; 4] = [
    Cup { name: "Bronze Cup", races: 3, rival_lvl: 0 },
    Cup { name: "Silver Cup", races: 4, rival_lvl: 1 },
    Cup { name: "Gold Cup", races: 4, rival_lvl: 2 },
    Cup { name: "Champion Cup", races: 5, rival_lvl: 3 },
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
    pub upgrades: [u32; 4],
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
                "upgrades" => c.upgrades = arr(v)?.map(|l| l.min(MAX_LEVEL)),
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
