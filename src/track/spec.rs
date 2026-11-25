//! What the map generator is asked to build (set from the feature bench or `MICROTOYS_MAP`).
//!
//! By default everything is random. The spec can pin the theme, the kind of crossing and how
//! many of each road element (hairpin, chicane, straight, ...) the circuit should have. The
//! generator tries many loops and keeps the closest to the requested counts, so a count is a
//! best effort: the map's real counts are reported back through [`last_counts`].

#![cfg_attr(not(feature = "bench"), allow(dead_code))]

use std::sync::Mutex;

/// Theme names in `THEMES` order (for pickers).
pub const THEME_NAMES: [&str; 5] = ["Meadow", "Racetrack", "Desert", "Snow", "Autumn"];

/// Other things that appear on the road, in display order. Their counts are caps on what the road
/// generator places (space permitting), so `0` removes the feature and a big number packs it in.
pub const FEATURES: [&str; 29] = [
    "dirt lump chains",
    "rally fields",
    "puddles",
    "mud patches",
    "rolling stretches",
    "road ramps",
    "stones",
    "hills",
    "dips",
    "lakes",
    "surface sections",
    "zigzag climb",
    "woods",
    "lone tree chance %",
    "loose rocks",
    "peak boulders",
    "boulder clumps",
    "boulder rings",
    "single boulders",
    "grass and bush patches",
    "bridges",
    "jump crossings",
    "flat crossings",
    "tyre track laps",
    "bumpy road",
    "raised kerbs",
    "run off strips",
    "ice patches",
    "dirt berms",
];
/// (min, max) wanted count of each of `FEATURES`.
pub const FEATURE_RANGES: [(usize, usize); 29] = [
    (0, 20),
    (0, 10),
    (0, 60),
    (0, 40),
    (0, 10),
    (0, 30),
    (0, 300),
    (0, 30),
    (0, 15),
    (0, 10),
    (1, 8),
    (0, 1),
    (0, 30),
    (0, 100),
    (0, 400),
    (0, 10),
    (0, 10),
    (0, 10),
    (0, 60),
    (0, 40),
    (0, 1),
    (0, 1),
    (0, 1),
    (0, MAX_TYRE_LAPS),
    (0, 1),
    (0, 40),
    (0, 40),
    (0, 40),
    (0, 40),
];
pub const LUMP_CHAINS: usize = 0;
pub const FIELDS: usize = 1;
pub const PUDDLES: usize = 2;
pub const MUD: usize = 3;
pub const ROLLING: usize = 4;
pub const RAMPS: usize = 5;
pub const STONES: usize = 6;
pub const HILLS: usize = 7;
pub const DIPS: usize = 8;
pub const LAKES: usize = 9;
pub const SECTIONS: usize = 10;
pub const ZIGZAG: usize = 11;
pub const WOODS: usize = 12;
pub const LONE_TREES: usize = 13;
pub const ROCKS: usize = 14;
pub const PEAKS: usize = 15;
pub const CLUMPS: usize = 16;
pub const RINGS: usize = 17;
pub const SINGLES: usize = 18;
pub const PATCHES: usize = 19;
pub const BRIDGES: usize = 20;
pub const JUMPS: usize = 21;
pub const FLATS: usize = 22;
/// The tyre tracks the road starts with, as laps of earlier traffic (0 = a clean road).
pub const TYRE_LAPS: usize = 23;
/// Loose-surface undulation along the lap (0 = smooth, 1 = the usual bumps).
pub const BUMPS: usize = 24;
/// Raised concrete kerbs on the inside of loose-surface bends.
pub const KERBS: usize = 25;
/// Bends where the road opens out past the usual edge.
pub const RUNOFFS: usize = 26;
/// Frozen puddles: glassy sheets on the road.
pub const ICE: usize = 27;
/// Banks of dirt, snow or grit on the outside of bends.
pub const BERMS: usize = 28;
/// The most laps of earlier traffic the tuner and the map spec allow.
pub const MAX_TYRE_LAPS: usize = 8;

