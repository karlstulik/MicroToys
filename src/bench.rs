//! Feature ramp bench: infinite straight preview for `cargo tune -- <feature>`.

#![cfg_attr(not(feature = "bench"), allow(dead_code))]

use crate::track::spec::{self, FEATURES};
use crate::track::Track;
use crate::tuning;
use bevy::math::{vec2, Vec2};
use bevy::prelude::Resource;

/// Lane of the infinite eastbound strip (see `track::bench`).
pub const BENCH_LANE_Y: f32 = 448.0;
/// Origin for feature indices (world x of slot 0); spacing is per-feature, not a measured length.
pub const BENCH_X0: f32 = 120.0;
/// Race camera zoom while tuning (3 = fully zoomed in).
pub const BENCH_VIEW_ZOOM: f32 = 3.0;
/// Average length of one surface along a mixed strip. Each stretch is shorter or longer than this.
pub const BENCH_SURFACE_SPAN: f32 = 200.0;
/// Width of the crossfade centred on each join.
pub const BENCH_BLEND: f32 = 120.0;
/// Extra pixels the bench map keeps past the road window, so lumps at the edge still have a picture.
pub const BENCH_MAP_PAD: f32 = 220.0;
/// How tall the bench map is, centred on the lane (crossings and the road edges fit inside).
pub const BENCH_MAP_H: f32 = 360.0;
/// How far behind the car the sliding window keeps road.
pub const BENCH_BACK: f32 = 160.0;
/// How far ahead of the car the sliding window keeps road.
pub const BENCH_AHEAD: f32 = 320.0;
/// Window recentres in this many world pixels (tile-aligned so UVs never jump).
pub const BENCH_SNAP: f32 = 64.0;
/// Where the preview car starts along the strip.
pub const BENCH_SPAWN_X: f32 = BENCH_X0 + 48.0;

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Stable 0..1 value for a slot. The same index always returns the same number.
pub(crate) fn hash01(i: i32, salt: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(374_761_393) ^ salt.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Length of each surface in one repeat, in order. They add up to `n` average spans, and a
/// different repeat divides that length differently.
fn span_lengths(cycle: i32, n: usize) -> [f32; 8] {
    let mut w = [0.0; 8];
    let mut sum = 0.0;
    for i in 0..n {
        w[i] = 0.4 + hash01(cycle.wrapping_mul(16).wrapping_add(i as i32), 41);
        sum += w[i];
    }
    let total = BENCH_SURFACE_SPAN * n as f32;
    for i in 0..n {
        w[i] = total * w[i] / sum;
    }
    w
}

struct SpanAt {
    index: usize,
    local: f32,
    len: f32,
    prev_len: f32,
    next_len: f32,
}

fn span_at(x: f32, n: usize) -> SpanAt {
    let total = BENCH_SURFACE_SPAN * n as f32;
    let rel = x - BENCH_X0;
    let cycle = rel.div_euclid(total) as i32;
    let u = rel.rem_euclid(total);
    let spans = span_lengths(cycle, n);
    let mut acc = 0.0;
    let mut index = n - 1;
    let mut local = 0.0;
    for i in 0..n {
        if u < acc + spans[i] || i + 1 == n {
            index = i;
            local = u - acc;
            break;
        }
        acc += spans[i];
    }
    let prev_len = if index == 0 {
        span_lengths(cycle - 1, n)[n - 1]
    } else {
        spans[index - 1]
    };
    let next_len = if index + 1 == n {
        span_lengths(cycle + 1, n)[0]
    } else {
        spans[index + 1]
    };
    SpanAt {
        index,
        local,
        len: spans[index],
        prev_len,
        next_len,
    }
}

/// How two surfaces meet at world x: the one underneath, the one fading in, and that fade (0..1).
/// Away from a join the fade is 0 and both names are the same surface.
pub fn surface_mix(
    x: f32,
    surfaces: &[crate::track::Surface],
) -> (crate::track::Surface, crate::track::Surface, f32) {
    use crate::track::Surface;
    if surfaces.len() <= 1 {
        let s = surfaces.first().copied().unwrap_or(Surface::Dirt);
        return (s, s, 0.0);
    }
    let n = surfaces.len();
    let at = span_at(x, n);
    let here = surfaces[at.index];
    let next = surfaces[(at.index + 1) % n];
    let prev = surfaces[(at.index + n - 1) % n];
    let half_in = (BENCH_BLEND * 0.5).min(at.len * 0.5).min(at.prev_len * 0.5);
    let half_out = (BENCH_BLEND * 0.5).min(at.len * 0.5).min(at.next_len * 0.5);
    if at.local < half_in {
        let t = (at.local + half_in) / (half_in * 2.0);
        (prev, here, smooth(t))
    } else if at.local > at.len - half_out {
        let t = (at.local - (at.len - half_out)) / (half_out * 2.0);
        (here, next, smooth(t))
    } else {
        (here, here, 0.0)
    }
}

/// Surface the car drives on at world x: the one covering more than half the blend.
pub fn surface_at(x: f32, surfaces: &[crate::track::Surface]) -> crate::track::Surface {
    let (under, over, w) = surface_mix(x, surfaces);
    if w >= 0.5 {
        over
    } else {
        under
    }
}

/// Snap world x to the window recentre grid.
pub fn snap_x(x: f32) -> f32 {
    (x / BENCH_SNAP).floor() * BENCH_SNAP
}

/// Open-strip window around a snapped centre: `(x0, x1)`.
pub fn window(center: f32) -> (f32, f32) {
    (center - BENCH_BACK, center + BENCH_AHEAD)
}

/// Which [`spec::FEATURES`] entry to exercise, and the map seed.
#[derive(Resource, Clone, Copy, Debug)]
pub struct BenchConfig {
    pub feature: usize,
    pub seed: u64,
}

/// Cruise line for the bench car (no position wrap).
#[derive(Clone, Copy, Debug)]
pub struct BenchLoop {
    pub start_pos: Vec2,
    pub start_angle: f32,
    pub cruise: f32,
    pub lane_y: f32,
}

/// Whether `name` asks for the map generator tuner (`cargo tune -- mapgen`) instead of a
/// feature strip.
pub fn is_mapgen(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "mapgen" | "map_gen" | "map" | "generator" | "gen"
    )
}

