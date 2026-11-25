//! Career mode: four cups of increasing difficulty, points per race, cup standings, progress saved to disk.

/// Marketing look of a cup's banner. The dashboard now lists events and only uses the accent
/// colour; the rest is kept for a cup detail view.
#[allow(dead_code)]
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

    /// The save text, if there is a save this version can read (`version::check_save`).
    pub fn read() -> Option<String> {
        let text = std::fs::read_to_string(SAVE_FILE).ok()?;
        crate::version::check_save(&text)?;
        Some(text)
    }

    /// The text goes to a temporary file first and is then renamed over the old save, so a crash
    /// mid-write never leaves a half-written save.
    pub fn write(text: &str) -> std::io::Result<()> {
        let tmp = format!("{SAVE_FILE}.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, SAVE_FILE)
    }
}

/// Calendar date of day 0 of every career (a Monday).
pub const START_DATE: (i32, u32, u32) = (2027, 3, 1);

/// Days since 1970-01-01 for a civil date (proleptic Gregorian).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Civil date `(year, month 1..=12, day 1..=31)` for a day count since 1970-01-01.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400) as i32 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

fn epoch_day(day: u32) -> i64 {
    days_from_civil(START_DATE.0, START_DATE.1, START_DATE.2) + day as i64
}

/// Calendar date `(year, month, day-of-month)` of career day `day`.
pub fn date(day: u32) -> (i32, u32, u32) {
    civil_from_days(epoch_day(day))
}

/// Weekday of career day `day`, 0 = Monday.
pub fn weekday(day: u32) -> usize {
    // 1970-01-01 was a Thursday.
    ((epoch_day(day) + 3).rem_euclid(7)) as usize
}

pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "Mon 1 Mar 2027".
pub fn date_text(day: u32) -> String {
    let (y, m, d) = date(day);
    format!("{} {} {} {}", WEEKDAYS[weekday(day)], d, MONTHS[m as usize - 1], y)
}

/// "Mon 1 Mar".
pub fn weekday_date(day: u32) -> String {
    format!("{} {}", WEEKDAYS[weekday(day)], short_date(day))
}

/// One month of the calendar: where it starts and how long it is.
pub struct MonthView {
    pub year: i32,
    /// 1..=12.
    pub month: u32,
    /// Career day of the 1st (negative before the career began).
    pub first: i64,
    pub days: u32,
    /// Weekday of the 1st, 0 = Monday.
    pub weekday: usize,
}

/// The month `offset` months from the one containing career day `day`.
pub fn month_view(day: u32, offset: i32) -> MonthView {
    let (y, m, _) = date(day);
    let idx = y * 12 + (m as i32 - 1) + offset;
    let (y, m) = (idx.div_euclid(12), (idx.rem_euclid(12) + 1) as u32);
    let first = days_from_civil(y, m, 1);
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    MonthView {
        year: y,
        month: m,
        first: first - epoch_day(0),
        days: (days_from_civil(ny, nm, 1) - first) as u32,
        weekday: (first + 3).rem_euclid(7) as usize,
    }
}

/// "1 Mar" – for tight spots.
pub fn short_date(day: u32) -> String {
    let (_, m, d) = date(day);
    format!("{} {}", d, MONTHS[m as usize - 1])
}

/// A scheduled event on the calendar: a cup (several consecutive days) or a single race (one day).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Event {
    /// The cup (index into `CUPS`), or `None` for a single race.
    pub cup: Option<usize>,
    /// First day of the event.
    pub start: u32,
    /// The day it was announced.
    pub appears: u32,
    /// The player has joined: the event is full and its days are booked.
    pub full: bool,
    /// The player has begun racing it.
    pub started: bool,
}

/// Driver tiers, weakest first: the 20 drivers (and the player) are ranked by strength and cut into
/// four bands of five.
pub const TIERS: [&str; 4] = ["Rookie", "Amateur", "Pro", "Elite"];
/// Prize multiplier in percent for beating a field of each tier.
pub const TIER_PAY: [u32; 4] = [70, 100, 160, 250];

/// The tier of a driver at `rank` (0 = best) among `of` drivers.
pub fn tier_of_rank(rank: usize, of: usize) -> usize {
    3 - (rank * 4 / of.max(1)).min(3)
}

