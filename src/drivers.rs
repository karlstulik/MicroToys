//! The 20 AI drivers of the world. Each one has a skill sheet (how good they are at pace, braking,
//! cornering, racecraft, off-road and nitro), experience that raises those skills, a purse, and a
//! garage with one car of every design, each with its own parts and tuning dials.
//!
//! The drivers run their own affairs: after every race they bank their prize money, learn from the
//! experience, spend what they have on the parts that suit their style, and before a race they pick
//! a car and set it up for the road. Drivers who are not in the player's race race each other off
//! screen (`Drivers::after_race`), so the whole field keeps growing whether or not you meet them.
//!
//! Plain Rust with its own tiny random generator (not `gfx::rng`, which belongs to the maps), so it
//! is unit-testable and never disturbs seeded runs. The world is saved to `drivers.sav`.

use crate::car::{
    Mods, Personality, Tune, ASPECTS, BRAKING, CORNERING, DIALS, KINDS, NITRO, OFFROAD, OPTIONS,
    PACE, PARTS, RACECRAFT, SLOTS, TUNE_FIELDS,
};
use crate::career;

/// How many drivers there are.
pub const DRIVERS: usize = 20;

/// Cash a driver always keeps back when shopping.
const RESERVE: u32 = 100;
/// The best a skill can get.
const MAX_SKILL: f32 = 0.97;
const SAVE_FILE: &str = "drivers.sav";

/// Name, driving style and favourite paint (an index into `car::PAINTS`) of each driver.
pub const ROSTER: [(&str, Personality, usize); DRIVERS] = [
    ("Madman", Personality::Madman, 1),
    ("Hurricane", Personality::Hurricane, 2),
    ("Jammin'", Personality::Jammin, 3),
    ("Rusty", Personality::Steady, 4),
    ("Pixie", Personality::Hurricane, 6),
    ("Bolt", Personality::Madman, 3),
    ("Marmalade", Personality::Jammin, 4),
    ("Skidmark", Personality::Madman, 8),
    ("Sprocket", Personality::Steady, 9),
    ("Velvet", Personality::Hurricane, 5),
    ("Gizmo", Personality::Steady, 0),
    ("Tank", Personality::Jammin, 8),
    ("Zippy", Personality::Madman, 7),
    ("Ember", Personality::Hurricane, 1),
    ("Biscuit", Personality::Steady, 4),
    ("Nutmeg", Personality::Jammin, 5),
    ("Comet", Personality::Hurricane, 2),
    ("Rascal", Personality::Madman, 6),
    ("Doodle", Personality::Steady, 3),
    ("Ghost", Personality::Hurricane, 9),
];

/// A small, fast random generator (SplitMix64) with a saveable state.
#[derive(Clone, Debug, PartialEq)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// 0..n (n must be above 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }

    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

/// How much each of the seven bars of `Mods::stats` matters to a driving style.
fn style_weights(p: Personality, paved: bool) -> [f32; 7] {
    // Acceleration, top speed, grip, steering, toughness, off-road, nitro.
    let mut w = match p {
        Personality::Steady => [1.0, 1.0, 1.0, 1.0, 0.5, 0.7, 0.7],
        Personality::Madman => [1.2, 1.3, 0.7, 0.7, 1.2, 0.5, 1.5],
        Personality::Hurricane => [1.0, 1.0, 1.5, 1.4, 0.3, 0.6, 0.8],
        Personality::Jammin => [0.8, 0.8, 1.0, 1.0, 1.3, 1.3, 0.7],
    };
    w[5] *= if paved { 0.2 } else { 1.6 };
    w
}

/// How good a car's `Mods` are for a style on a kind of road, 0..1.
fn rating(m: &Mods, w: &[f32; 7]) -> f32 {
    let s = m.stats();
    let total: f32 = w.iter().sum();
    s.iter().zip(w).map(|(a, b)| a * b).sum::<f32>() / total
}

/// How strong the player is on the scale of `Driver::overall_strength`: a skill guessed from the
/// races they have driven (they start as a novice and learn) plus how good their fitted car is.
pub fn player_strength(tune: &Tune, races: u32) -> f32 {
    let skill = (0.3 + 0.012 * races as f32).min(0.8);
    skill + 0.5 * (rating(&tune.mods(), &[1.0; 7]) - 0.5)
}