/// One-line explanation of each of `FEATURES`.
pub const FEATURE_HELP: [&str; 29] = [
    "Rows of dirt mounds to drive over, on long straight dirt stretches.",
    "Dense fields of mounds spread across the whole road width (they count as chains too).",
    "Pools of water, ice or muddy water lying on loose surfaces.",
    "Wide bowls of thick, slow mud sunk below the road.",
    "Straights where the whole road rises and falls over a row of rounded mounds.",
    "Stretches of road that climb gradually and drop away abruptly, launching fast cars.",
    "Pebbles and rocks lying on the road surface.",
    "Ordinary hills in the landscape (the big mountain behind the map is always there).",
    "Hollows in the ground towards the front of the map.",
    "Lakes carved into the land, kept clear of the road.",
    "How many stretches of different road surface the lap has; 1 means one surface all the way round.",
    "1 makes the land climb more steeply and favours hairpins (not on the racetrack theme).",
    "Round patches of dense forest; trees elsewhere are sparse.",
    "Chance, in percent, that a spot outside a wood holds a lone tree.",
    "Rocks scattered over the open land, from pebbles to large boulders.",
    "Vast, tall, knobbly boulders that look like small mountains.",
    "Heaps of large boulders packed around a central one.",
    "A giant boulder ringed by many smaller ones.",
    "Individual medium boulders dotted around.",
    "Round patches of grass tufts or bushes that thin out at the edges.",
    "1 puts a bridge where the circuit crosses itself: one road passes over the other.",
    "1 makes the crossing a jump: one road leaps a trench that the other runs along.",
    "1 makes the crossing a plain junction at ground level.",
    "Laps of earlier traffic already driven into the road when a race starts (0 = a clean road). Independent of the other settings and of the tyre track distance.",
    "0 makes loose roads smooth; 1 leaves the usual small undulation along them. Paved stretches stay smooth either way.",
    "How many loose-surface bends get a raised concrete kerb on the inside. 0 removes them.",
    "How many bends open out past the usual road edge, so the barrier sits further back. 0 removes them.",
    "How many puddles are frozen into ice sheets. 0 keeps every pool liquid. Shares the puddle size and depth.",
    "How many bends (on any surface) get a bank of dirt or grit piled up on the outside, to lean a slide into. 0 removes them.",
];

/// One-line explanation of a road element (by its name in `track::element_names`).
pub fn element_help(name: &str) -> &'static str {
    match name {
        "grand sweeper" => "A very wide, long 90 degree bend taking up a 3x3 block of cells.",
        "esses" => "A long S: a bend one way then the other, over 5x2 cells.",
        "horseshoe" => "A big U-turn (180 degrees) over a 3x4 block of cells.",
        "dogleg" => "A 45 degree cut-across: the road jogs diagonally sideways over 3x2 cells.",
        "chamfer" => "A 90 degree turn made of two 45 degree bends over 2x2 cells.",
        "sweeper" => "A wide, smooth 90 degree bend over a 2x2 block.",
        "chicane" => "A smooth S-bend that shifts the road sideways over 3x2 cells.",
        "hairpin" => "A tight 180 degree turn over a 3x3 block.",
        "chevron straight" => "A 3-cell straight marked with chevron arrows.",
        "long straight" => "A plain straight 4 cells long.",
        "straight" => "A single plain straight cell.",
        "corner" => "A single-cell 90 degree corner. Every loop has at least 4.",
        _ => "",
    }
}

/// Explanation of the theme picker.
pub const THEME_HELP: &str =
    "The look and surfaces of the map: Meadow, Racetrack (all tarmac), Desert, Snow or Autumn.";