/// Whether the command line asked for the map generator tuner.
pub fn mapgen_requested() -> bool {
    std::env::args().skip(1).any(|a| is_mapgen(&a))
}

/// Tuning rows of the map generator (the "Map generator" group), in table order.
pub fn mapgen_rows() -> Vec<usize> {
    tuning::DEFS
        .iter()
        .enumerate()
        .filter(|(_, d)| group_matches(d.group, MAPGEN_GROUP))
        .map(|(i, _)| i)
        .collect()
}

/// Tuning group holding the map generator's rules and limits.
pub const MAPGEN_GROUP: &str = "Map generator";

/// Parses a CLI feature name into a [`spec::FEATURES`] index.
pub fn parse_feature(name: &str) -> Option<usize> {
    let key = name.to_lowercase().replace([' ', '-'], "_");
    let key = match key.as_str() {
        "mud" => "mud_patches",
        "jump" | "jump_crossing" => "jump_crossings",
        "bridge" => "bridges",
        "flat" | "flat_crossing" => "flat_crossings",
        "crest" | "road_ramp" | "crests" => "road_ramps",
        "lump" | "lumps" | "mound" | "mounds" => "dirt_lump_chains",
        "field" | "rally" => "rally_fields",
        "rolling" => "rolling_stretches",
        "section" | "surface" => "surface_sections",
        "tyre" | "tyres" | "tracks" => "tyre_track_laps",
        "bump" | "bumps" => "bumpy_road",
        "kerb" | "kerbs" => "raised_kerbs",
        "runoff" | "run_off" => "run_off_strips",
        "ice" | "ice_patch" => "ice_patches",
        "berm" | "berms" | "bank" | "banks" => "dirt_berms",
        other => other,
    };
    FEATURES.iter().position(|f| f.replace(' ', "_") == key)
}