/// Aspects each style likes to work on when they learn.
fn favoured(p: Personality) -> &'static [usize] {
    match p {
        Personality::Steady => &[PACE, BRAKING, CORNERING, RACECRAFT, OFFROAD, NITRO],
        Personality::Madman => &[PACE, BRAKING, NITRO],
        Personality::Hurricane => &[CORNERING, RACECRAFT, PACE],
        Personality::Jammin => &[OFFROAD, RACECRAFT, CORNERING],
    }
}

/// Experience needed to go from `level` to the next.
pub fn xp_needed(level: u32) -> u32 {
    60 + 20 * level
}

/// Experience for finishing a race in `place` (1-based).
pub fn xp_for(place: usize) -> u32 {
    20 + [30, 20, 10, 0][place.saturating_sub(1).min(3)]
}

/// One AI driver.
#[derive(Clone, Debug, PartialEq)]
pub struct Driver {
    pub name: &'static str,
    pub personality: Personality,
    /// Favourite paint (an index into `car::PAINTS`).
    pub paint: usize,
    /// Skill 0..1 in each of the `car::PACE`..`car::NITRO` parts of driving.
    pub skills: [f32; ASPECTS],
    pub level: u32,
    pub xp: u32,
    pub money: u32,
    pub races: u32,
    pub wins: u32,
    /// The design they like to race (an index into `KINDS`).
    pub favourite: usize,
    /// One car of each design, each with its own parts and dials.
    pub cars: [Tune; KINDS],
}

impl Driver {
    /// How good the driver is overall, 0..1.
    pub fn overall(&self) -> f32 {
        const W: [f32; ASPECTS] = [0.25, 0.15, 0.25, 0.15, 0.10, 0.10];
        self.skills.iter().zip(W).map(|(s, w)| s * w).sum()
    }

    /// How good car `kind` is for this driver's style on a paved or loose road, 0..1.
    pub fn car_rating(&self, kind: usize, paved: bool) -> f32 {
        rating(
            &self.cars[kind].mods(),
            &style_weights(self.personality, paved),
        )
    }

    /// How quick the driver is in car `kind` (the driver counts for most, the car for the rest);
    /// used to settle races the player does not see.
    pub fn strength(&self, kind: usize, paved: bool) -> f32 {
        self.overall() + 0.5 * (self.car_rating(kind, paved) - 0.5)
    }

    /// Skill and car together on the scale of `strength`: the driver's best design, averaged over
    /// paved and loose roads. This is what ranks the drivers and what the player is matched to.
    pub fn overall_strength(&self) -> f32 {
        let best = |paved: bool| {
            (0..KINDS)
                .map(|k| self.strength(k, paved))
                .fold(f32::NEG_INFINITY, f32::max)
        };
        0.5 * (best(true) + best(false))
    }

    /// The car they would drive from `allowed`: the best for the road, with a soft spot for the
    /// favourite design.
    pub fn choose_car(&self, allowed: &[usize], paved: bool) -> usize {
        let score = |k: usize| {
            self.car_rating(k, paved) + if k == self.favourite { 0.06 } else { 0.0 }
        };
        allowed
            .iter()
            .copied()
            .max_by(|&a, &b| score(a).total_cmp(&score(b)))
            .unwrap_or(self.favourite)
    }

    /// Spend what they have on the parts that help their style most for the price, mostly for
    /// the favourite car.
    pub fn manage(&mut self, rng: &mut Rng) {
        let (wp, wl) = (
            style_weights(self.personality, true),
            style_weights(self.personality, false),
        );
        let score = |t: &Tune| {
            let m = t.mods();
            0.5 * (rating(&m, &wp) + rating(&m, &wl))
        };
        for _ in 0..4 {
            let kind = if rng.unit() < 0.6 {
                self.favourite
            } else {
                rng.below(KINDS)
            };
            let tune = self.cars[kind];
            let now = score(&tune);
            let mut best: Option<(f32, usize, usize)> = None;
            for slot in 0..SLOTS {
                for opt in 1..OPTIONS {
                    let price = PARTS[slot][opt].price;
                    if tune.is_owned(slot, opt) || price + RESERVE > self.money {
                        continue;
                    }
                    let mut t = tune;
                    t.buy(slot, opt);
                    let gain = score(&t) - now;
                    let value = gain / price as f32;
                    if gain > 0.004 && best.is_none_or(|b| value > b.0) {
                        best = Some((value, slot, opt));
                    }
                }
            }
            let Some((_, slot, opt)) = best else { continue };
            self.money -= PARTS[slot][opt].price;
            self.cars[kind].buy(slot, opt);
        }
    }