/// The rank window (as `Drivers::pick_field` takes it) holding the drivers of `tier`.
pub fn tier_window(tier: usize) -> (usize, usize) {
    let lo = (3 - tier.min(3)) * 5;
    (lo, lo + 5)
}

/// What one race's track is built from, fixed in advance: the same seed and properties give the
/// same map every time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RaceMap {
    /// Seed for the map generator (1..=999_999, so it can be shown and typed).
    pub seed: u64,
    /// Theme index (see `track::spec::THEME_NAMES`).
    pub theme: usize,
    /// Crossing: 0 none, 1 flat, 2 jump, 3 bridge.
    pub cross: usize,
    /// How much of each there is, 0 (none) to 3 (lots).
    pub puddles: usize,
    pub mud: usize,
    pub hills: usize,
}

/// Wanted counts for each level of puddles, mud patches and hills.
pub const PUDDLE_COUNTS: [usize; 4] = [0, 4, 12, 30];
pub const MUD_COUNTS: [usize; 4] = [0, 2, 5, 10];
pub const HILL_COUNTS: [usize; 4] = [0, 3, 8, 16];

impl Event {
    /// The map of race `k` (0-based) of the event. Decided by the event alone, so it never changes.
    pub fn race_map(&self, k: u32) -> RaceMap {
        let k = if self.cup.is_some() { k } else { 0 };
        let h = self.mix(1000 + k as u64);
        let pick = |shift: u32, n: u64| ((h >> shift) % n) as usize;
        RaceMap {
            seed: 1 + (h >> 20) % 999_999,
            theme: pick(0, 5),
            cross: [0, 0, 1, 2, 2, 3][pick(8, 6)],
            puddles: pick(12, 4),
            mud: pick(14, 4),
            hills: pick(16, 4),
        }
    }

    /// A number that is the same for the same event every time, so its entry rules and rivals need
    /// no saving.
    fn mix(&self, salt: u64) -> u64 {
        let mut z = (self.start as u64) << 32 | (self.appears as u64) << 8 | self.cup.map_or(7, |c| c as u64);
        z = z.wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Which tiers may enter, `(lowest, highest)`: half the events are open to all.
    pub fn entry(&self) -> (usize, usize) {
        let h = self.mix(99);
        match h % 6 {
            0..=2 => (0, 3),
            3 => (0, 1),
            4 => (2, 3),
            _ => {
                let t = (h >> 8) as usize % 4;
                (t, t)
            }
        }
    }

    /// Whether a driver of `tier` may enter.
    pub fn allows(&self, tier: usize) -> bool {
        let (lo, hi) = self.entry();
        (lo..=hi).contains(&tier)
    }

    /// "Open to all", "Pro-Elite only", "Rookie only"...
    pub fn entry_text(&self) -> String {
        match self.entry() {
            (0, 3) => "Open to all".to_string(),
            (a, b) if a == b => format!("{} only", TIERS[a]),
            (a, b) => format!("{}-{} only", TIERS[a], TIERS[b]),
        }
    }

    /// The tier of the rivals in race `k` of the event (0-based). A cup keeps the same three
    /// drivers for all its races, so every race of an event has the same tier.
    pub fn race_tier(&self, _k: u32) -> usize {
        let (lo, hi) = self.entry();
        // Rivals are never far from the entry class, and the harder cups lean harder.
        let spread = (hi - lo + 1).max(2);
        let bias = self.cup.map_or(0, |c| c / 2);
        (lo + self.mix(0) as usize % spread + bias).min(3)
    }

    /// Cash for finishing race `k` (0-based) in `place` (1-based).
    pub fn race_prize(&self, k: u32, place: usize) -> u32 {
        let base = match self.cup {
            Some(c) => prize(c, place),
            None => base_prize(place),
        };
        base * TIER_PAY[self.race_tier(k)] / 100
    }

    /// Everything a clean sweep pays: each race won plus the cup bonus.
    pub fn top_prize(&self) -> u32 {
        let wins: u32 = (0..self.races()).map(|k| self.race_prize(k, 1)).sum();
        wins + self.cup.map_or(0, |c| cup_bonus(c, 1))
    }

    /// Days (and races) the event takes.
    pub fn races(&self) -> u32 {
        self.cup.map_or(1, |c| CUPS[c].races)
    }

    pub fn name(&self) -> &'static str {
        self.cup.map_or("Single Race", |c| CUPS[c].name)
    }