/// Whether road feature `f` sits on the track itself (road, crossings, surfaces) as opposed to
/// the land and scenery around it.
pub fn feature_on_track(f: usize) -> bool {
    matches!(
        f,
        LUMP_CHAINS..=STONES | SECTIONS | BRIDGES..=FLATS | TYRE_LAPS | BUMPS..=BERMS
    )
}

/// How many laps of earlier traffic the road starts with. A map that asks gets exactly that
/// (0 = clean); otherwise every start draws its own amount, so each track looks like it has some
/// recent history. Noted for the tuner's counter, as the other features are.
pub fn tyre_laps() -> usize {
    let n = get()
        .feature(TYRE_LAPS)
        .unwrap_or_else(|| {
            crate::tuning::draw(crate::tuning::gen_history_min(), crate::tuning::gen_history_max())
        })
        .min(MAX_TYRE_LAPS);
    note_feature(TYRE_LAPS, n);
    n
}

/// Which kind of crossing the map should have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CrossPick {
    /// Random, as usual.
    #[default]
    Auto,
    /// A circuit that never crosses itself.
    None,
    /// Two roads crossing at ground level.
    Flat,
    /// One road leaps a trench the other runs along.
    Jump,
    /// One road passes over the other.
    Bridge,
}

#[allow(dead_code)]
impl CrossPick {
    pub const ALL: [CrossPick; 5] = [
        CrossPick::Auto,
        CrossPick::None,
        CrossPick::Flat,
        CrossPick::Jump,
        CrossPick::Bridge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CrossPick::Auto => "Random",
            CrossPick::None => "None",
            CrossPick::Flat => "Flat crossing",
            CrossPick::Jump => "Jump crossing",
            CrossPick::Bridge => "Bridge",
        }
    }
}

/// The request. `counts[e]` is the wanted number of element `e` (see `element_names`), `None`
/// meaning "whatever comes up".
#[derive(Clone, PartialEq, Debug)]
pub struct MapSpec {
    pub theme: Option<usize>,
    pub cross: CrossPick,
    pub counts: Vec<Option<usize>>,
    /// Wanted number of each of `FEATURES` (`None`: the usual random amount).
    pub features: Vec<Option<usize>>,
}

impl MapSpec {
    pub const fn new() -> Self {
        MapSpec {
            theme: None,
            cross: CrossPick::Auto,
            counts: Vec::new(),
            features: Vec::new(),
        }
    }

    /// Wanted count of element `e`, if any.
    pub fn count(&self, e: usize) -> Option<usize> {
        self.counts.get(e).copied().flatten()
    }

    /// Sets the wanted count of element `e`.
    pub fn set_count(&mut self, e: usize, n: Option<usize>) {
        if self.counts.len() <= e {
            self.counts.resize(e + 1, None);
        }
        self.counts[e] = n;
    }

    /// Wanted number of road feature `f` (an index into `FEATURES`), if any.
    pub fn feature(&self, f: usize) -> Option<usize> {
        self.features.get(f).copied().flatten()
    }

    /// Sets the wanted number of road feature `f`.
    pub fn set_feature(&mut self, f: usize, n: Option<usize>) {
        if self.features.len() <= f {
            self.features.resize(f + 1, None);
        }
        let (lo, hi) = FEATURE_RANGES.get(f).copied().unwrap_or((0, usize::MAX));
        self.features[f] = n.map(|v| v.clamp(lo, hi));
    }

    /// Whether any element count is requested (the generator then searches harder).
    pub fn wants_counts(&self) -> bool {
        self.counts.iter().any(Option::is_some)
    }

    /// How far `counts` is from the request: the sum of the differences.
    pub fn deviation(&self, counts: &[usize]) -> usize {
        self.counts
            .iter()
            .enumerate()
            .filter_map(|(e, t)| t.map(|t| t.abs_diff(counts.get(e).copied().unwrap_or(0))))
            .sum()
    }