    /// Get car `kind` ready for a road: fit the best of the parts they own and set the dials.
    /// Experienced drivers get the dials right more often. The setup stays in the garage.
    pub fn prepare(&mut self, kind: usize, paved: bool, rng: &mut Rng) -> Tune {
        let w = style_weights(self.personality, paved);
        let mut t = self.cars[kind];
        for _ in 0..2 {
            for slot in 0..SLOTS {
                let mut best = (f32::NEG_INFINITY, 0);
                for opt in 0..OPTIONS {
                    if t.is_owned(slot, opt) {
                        t.fitted[slot] = opt as u32;
                        let r = rating(&t.mods(), &w);
                        if r > best.0 {
                            best = (r, opt);
                        }
                    }
                }
                t.fitted[slot] = best.1 as u32;
            }
        }
        let sharp = self.skills[CORNERING] > 0.6;
        let ideal: [u32; DIALS] = [
            match self.personality {
                Personality::Madman => 4,
                Personality::Jammin => 2,
                _ => 3,
            },
            if paved { 4 } else { 2 },
            if sharp { 4 } else { 3 },
            if paved { 4 } else { 2 },
            if paved { 2 } else { 4 },
            if paved { 4 } else { 3 },
            if paved { 3 } else { 5 },
        ];
        let know = (0.35 + 0.06 * self.level as f32).min(0.95);
        for (d, want) in t.dial.iter_mut().zip(ideal) {
            *d = if rng.unit() < know {
                want
            } else {
                (want as i32 + rng.below(3) as i32 - 1).clamp(0, crate::car::DIAL_MAX as i32) as u32
            };
        }
        self.cars[kind] = t;
        t
    }

    /// Learn from a race: experience, and a better skill at every level gained.
    fn gain_xp(&mut self, xp: u32, rng: &mut Rng) {
        self.xp += xp;
        while self.xp >= xp_needed(self.level) {
            self.xp -= xp_needed(self.level);
            self.level += 1;
            self.improve(rng);
        }
    }

    /// One skill goes up: the weakest one now and then, otherwise one their style favours.
    fn improve(&mut self, rng: &mut Rng) {
        let aspect = if rng.unit() < 0.4 {
            (0..ASPECTS)
                .min_by(|&a, &b| self.skills[a].total_cmp(&self.skills[b]))
                .unwrap_or(0)
        } else {
            let f = favoured(self.personality);
            f[rng.below(f.len())]
        };
        let s = &mut self.skills[aspect];
        *s = (*s + 0.015 + 0.03 * (1.0 - *s)).min(MAX_SKILL);
    }

    /// Bank a finishing place: prize money, wins, experience, then shopping.
    fn result(&mut self, place: usize, rng: &mut Rng) {
        self.races += 1;
        self.wins += (place == 1) as u32;
        self.money += career::base_prize(place);
        self.gain_xp(xp_for(place), rng);
        self.manage(rng);
    }
}

/// The whole world of AI drivers.
#[derive(Clone, Debug, PartialEq)]
pub struct Drivers {
    pub list: Vec<Driver>,
    rng: Rng,
}

