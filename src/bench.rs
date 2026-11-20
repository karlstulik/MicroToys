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
/// Repeating dirt tile (must match `track::textures::PAT`).
pub const BENCH_TILE: u32 = 32;
/// How far behind the car the sliding window keeps road.
pub const BENCH_BACK: f32 = 160.0;
/// How far ahead of the car the sliding window keeps road.
pub const BENCH_AHEAD: f32 = 320.0;
/// Window recentres in this many world pixels (tile-aligned so UVs never jump).
pub const BENCH_SNAP: f32 = 64.0;
/// Where the preview car starts along the strip.
pub const BENCH_SPAWN_X: f32 = BENCH_X0 + 48.0;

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

/// Tunable row indices to show in the bench window for this feature.
pub fn tuning_rows_for_bench(feature: usize) -> Vec<usize> {
    let groups = tuning_groups(feature);
    let mut rows = Vec::new();
    for (i, d) in tuning::DEFS.iter().enumerate() {
        if groups.iter().any(|g| group_matches(d.group, g)) {
            rows.push(i);
        }
    }
    rows
}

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
    fn parses_aliases() {
        assert_eq!(parse_feature("puddles"), Some(spec::PUDDLES));
        assert_eq!(parse_feature("mud"), Some(spec::MUD));
        assert_eq!(parse_feature("jump"), Some(spec::JUMPS));
    }

    #[test]
    fn window_is_fixed_width() {
        let (a0, a1) = window(0.0);
        let (b0, b1) = window(10_000.0);
        assert!((a1 - a0 - (b1 - b0)).abs() < 0.01);
        assert_eq!(snap_x(190.0), 128.0);
    }
}