    /// Applies `key=value` pairs separated by commas: `theme=3`, `cross=jump|bridge|flat|none|auto`,
    /// an element or road feature name with a count (`hairpin=2`, `corner=0`, `puddles=0`; anything unparseable frees it). Unknown keys
    /// are returned.
    pub fn apply_text(&mut self, text: &str, names: &[&str]) -> Vec<String> {
        let mut unknown = Vec::new();
        for pair in text.split(',') {
            let Some((k, v)) = pair.split_once('=') else {
                if !pair.trim().is_empty() {
                    unknown.push(pair.trim().to_string());
                }
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            if k == "theme" {
                self.theme = v.parse().ok().filter(|&t| t < THEME_NAMES.len());
            } else if k == "cross" {
                self.cross = match v {
                    "none" => CrossPick::None,
                    "flat" => CrossPick::Flat,
                    "jump" => CrossPick::Jump,
                    "bridge" => CrossPick::Bridge,
                    _ => CrossPick::Auto,
                };
            } else if let Some(e) = names.iter().position(|n| n.replace(' ', "_") == k) {
                self.set_count(e, v.parse().ok());
            } else if let Some(f) = FEATURES.iter().position(|n| n.replace(' ', "_") == k) {
                self.set_feature(f, v.parse().ok());
            } else {
                unknown.push(k.to_string());
            }
        }
        unknown
    }
}

impl Default for MapSpec {
    fn default() -> Self {
        Self::new()
    }
}

static SPEC: Mutex<MapSpec> = Mutex::new(MapSpec::new());
static LAST: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static LAST_FEATURES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The current request.
pub fn get() -> MapSpec {
    SPEC.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Replaces the request.
pub fn set(spec: MapSpec) {
    if let Ok(mut s) = SPEC.lock() {
        *s = spec;
    }
}

/// How many of each element the last generated map has.
pub fn last_counts() -> Vec<usize> {
    LAST.lock().map(|l| l.clone()).unwrap_or_default()
}

/// How many of each of `FEATURES` the last generated road has.
pub fn last_features() -> Vec<usize> {
    LAST_FEATURES.lock().map(|l| l.clone()).unwrap_or_default()
}

pub(super) fn note_feature(f: usize, n: usize) {
    if let Ok(mut l) = LAST_FEATURES.lock() {
        if l.len() <= f {
            l.resize(f + 1, 0);
        }
        l[f] = n;
    }
}

pub(super) fn set_last(counts: Vec<usize>) {
    if let Ok(mut l) = LAST.lock() {
        *l = counts;
    }
}

/// Reads `MICROTOYS_MAP` (e.g. `theme=2,cross=jump,hairpin=2,corner=0`). Call once at start-up.
pub fn init(names: &[&str]) {
    if let Ok(text) = std::env::var("MICROTOYS_MAP") {
        let mut spec = get();
        for k in spec.apply_text(&text, names) {
            eprintln!("map: unknown setting '{k}' ignored");
        }
        set(spec);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_feature_has_help() {
        assert!(FEATURE_HELP.iter().all(|h| !h.is_empty()));
    }

    #[test]
    fn deviation_sums_the_gaps_for_requested_elements_only() {
        let mut s = MapSpec::new();
        assert_eq!(s.deviation(&[3, 4, 5]), 0);
        s.set_count(0, Some(1));
        s.set_count(2, Some(5));
        assert_eq!(s.deviation(&[3, 4, 5]), 2);
        assert!(s.wants_counts());
    }

    #[test]
    fn text_sets_theme_crossing_and_counts() {
        let mut s = MapSpec::new();
        let bad = s.apply_text(
            "theme=2, cross=jump, long_straight=0, nope=1",
            &["hairpin", "long straight"],
        );
        assert_eq!(
            (s.theme, s.cross, s.count(1)),
            (Some(2), CrossPick::Jump, Some(0))
        );
        assert_eq!(bad, vec!["nope".to_string()]);
    }
}