impl Drivers {
    /// A fresh world. The same 20 drivers every time, each with their own skills, level, purse,
    /// cars and upgrades.
    pub fn new() -> Self {
        let mut rng = Rng(0x4D49_4352_4F54_4F59);
        let mut talent: Vec<usize> = (0..DRIVERS).collect();
        rng.shuffle(&mut talent);
        let list = ROSTER
            .iter()
            .enumerate()
            .map(|(i, &(name, personality, paint))| {
                let t = 0.12 + 0.76 * talent[i] as f32 / (DRIVERS - 1) as f32;
                let fav = favoured(personality);
                let mut skills = [0.0; ASPECTS];
                for (a, s) in skills.iter_mut().enumerate() {
                    let bias = if fav.contains(&a) && fav.len() < ASPECTS { 0.08 } else { 0.0 };
                    *s = (t + bias + (rng.unit() - 0.5) * 0.36).clamp(0.05, 0.95);
                }
                let favourite = rng.below(KINDS);
                let mut cars = [Tune::default(); KINDS];
                for (k, car) in cars.iter_mut().enumerate() {
                    let chance = if k == favourite { 0.1 + 0.4 * t } else { 0.05 + 0.25 * t };
                    for slot in 0..SLOTS {
                        if rng.unit() < chance {
                            car.buy(slot, 1 + rng.below(OPTIONS - 1));
                        }
                    }
                    for d in car.dial.iter_mut() {
                        *d = 2 + rng.below(3) as u32;
                    }
                }
                let level = (t * 5.0) as u32 + rng.below(3) as u32;
                Driver {
                    name,
                    personality,
                    paint,
                    skills,
                    level,
                    xp: rng.below(xp_needed(level) as usize) as u32,
                    money: 200 + rng.below(2800) as u32,
                    races: 0,
                    wins: 0,
                    favourite,
                    cars,
                }
            })
            .collect();
        Drivers { list, rng }
    }

    /// Driver indices from the best to the weakest, by skill and car together
    /// (`Driver::overall_strength`).
    pub fn ranking(&self) -> Vec<usize> {
        let mut r: Vec<usize> = (0..self.list.len()).collect();
        r.sort_by(|&a, &b| {
            self.list[b]
                .overall_strength()
                .total_cmp(&self.list[a].overall_strength())
        });
        r
    }