/// Short list for usage text.
pub fn feature_usage_list() -> String {
    FEATURES
        .iter()
        .map(|f| f.replace(' ', "_"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Tunable row indices to show in the bench window for this feature: its own rows, then the
/// `Car` rows (grip, gravity, take-off), which matter on every feature.
pub fn tuning_rows_for_bench(feature: usize) -> Vec<usize> {
    let groups = tuning_groups(feature);
    let mut rows = Vec::new();
    for (i, d) in tuning::DEFS.iter().enumerate() {
        if groups.iter().any(|g| group_matches(d.group, g)) {
            rows.push(i);
        }
    }
    for (i, d) in tuning::DEFS.iter().enumerate() {
        if group_matches(d.group, CAR_GROUP) && !rows.contains(&i) {
            rows.push(i);
        }
    }
    rows
}

/// Tuning group of the car's own physics, shown under every feature.
const CAR_GROUP: &str = "Car";

fn group_matches(def_group: &str, root: &str) -> bool {
    def_group == root || def_group.starts_with(&format!("{root}/"))
}

/// Top-level tuning groups attached to a map feature (same mapping as the old tuner).
pub fn tuning_groups(feature: usize) -> Vec<&'static str> {
    match feature {
        spec::LUMP_CHAINS | spec::FIELDS => vec!["Dirt mounds"],
        spec::PUDDLES => vec!["Puddles"],
        spec::MUD => vec!["Mud"],
        spec::ROLLING => vec!["Rolling road"],
        spec::RAMPS => vec!["Crest jumps"],
        spec::STONES => vec!["Stones"],
        spec::BUMPS => vec!["Bumpy road"],
        spec::KERBS => vec!["Raised kerbs"],
        spec::RUNOFFS => vec!["Run-off"],
        spec::ICE => vec!["Puddles"],
        spec::BERMS => vec!["Dirt berms"],
        spec::BRIDGES => vec!["Bridge crossing"],
        spec::JUMPS => vec!["Jump crossing"],
        spec::HILLS => vec!["Hills"],
        spec::DIPS => vec!["Hollows"],
        spec::LAKES => vec!["Lakes"],
        spec::WOODS => vec!["Woods"],
        spec::ROCKS => vec!["Loose rocks"],
        spec::PEAKS | spec::CLUMPS | spec::RINGS | spec::SINGLES => vec!["Boulders"],
        spec::PATCHES => vec!["Patches"],
        _ => Vec::new(),
    }
}

pub fn compute_bench_loop(_track: &Track) -> BenchLoop {
    BenchLoop {
        start_pos: vec2(BENCH_SPAWN_X, BENCH_LANE_Y),
        start_angle: 0.0,
        cruise: 190.0,
        lane_y: BENCH_LANE_Y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapgen_rows_are_all_generator_rows() {
        let rows = mapgen_rows();
        assert!(rows.len() > 20);
        assert!(rows
            .iter()
            .all(|&i| tuning::DEFS[i].name.starts_with("gen_") && tuning::DEFS[i].rebuild));
        assert!(is_mapgen("MapGen") && !is_mapgen("puddles"));
    }

    #[test]
    fn parses_aliases() {
        assert_eq!(parse_feature("puddles"), Some(spec::PUDDLES));
        assert_eq!(parse_feature("mud"), Some(spec::MUD));
        assert_eq!(parse_feature("jump"), Some(spec::JUMPS));
        assert_eq!(parse_feature("bumps"), Some(spec::BUMPS));
        assert_eq!(parse_feature("kerb"), Some(spec::KERBS));
        assert_eq!(parse_feature("runoff"), Some(spec::RUNOFFS));
        assert_eq!(parse_feature("ice"), Some(spec::ICE));
        assert_eq!(parse_feature("berm"), Some(spec::BERMS));
    }

    #[test]
    fn mixture_repeats_in_order() {
        use crate::track::Surface;
        let mix = [Surface::Dirt, Surface::Asphalt, Surface::Ice];
        assert_eq!(surface_at(BENCH_X0, &mix), Surface::Dirt);
        assert_eq!(surface_at(0.0, &[Surface::Sand]), Surface::Sand);
        let end = BENCH_X0 + BENCH_SURFACE_SPAN * 9.0;
        let mut runs = Vec::new();
        let mut cur = surface_at(BENCH_X0, &mix);
        let mut start = BENCH_X0;
        let mut x = BENCH_X0;
        while x < end {
            let s = surface_at(x, &mix);
            if s != cur {
                runs.push((cur, x - start));
                cur = s;
                start = x;
            }
            x += 4.0;
        }
        assert!(runs.len() >= 6, "{}", runs.len());
        for (i, (s, len)) in runs.iter().enumerate() {
            assert_eq!(*s, mix[i % mix.len()]);
            assert!(*len > 40.0 && *len < 420.0, "{len}");
        }
        let min = runs.iter().take(6).map(|r| r.1).fold(f32::MAX, f32::min);
        let max = runs.iter().take(6).map(|r| r.1).fold(0.0, f32::max);
        assert!(max - min > 20.0, "stretches should not be equal: {runs:?}");
    }

    #[test]
    fn every_feature_has_car_rows() {
        let grip = tuning::DEFS
            .iter()
            .position(|d| d.name == "tyre_grip")
            .expect("tyre_grip row");
        for f in 0..FEATURES.len() {
            let rows = tuning_rows_for_bench(f);
            assert!(rows.contains(&grip), "{} lacks tyre_grip", FEATURES[f]);
            let own = rows
                .iter()
                .position(|&i| group_matches(tuning::DEFS[i].group, CAR_GROUP));
            assert!(rows[own.unwrap()..]
                .iter()
                .all(|&i| group_matches(tuning::DEFS[i].group, CAR_GROUP)));
        }
    }

    #[test]
    fn window_is_fixed_width() {
        let (a0, a1) = window(0.0);
        let (b0, b1) = window(10_000.0);
        assert!((a1 - a0 - (b1 - b0)).abs() < 0.01);
        assert_eq!(snap_x(190.0), 128.0);
    }
}