    /// The last day of the event.
    pub fn end(&self) -> u32 {
        self.start + self.races() - 1
    }

    /// Whether two events share a day.
    pub fn overlaps(&self, o: &Event) -> bool {
        self.start <= o.end() && o.start <= self.end()
    }
}

/// Events listed at the start of a career and the pool the generator keeps topped up.
const OPEN_EVENTS: usize = 26;

#[derive(Clone, Default)]
pub struct Career {
    /// Days since the career began (see `START_DATE`).
    pub day: u32,
    /// Announced events, in the order they were made (see `Career::sorted_events`).
    pub events: Vec<Event>,
    /// State of the event generator's own random numbers (kept apart from `gfx::rng`).
    pub ev_rng: u64,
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
    /// Every car the player owns: livery fields then tune fields. Parts belong to their car. The
    /// car being driven is `fleet[current]` (`livery` / `tune` above mirror it). Empty until the
    /// first car is bought.
    pub fleet: Vec<[u32; crate::car::LIVERY_FIELDS + crate::car::TUNE_FIELDS]>,
    pub current: usize,
}

impl Career {
    pub fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let mut c = Career {
            difficulty: 1,
            unlocked: 1,
            field: [0, 1, 2],
            tune: crate::car::Tune::default().to_array(),
            ev_rng: seed | 1,
            ..Default::default()
        };
        c.seed_events();
        c
    }

    /// Next event-generator random number (SplitMix64, like `drivers.rs`).
    fn next_rand(&mut self) -> u64 {
        self.ev_rng = self.ev_rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.ev_rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Random number in `lo..=hi`.
    fn rand_in(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next_rand() % (hi - lo + 1) as u64) as u32
    }

    /// Announce one new event today, starting 3..=14 days from now.
    fn add_event(&mut self) {
        let cup = if self.rand_in(0, 99) < 35 {
            None
        } else {
            Some(self.rand_in(0, self.unlocked as u32 - 1) as usize)
        };
        let start = self.day + self.rand_in(3, 14);
        self.events.push(Event {
            cup,
            start,
            appears: self.day,
            full: false,
            started: false,
        });
    }

    /// Events the player can still join.
    pub fn open_count(&self) -> usize {
        self.events.iter().filter(|e| !e.full && e.start > self.day).count()
    }

    /// Fill the calendar with a first batch of events (new careers, old saves without any).
    pub fn seed_events(&mut self) {
        self.events.clear();
        while self.open_count() < OPEN_EVENTS {
            self.add_event();
        }
    }

    /// Move to the next day: events nobody raced in time expire, finished ones go, and 3..=5
    /// new ones are announced (up to the pool size).
    pub fn advance_day(&mut self) {
        self.day += 1;
        let day = self.day;
        // Open events close on their start day and go a day later; booked ones stay till they end.
        self.events
            .retain(|e| e.started || e.start >= day || (e.full && e.end() >= day));
        for _ in 0..self.rand_in(3, 5) {
            if self.open_count() < OPEN_EVENTS + 4 {
                self.add_event();
            }
        }
    }

    /// Events as the dashboard lists them (indices into `events`): the booked event happening
    /// today always first, then open ones, closed ones awaiting removal, ones locked to other
    /// driver tiers, and the other booked events at the very bottom; each group earliest start
    /// date first, then by cup.
    pub fn sorted_events(&self, tier: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.events.len()).collect();
        v.sort_by_key(|&i| {
            let e = &self.events[i];
            let group = if e.full && e.start <= self.day && self.day <= e.end() {
                // Booked and happening today: always first.
                0
            } else if e.full {
                4
            } else if e.start <= self.day {
                2
            } else if !e.allows(tier) {
                3
            } else {
                1
            };
            (group, e.start, e.cup.unwrap_or(9))
        });
        v
    }

    /// Why event `i` can't be joined now, or `None` if it can.
    pub fn join_problem(&self, i: usize, tier: Option<usize>) -> Option<&'static str> {
        let e = self.events.get(i)?;
        if e.full {
            return Some("Event is full");
        }
        if tier.is_some_and(|t| !e.allows(t)) {
            return Some("Your driver tier cannot enter this event");
        }
        if e.start <= self.day {
            return Some("Too late to join");
        }
        if self.events.iter().any(|o| o.full && o.overlaps(e)) {
            return Some("Clashes with a booked event");
        }
        None
    }

    /// Join event `i`: it becomes full and its days are booked. False if it can't be joined.
    pub fn join(&mut self, i: usize, tier: Option<usize>) -> bool {
        if self.join_problem(i, tier).is_some() {
            return false;
        }
        self.events[i].full = true;
        true
    }

    /// Give up a booked event that has not begun: it opens again (if its start is still ahead).
    pub fn leave(&mut self, i: usize) -> bool {
        match self.events.get_mut(i) {
            Some(e) if e.full && !e.started => {
                e.full = false;
                true
            }
            _ => false,
        }
    }

    /// The booked event that starts today and has not been started yet.
    pub fn today_event(&self) -> Option<usize> {
        self.events
            .iter()
            .position(|e| e.full && !e.started && e.start == self.day)
    }

    /// Mark event `i` as begun.
    pub fn start_event(&mut self, i: usize) {
        if let Some(e) = self.events.get_mut(i) {
            e.started = true;
        }
    }

    /// The player backed out before the first race: the event is booked but not begun.
    pub fn unstart_event(&mut self) {
        for e in &mut self.events {
            e.started = false;
        }
    }

    /// The event the player has started is over: take it off the calendar.
    pub fn finish_event(&mut self) {
        self.events.retain(|e| !e.started);
    }

    /// The booked event covering `day`, if any.
    pub fn booked_on(&self, day: u32) -> Option<&Event> {
        self.events
            .iter()
            .find(|e| e.full && e.start <= day && day <= e.end())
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
        crate::version::save_header() + &self.fields_text()
    }

    /// The `key=value` lines after the version header.
    fn fields_text(&self) -> String {
        let list = |v: &[u32]| {
            v.iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            "unlocked={}\nbest={}\nactive={}\nrace={}\npoints={}\nfield={}\nmoney={}\nraces={}\nwins={}\nlivery={}\ntune={}\ndifficulty={}\nday={}\nev_rng={}\nfleet={}\ncurrent={}\nevents={}\n",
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
            self.difficulty,
            self.day,
            self.ev_rng,
            self.fleet.iter().map(|c| list(c)).collect::<Vec<_>>().join(";"),
            self.current,
            self.events
                .iter()
                .map(|e| {
                    format!(
                        "{}:{}:{}:{}:{}",
                        e.cup.map_or(-1, |c| c as i32),
                        e.start,
                        e.appears,
                        e.full as u8,
                        e.started as u8
                    )
                })
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    /// Read the save file; `None` if there is none or it is damaged.
    pub fn load() -> Option<Career> {
        Career::parse(&store::read()?)
    }

    /// Parse save text, clamping values into range. Unknown keys (`version` among them) are
    /// ignored and blank lines skipped; a malformed line rejects the whole save.
    fn parse(text: &str) -> Option<Career> {
        let mut c = Career::new();
        let mut saw_events = false;
        let mut saw_fleet = false;
        let arr =|v: &str| -> Option<[u32; 4]> {
            let n: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            n.try_into().ok()
        };
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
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
                "fleet" => {
                    saw_fleet = true;
                    c.fleet = v
                        .split(';')
                        .filter_map(|s| {
                            let n: Vec<u32> =
                                s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                            n.try_into().ok()
                        })
                        .collect();
                }
                "current" => c.current = v.parse().ok()?,
                "day" => c.day = v.parse().ok()?,
                "ev_rng" => c.ev_rng = v.parse::<u64>().ok()? | 1,
                "events" => {
                    saw_events = true;
                    c.events = v
                        .split(',')
                        .filter_map(|s| {
                            let n: Vec<i64> =
                                s.split(':').filter_map(|x| x.trim().parse().ok()).collect();
                            let [cup, start, appears, full, started] = n.try_into().ok()?;
                            if cup >= CUPS.len() as i64 || start < 0 || appears < 0 {
                                return None;
                            }
                            Some(Event {
                                cup: (cup >= 0).then_some(cup as usize),
                                start: start as u32,
                                appears: appears as u32,
                                full: full != 0,
                                started: started != 0,
                            })
                        })
                        .collect();
                }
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
        // Saves from before there were several cars: the one car is the fleet.
        if !saw_fleet || c.fleet.is_empty() {
            let mut car = [0; crate::car::LIVERY_FIELDS + crate::car::TUNE_FIELDS];
            car[..crate::car::LIVERY_FIELDS].copy_from_slice(&c.livery);
            car[crate::car::LIVERY_FIELDS..].copy_from_slice(&c.tune);
            c.fleet = vec![car];
            c.current = 0;
        }
        c.current = c.current.min(c.fleet.len().saturating_sub(1));
        // Events can only be of unlocked cups' kind; a save with no event line gets a fresh pool.
        if !saw_events {
            c.seed_events();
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
#[allow(dead_code)] // events now pick rivals by tier (`tier_window`)
pub const FIELD_RANKS: [(usize, usize); 4] = [(11, 20), (7, 16), (3, 12), (0, 9)];

/// The same for quick play, by difficulty (easy, normal, hard).
pub const QUICK_RANKS: [(usize, usize); 3] = [(10, 20), (5, 15), (0, 10)];

/// A rank window moved by the career difficulty: Easy meets weaker drivers (higher ranks),
/// Hard meets the cup's own window. The width stays the same and the window stays inside the 20 drivers.
#[allow(dead_code)]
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
    fn damaged_saves_never_panic() {
        // Blank lines are harmless; a garbled fleet falls back to the single car.
        let c = Career::parse("money=5

fleet=x;y
current=9
").expect("parses");
        assert_eq!(c.fleet.len(), 1);
        assert_eq!(c.current, 0);
        for bad in ["money", "unlocked=-1", "events=9:1:1:0:0", "field=1,2", "race=99
active=99"] {
            let _ = Career::parse(bad);
        }
    }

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
            fleet: vec![[4, 7, 2, 1, 3, 5, 1, 0, 2, 0, 1, 2, 3, 1, 7, 1, 5, 7, 2, 5, 3, 3, 3, 3, 3]],
            current: 0,
            day: 12,
            ev_rng: 99,
            events: vec![
                Event { cup: Some(1), start: 15, appears: 10, full: true, started: false },
                Event { cup: None, start: 20, appears: 12, full: false, started: false },
            ],
            ..Default::default()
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
        assert_eq!(back.day, 12);
        assert_eq!(back.events, c.events);
    }

    #[test]
    fn dates_roll_over_months_and_years() {
        assert_eq!(date(0), (2027, 3, 1));
        assert_eq!(weekday(0), 0, "1 Mar 2027 is a Monday");
        assert_eq!(date(31), (2027, 4, 1));
        assert_eq!(date(306), (2028, 1, 1));
        assert_eq!(date(306 + 31 + 28), (2028, 2, 29), "2028 is a leap year");
        assert_eq!(date(306 + 31 + 29), (2028, 3, 1));
        assert_eq!(date_text(0), "Mon 1 Mar 2027");
    }

    #[test]
    fn month_views_line_up_with_the_calendar() {
        let m = month_view(0, 0);
        assert_eq!((m.year, m.month, m.days), (2027, 3, 31));
        assert_eq!(m.first, 0,"March 2027 starts on career day 0");
        assert_eq!(m.weekday, 0);
        let feb = month_view(0, -1);
        assert_eq!((feb.month, feb.days, feb.first), (2, 28, -28));
        assert_eq!(month_view(0, 10).year, 2028);
        assert_eq!(month_view(0, 11).days, 29, "Feb 2028 is a leap month");
    }

    #[test]
    fn tiers_cut_the_ranking_into_bands_of_five() {
        assert_eq!(tier_of_rank(0, 20), 3);
        assert_eq!(tier_of_rank(4, 20), 3);
        assert_eq!(tier_of_rank(5, 20), 2);
        assert_eq!(tier_of_rank(19, 20), 0);
        assert_eq!(tier_of_rank(20, 21), 0, "the player ranked last of 21");
        for t in 0..4 {
            let (lo, hi) = tier_window(t);
            assert_eq!(hi - lo, 5);
            assert_eq!(tier_of_rank(lo, 20), t);
        }
    }

    #[test]
    fn events_pay_more_against_stronger_fields_and_some_are_restricted() {
        let mut restricted = 0;
        for start in 3..60 {
            for cup in [None, Some(0), Some(3)] {
                let e = Event { cup, start, appears: 0, full: false, started: false };
                let (lo, hi) = e.entry();
                assert!(lo <= hi && hi <= 3);
                restricted += (e.entry() != (0, 3)) as u32;
                for k in 0..e.races() {
                    assert!(e.race_tier(k) <= 3);
                    assert!(e.race_prize(k, 1) > e.race_prize(k, 4));
                }
                assert!(e.top_prize() >= e.race_prize(0, 1));
            }
        }
        assert!(restricted > 20, "plenty of events are for certain tiers only");
        let e = Event { cup: Some(1), start: 10, appears: 0, full: false, started: false };
        let tiers: Vec<usize> = (0..4).map(|k| e.race_tier(k)).collect();
        assert_eq!(tiers, (0..4).map(|k| e.race_tier(k)).collect::<Vec<_>>(), "stable");
        let weak = (0..4).find(|&t| !e.allows(t));
        if let Some(t) = weak {
            let mut c = Career::new();
            c.events = vec![e];
            assert!(c.join_problem(0, Some(t)).is_some());
            assert!(!c.join(0, Some(t)));
        }
    }

    #[test]
    fn every_race_has_a_fixed_map() {
        let e = Event { cup: Some(2), start: 9, appears: 1, full: false, started: false };
        for k in 0..e.races() {
            let m = e.race_map(k);
            assert_eq!(m, e.race_map(k), "same every time");
            assert!((1..=999_999).contains(&m.seed));
            assert!(m.theme < 5 && m.cross < 4 && m.puddles < 4 && m.mud < 4 && m.hills < 4);
        }
        let seeds: std::collections::HashSet<u64> = (0..e.races()).map(|k| e.race_map(k).seed).collect();
        assert_eq!(seeds.len(), e.races() as usize, "each race has its own seed");
    }

    #[test]
    fn new_careers_have_many_events() {
        let c = Career::new();
        assert!(c.open_count() >= OPEN_EVENTS);
        assert!(c.events.iter().all(|e| e.start > c.day && e.cup.is_none_or(|k| k < c.unlocked)));
    }

    #[test]
    fn old_saves_get_events() {
        let c = Career::parse("money=5\n").expect("parses");
        assert!(c.open_count() >= OPEN_EVENTS);
    }

    #[test]
    fn joining_fills_the_event_and_rejects_clashes() {
        let mut c = Career::new();
        c.events = vec![
            Event { cup: Some(0), start: 5, appears: 0, full: false, started: false },
            Event { cup: None, start: 6, appears: 0, full: false, started: false },
            Event { cup: None, start: 8, appears: 0, full: false, started: false },
        ];
        assert!(c.join(0, None));
        assert!(c.events[0].full);
        assert!(!c.join(0, None), "already full");
        assert!(!c.join(1, None), "clashes with the 3-day cup (days 5..=7)");
        assert!(c.join(2, None));
        assert_eq!(c.booked_on(7).map(|e| e.start), Some(5));
        assert!(c.leave(0), "a booked event can be left");
        assert!(!c.events[0].full && !c.leave(0));
        assert!(c.join(1, None), "its days are free again");
    }

    #[test]
    fn advancing_expires_missed_events_and_keeps_the_pool_full() {
        let mut c = Career::new();
        c.events = vec![
            Event { cup: None, start: 1, appears: 0, full: true, started: false },
            Event { cup: None, start: 1, appears: 0, full: false, started: false },
        ];
        c.advance_day();
        assert_eq!(c.today_event(), Some(0), "booked race is today");
        assert!(c.join_problem(1, None).is_some(), "unjoined event starts today: too late");
        c.advance_day();
        assert!(c.events.iter().all(|e| e.start >= 2), "missed events are gone");
        assert!(c.open_count() > 0);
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