    /// Three different drivers from ranks `window.0..window.1` of the ranking (0 = best). With
    /// the player's strength (`player_strength`) the three closest to it are drawn, with a little
    /// noise so the same names do not come up every time; without it they are drawn at random.
    pub fn pick_field(&mut self, window: (usize, usize), player: Option<f32>) -> [usize; 3] {
        let ranks = self.ranking();
        let hi = window.1.min(ranks.len()).max(3);
        let lo = window.0.min(hi - 3);
        let mut pool: Vec<usize> = ranks[lo..hi].to_vec();
        self.rng.shuffle(&mut pool);
        if let Some(p) = player {
            let mut keyed: Vec<(f32, usize)> = pool
                .iter()
                .map(|&i| {
                    let gap = (self.list[i].overall_strength() - p).abs();
                    (gap + self.rng.unit() * 0.03, i)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            pool = keyed.into_iter().map(|k| k.1).collect();
        }
        [pool[0], pool[1], pool[2]]
    }

    /// Choose a car (a different design for each, from `allowed`) and a setup for each driver of
    /// `field` on the coming road. Returns (design, tune) per driver.
    pub fn prepare_field(
        &mut self,
        field: &[usize],
        allowed: &[usize],
        paved: bool,
    ) -> Vec<(usize, Tune)> {
        let mut taken: Vec<usize> = vec![];
        let mut out = vec![];
        for &i in field {
            let free: Vec<usize> = allowed.iter().copied().filter(|k| !taken.contains(k)).collect();
            let pool = if free.is_empty() { allowed } else { &free };
            let d = &mut self.list[i];
            let kind = d.choose_car(pool, paved);
            taken.push(kind);
            out.push((kind, d.prepare(kind, paved, &mut self.rng)));
        }
        out
    }

    /// A race the player drove has finished: `results` are (driver, place) for the drivers that
    /// were in it. The other drivers race each other off screen, then everyone shops.
    pub fn after_race(&mut self, results: &[(usize, usize)], paved: bool) {
        for &(i, place) in results {
            self.list[i].result(place, &mut self.rng);
        }
        let mut rest: Vec<usize> = (0..self.list.len())
            .filter(|i| results.iter().all(|r| r.0 != *i))
            .collect();
        // Rivals meet others of about their own level.
        let noisy: Vec<f32> = rest
            .iter()
            .map(|&i| self.list[i].overall() + (self.rng.unit() - 0.5) * 0.25)
            .collect();
        let mut keyed: Vec<(f32, usize)> = noisy.into_iter().zip(rest.drain(..)).collect();
        keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
        for group in keyed.chunks(4) {
            let mut scored: Vec<(f32, usize)> = vec![];
            for &(_, i) in group {
                let all: Vec<usize> = (0..KINDS).collect();
                let d = &mut self.list[i];
                let kind = d.choose_car(&all, paved);
                d.prepare(kind, paved, &mut self.rng);
                let s = d.strength(kind, paved) + (self.rng.unit() - 0.5) * 0.3;
                scored.push((s, i));
            }
            scored.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (place, &(_, i)) in scored.iter().enumerate() {
                self.list[i].result(place + 1, &mut self.rng);
            }
        }
    }

    // --- Saving ---

    /// The save text: one `key=value` line per driver of whole numbers.
    fn to_text(&self) -> String {
        let mut s = crate::version::save_header() + &format!("rng={}\n", self.rng.0);
        for (i, d) in self.list.iter().enumerate() {
            let mut n: Vec<u32> = vec![d.level, d.xp, d.money, d.races, d.wins, d.favourite as u32];
            n.extend(d.skills.iter().map(|v| (v * 1000.0).round() as u32));
            for car in &d.cars {
                n.extend(car.to_array());
            }
            let n: Vec<String> = n.iter().map(|v| v.to_string()).collect();
            s += &format!("d{i}={}\n", n.join(","));
        }
        s
    }

    /// Read save text over a fresh world; `None` if it is damaged.
    fn parse(text: &str) -> Option<Drivers> {
        let mut w = Drivers::new();
        for line in text.lines() {
            let (k, v) = line.split_once('=')?;
            if k == "version" {
                // Checked by `load` (`version::check_save`).
            } else if k == "rng" {
                w.rng = Rng(v.parse().ok()?);
            } else if let Some(i) = k.strip_prefix('d') {
                let d = w.list.get_mut(i.parse::<usize>().ok()?)?;
                let n: Vec<u32> = v
                    .split(',')
                    .map(|x| x.trim().parse().ok())
                    .collect::<Option<_>>()?;
                if n.len() != 6 + ASPECTS + KINDS * TUNE_FIELDS {
                    return None;
                }
                (d.level, d.xp, d.money, d.races, d.wins) = (n[0], n[1], n[2], n[3], n[4]);
                d.favourite = (n[5] as usize).min(KINDS - 1);
                for a in 0..ASPECTS {
                    d.skills[a] = (n[6 + a] as f32 / 1000.0).clamp(0.0, MAX_SKILL);
                }
                for k in 0..KINDS {
                    let at = 6 + ASPECTS + k * TUNE_FIELDS;
                    d.cars[k] = Tune::from_array(n[at..at + TUNE_FIELDS].try_into().ok()?);
                }
            } else {
                return None;
            }
        }
        Some(w)
    }

    /// Read the saved world, if there is a good one.
    pub fn load() -> Option<Drivers> {
        let text = std::fs::read_to_string(SAVE_FILE).ok()?;
        Drivers::parse(crate::version::check_save(&text)?)
    }

    /// Save the world (via a temporary file, so a crash never leaves half a save).
    pub fn save(&self) -> std::io::Result<()> {
        let tmp = format!("{SAVE_FILE}.tmp");
        std::fs::write(&tmp, self.to_text())?;
        std::fs::rename(&tmp, SAVE_FILE)
    }
}

impl Default for Drivers {
    fn default() -> Self {
        Drivers::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_different_drivers() {
        let w = Drivers::new();
        assert_eq!(w.list.len(), 20);
        for (i, a) in w.list.iter().enumerate() {
            assert!(a.skills.iter().all(|s| (0.0..=1.0).contains(s)));
            for b in &w.list[i + 1..] {
                assert_ne!(a.name, b.name);
                assert_ne!(a.skills, b.skills, "{} and {}", a.name, b.name);
            }
        }
        let rich = w.list.iter().map(|d| d.money).collect::<std::collections::HashSet<_>>();
        assert!(rich.len() > 10, "purses differ");
        let garages = w.list.iter().map(|d| d.cars).collect::<Vec<_>>();
        assert!(garages.iter().any(|g| g != &garages[0]), "garages differ");
        assert!(
            w.list.iter().any(|d| d.cars.iter().any(|c| c.owned.iter().any(|&o| o > 1))),
            "some start with upgrades"
        );
        let skills = |f: fn(&Driver) -> f32| {
            let v: Vec<f32> = w.list.iter().map(f).collect();
            v.iter().cloned().fold(0.0, f32::max) - v.iter().cloned().fold(1.0, f32::min)
        };
        assert!(skills(|d| d.overall()) > 0.4, "a wide spread of ability");
    }

    #[test]
    fn drivers_learn_earn_and_shop() {
        let mut w = Drivers::new();
        let before = w.clone();
        for _ in 0..30 {
            w.after_race(&[(0, 1), (1, 2), (2, 3)], true);
        }
        for (a, b) in before.list.iter().zip(&w.list) {
            assert_eq!(b.races, 30, "{} raced every round", b.name);
            assert!(b.level > a.level, "{} gained levels", b.name);
            assert!(b.overall() > a.overall(), "{} improved", b.name);
            let parts = |d: &Driver| d.cars.iter().flat_map(|c| c.owned).map(u32::count_ones).sum::<u32>();
            assert!(parts(b) > parts(a), "{} bought parts", b.name);
        }
        assert!(w.list[0].wins == 30 && w.list[5].wins < 30);
    }

    #[test]
    fn nobody_spends_more_than_they_have() {
        let mut w = Drivers::new();
        let mut rng = Rng(7);
        for d in &mut w.list {
            d.money = 5000;
            let before = d.money;
            let owned = |d: &Driver| -> u32 {
                d.cars
                    .iter()
                    .map(|c| {
                        (0..SLOTS)
                            .flat_map(|s| (1..OPTIONS).map(move |o| (s, o)))
                            .filter(|&(s, o)| c.is_owned(s, o))
                            .map(|(s, o)| PARTS[s][o].price)
                            .sum::<u32>()
                    })
                    .sum()
            };
            let worth = owned(d);
            d.manage(&mut rng);
            assert_eq!(before - d.money, owned(d) - worth);
            assert!(d.money >= RESERVE.min(before));
        }
    }

    #[test]
    fn prepared_cars_suit_the_road() {
        let mut w = Drivers::new();
        let mut rng = Rng(3);
        let d = &mut w.list[0];
        d.level = 30; // knows what they are doing
        let paved = d.prepare(0, true, &mut rng);
        let loose = d.prepare(0, false, &mut rng);
        assert!(paved.dial[4] < loose.dial[4], "ride height is higher off the road");
        assert!(paved.dial[3] > loose.dial[3], "tyres are softer off the road");
    }

    #[test]
    fn fields_are_three_different_drivers_from_the_window() {
        let mut w = Drivers::new();
        let ranks = w.ranking();
        for _ in 0..20 {
            let f = w.pick_field((10, 20), None);
            assert!(f[0] != f[1] && f[1] != f[2] && f[0] != f[2]);
            assert!(f.iter().all(|i| ranks[10..20].contains(i)));
        }
        let f = w.pick_field((18, 99), None);
        assert!(f.iter().all(|i| *i < DRIVERS));
        let kinds = w.prepare_field(&f, &[1, 2, 3, 4], true);
        let mut k: Vec<usize> = kinds.iter().map(|c| c.0).collect();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), 3, "a different design each");
    }

    #[test]
    fn fields_match_the_players_strength() {
        let mut w = Drivers::new();
        let strength: Vec<f32> = w.ranking().iter().map(|&r| w.list[r].overall_strength()).collect();
        let at = |i: usize| strength[i];
        assert!(at(0) >= at(19), "ranking runs from best to weakest");
        let weak = at(17);
        let f = w.pick_field((0, 20), Some(weak));
        let gap = |w: &Drivers, f: [usize; 3]| {
            f.iter().map(|&i| (w.list[i].overall_strength() - weak).abs()).sum::<f32>()
        };
        let matched = gap(&w, f);
        let strong = w.pick_field((0, 20), Some(at(0)));
        assert!(matched < gap(&w, strong), "a weak player meets weaker drivers than a strong one");
    }

    #[test]
    fn world_round_trips_through_the_save_text() {
        let mut w = Drivers::new();
        for _ in 0..5 {
            w.after_race(&[(3, 1), (4, 2), (5, 4)], false);
        }
        let back = Drivers::parse(&w.to_text()).expect("parses");
        for (a, b) in w.list.iter().zip(&back.list) {
            assert_eq!((a.level, a.xp, a.money, a.races), (b.level, b.xp, b.money, b.races));
            assert_eq!(a.cars, b.cars);
            for (x, y) in a.skills.iter().zip(&b.skills) {
                assert!((x - y).abs() < 0.001);
            }
        }
        assert!(Drivers::parse("d0=1,2\n").is_none());
        assert!(Drivers::parse("nonsense\n").is_none());
    }
}
