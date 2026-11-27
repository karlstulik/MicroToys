//! Every number worth tweaking while playing, in one table.
//!
//! Each row of the `tunables!` list below declares a value once: its name, label, group, default,
//! slider range and whether changing it needs the track rebuilt (`true`: baked into the road
//! mesh, e.g. ramps) or takes effect at once (`false`: read every frame, e.g. car physics).
//! Game code reads a value through the generated function of the same name, e.g.
//! `tuning::ramp_h()`. Plain Rust, no Bevy, so it stays usable from unit tests and `car.rs`.
//!
//! Values start from the defaults, then `tuning.txt` (`key=value` lines, written by the feature
//! bench window), then `MICROTOYS_TUNE=key=value,key=value`. `MICROTOYS_TUNE_DUMP=1` prints every
//! value that differs from its default at start-up. To make values the new defaults, paste bench
//! "Copy as Rust" output over the matching rows below (or ask Claude to bake them in).

#![cfg_attr(not(feature = "bench"), allow(dead_code))]

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::LazyLock;

/// File the feature bench saves to and the game loads from (next to the executable's working directory).
pub const FILE: &str = "tuning.txt";

/// Description of one tunable value.
pub struct Def {
    pub name: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub default: f32,
    pub min: f32,
    pub max: f32,
    /// Needs the track rebuilt to take effect.
    pub rebuild: bool,
}

/// Smallest bridge there is, however the values were set: tall enough for cars to pass under it
/// and for it to read as a bridge, with an approach that can reach that height without being
/// steeper than the steepest gradient (20 / 0.40 = 50 px).
pub const BRIDGE_MIN_H: f32 = 20.0;
pub const BRIDGE_MIN_APPROACH: f32 = 50.0;
pub const BRIDGE_MIN_SLOPE: f32 = 0.17;
pub const BRIDGE_MAX_SLOPE: f32 = 0.40;

macro_rules! tunables {
    ($( $name:ident, $label:expr, $group:expr, $default:expr, $min:expr, $max:expr, $rebuild:expr; )*) => {
        /// Index of each value in [`DEFS`] and the value store.
        #[allow(non_camel_case_types, dead_code)]
        #[derive(Clone, Copy)]
        enum Id { $($name),* }

        /// Every tunable value, in display order.
        pub const DEFS: &[Def] = &[
            $( Def {
                name: stringify!($name),
                label: $label,
                group: $group,
                default: $default,
                min: $min,
                max: $max,
                rebuild: $rebuild,
            } ),*
        ];

        $(
            #[doc = $label]
            #[inline]
            pub fn $name() -> f32 { get(Id::$name as usize) }
        )*
    };
}

tunables! {
    // name, label, group, default, min, max, needs track rebuild;
    // Each group (except Car) is shown as a drop-down under the feature it belongs to. A group
    // name with slashes ("Bridge crossing/Approach") is a drop-down nested inside its parent,
    // to any depth.
    ramp_len, "Ramp length", "Jump crossing/Ramp shape", 100.0, 30.0, 240.0, true;
    ramp_h, "Ramp height", "Jump crossing/Ramp shape", 24.0, 0.0, 80.0, true;
    launch_boost, "Ramp launch boost", "Jump crossing/Launch", 1.5, 0.5, 4.0, false;
    launch_vz_per_speed, "Ramp launch per speed", "Jump crossing/Launch", 0.8, 0.2, 2.0, false;
    launch_max_vz, "Ramp max launch speed", "Jump crossing/Launch", 260.0, 60.0, 600.0, false;
    slow_launch_bonus, "Slow-car launch bonus", "Jump crossing/Launch", 0.25, 0.0, 1.5, false;
    gap_landing_keep, "Speed kept in trench", "Jump crossing/Launch", 0.25, 0.0, 1.0, false;
    bridge_h, "Bridge height", "Bridge crossing/Approach", 30.0, BRIDGE_MIN_H, 50.0, true;
    bridge_ramp, "Bridge approach length", "Bridge crossing/Approach", 124.0, BRIDGE_MIN_APPROACH, 124.0, true;
    bridge_slope, "Bridge approach gradient", "Bridge crossing/Approach", 0.242, BRIDGE_MIN_SLOPE, BRIDGE_MAX_SLOPE, true;
    bridge_deck, "Bridge deck length", "Bridge crossing/Deck", 136.0, 136.0, 284.0, true;
    mound_h_max, "Tallest dirt lump", "Dirt mounds/Size", 26.0, 0.0, 60.0, true;
    lump_boost, "Lump launch boost", "Dirt mounds/Launch", 2.0, 0.5, 4.0, false;
    lump_max_vz, "Lump max launch speed", "Dirt mounds/Launch", 300.0, 0.0, 600.0, false;
    crest_height, "Crest jump height", "Crest jumps/Size", 1.0, 0.3, 2.5, true;
    crest_keep, "Crest launch share", "Crest jumps/Launch", 0.5, 0.0, 2.0, false;
    crest_max_vz, "Crest max launch speed", "Crest jumps/Launch", 90.0, 0.0, 400.0, false;
    puddle_size, "Puddle size", "Puddles", 1.0, 0.5, 2.5, true;
    puddle_depth, "Puddle depth", "Puddles", 1.0, 0.0, 2.0, true;
    puddle_shoal_band, "Puddle shoal band", "Puddles/Ramping", 0.55, 0.2, 1.2, true;
    puddle_depth_band, "Puddle depth band", "Puddles/Ramping", 0.55, 0.2, 1.2, true;
    puddle_wet_outer, "Puddle wet reach", "Puddles/Ramping", 4.0, 2.0, 8.0, true;
    puddle_wet_fade, "Puddle wet fade", "Puddles/Ramping", 3.0, 1.0, 6.0, true;
    puddle_paint_start, "Puddle paint start", "Puddles/Ramping", 1.5, 0.5, 3.0, true;
    puddle_paint_band, "Puddle paint band", "Puddles/Ramping", 0.5, 0.2, 1.5, true;
    mud_size, "Mud patch size", "Mud", 1.0, 0.5, 2.0, true;
    mud_hump, "Mud bowl depth", "Mud", 1.0, 0.0, 2.0, true;
    mud_rim_start, "Mud rim start", "Mud/Ramping", 1.5, 0.5, 3.0, true;
    mud_rim_band, "Mud rim band", "Mud/Ramping", 0.5, 0.2, 1.5, true;
    mud_near_outer, "Mud near reach", "Mud/Ramping", 4.0, 2.0, 8.0, true;
    mud_near_fade, "Mud near fade", "Mud/Ramping", 3.0, 1.0, 6.0, true;
    mud_liquid_start, "Mud liquid start", "Mud/Ramping", 1.2, 0.5, 2.5, true;
    mud_liquid_band, "Mud liquid band", "Mud/Ramping", 0.6, 0.2, 1.5, true;
    stone_size, "Stone size", "Stones", 1.0, 0.5, 3.0, true;
    bump_height, "Bump height", "Bumpy road", 1.0, 0.0, 3.0, true;
    kerb_height, "Kerb height", "Raised kerbs", 1.0, 0.0, 3.0, true;
    runoff_width, "Run-off width", "Run-off", 1.0, 0.0, 2.5, true;
    berm_height, "Berm height", "Dirt berms", 1.8, 0.0, 6.0, true;
    berm_dirt_height, "Berm height on dirt (x)", "Dirt berms", 3.5, 1.0, 6.0, true;
    berm_width, "Berm width (% of the road)", "Dirt berms", 100.0, 10.0, 100.0, true;
    berm_exit, "Berm extra length on corner exit (px)", "Dirt berms", 64.0, 0.0, 300.0, true;
    berm_fade, "Berm fade length (px)", "Dirt berms", 96.0, 16.0, 400.0, true;
    berm_width_fade, "Berm width fade at the ends (%)", "Dirt berms", 60.0, 0.0, 100.0, true;
    berm_back, "Berm crest behind the edge (px)", "Dirt berms", 8.0, 0.0, 40.0, true;
    berm_spill, "Berm spill past the edge (px)", "Dirt berms", 100.0, 0.0, 150.0, true;
    berm_catch, "Berm catch", "Dirt berms/Ride", 7.0, 0.0, 20.0, false;
    berm_nitro, "Drift nitro on a berm (x)", "Dirt berms/Ride", 1.5, 1.0, 3.0, false;
    rolling_height, "Rolling road height", "Rolling road", 1.0, 0.0, 3.0, true;
    rolling_length, "Rolling road mound length", "Rolling road", 1.0, 0.6, 2.0, true;
    rolling_keep, "Rolling road launch share", "Rolling road/Launch", 0.5, 0.0, 2.0, false;
    rolling_max_vz, "Rolling road max launch speed", "Rolling road/Launch", 90.0, 0.0, 400.0, false;
    hill_height, "Hill height", "Hills", 1.0, 0.0, 2.5, true;
    hill_size, "Hill size", "Hills", 1.0, 0.5, 2.0, true;
    dip_depth, "Hollow depth", "Hollows", 1.0, 0.0, 2.5, true;
    lake_size, "Lake size", "Lakes", 1.0, 0.4, 2.5, true;
    wood_size, "Wood size", "Woods", 1.0, 0.4, 2.5, true;
    tree_size, "Tree size", "Woods", 1.0, 0.5, 2.0, true;
    rock_size, "Loose rock size", "Loose rocks", 1.0, 0.4, 3.0, true;
    boulder_size, "Boulder size", "Boulders", 1.0, 0.5, 2.0, true;
    patch_size, "Patch size", "Patches", 1.0, 0.4, 2.5, true;
    gen_rule_crossings, "Maps may cross themselves", "Map generator/Crossings", 1.0, 0.0, 1.0, true;
    gen_rule_shapes, "Big road shapes", "Map generator/Loop", 1.0, 0.0, 1.0, true;
    gen_rule_zigzag, "Zigzag climbs", "Map generator/Loop", 1.0, 0.0, 1.0, true;
    gen_rule_min_length, "Same lap length on every map", "Map generator/Loop", 1.0, 0.0, 1.0, true;
    gen_rule_sections, "Surface changes", "Map generator/Road/Surfaces", 1.0, 0.0, 1.0, true;
    gen_theme_meadow, "Meadow (dirt) weight", "Map generator/Themes", 30.0, 0.0, 100.0, true;
    gen_theme_racetrack, "Racetrack weight", "Map generator/Themes", 30.0, 0.0, 100.0, true;
    gen_theme_desert, "Desert weight", "Map generator/Themes", 14.0, 0.0, 100.0, true;
    gen_theme_snow, "Snow weight", "Map generator/Themes", 13.0, 0.0, 100.0, true;
    gen_theme_autumn, "Autumn weight", "Map generator/Themes", 13.0, 0.0, 100.0, true;
    gen_history_min, "Earlier traffic at the start, least (laps)", "Map generator/Road/Tracks", 0.0, 0.0, 8.0, true;
    gen_history_max, "Earlier traffic at the start, most (laps)", "Map generator/Road/Tracks", 6.0, 0.0, 8.0, true;
    gen_rule_track_racing, "Lay the racing line", "Map generator/Road/Tracks", 1.0, 0.0, 1.0, true;
    gen_rule_track_ramps, "Tracks run over ramps", "Map generator/Road/Tracks", 0.0, 0.0, 1.0, true;
    gen_rule_track_puddles, "Tracks run through puddles", "Map generator/Road/Tracks", 0.0, 0.0, 1.0, true;
    gen_rule_track_tarmac, "Tracks on paved road", "Map generator/Road/Tracks", 0.0, 0.0, 1.0, true;
    gen_track_racing_base, "Racing line strength (%)", "Map generator/Road/Tracks", 35.0, 0.0, 100.0, true;
    gen_track_racing_busy, "Racing line extra strength on a busy road (%)", "Map generator/Road/Tracks", 50.0, 0.0, 100.0, true;
    gen_track_other_min, "Other lines' strength, least (%)", "Map generator/Road/Tracks", 45.0, 0.0, 100.0, true;
    gen_track_other_max, "Other lines' strength, most (%)", "Map generator/Road/Tracks", 95.0, 0.0, 100.0, true;
    gen_track_cut_base, "Other lines' gaps, quiet road (%)", "Map generator/Road/Tracks", 80.0, 0.0, 100.0, true;
    gen_track_cut_busy, "Other lines' fewer gaps on a busy road (%)", "Map generator/Road/Tracks", 65.0, 0.0, 100.0, true;
    gen_track_sep, "Gap between the two wheel tracks (px)", "Map generator/Road/Tracks", 8.0, 2.0, 24.0, true;
    gen_track_wander_min, "Other lines' weave, least (px)", "Map generator/Road/Tracks", 6.0, 0.0, 40.0, true;
    gen_track_wander_max, "Other lines' weave, most (px)", "Map generator/Road/Tracks", 20.0, 0.0, 40.0, true;
    gen_track_width, "Track line width (px)", "Map generator/Road/Tracks", 1.3, 0.5, 4.0, true;
    gen_track_opacity, "Track darkness (%)", "Map generator/Road/Tracks", 100.0, 20.0, 200.0, true;
    gen_pure_dirt, "Pure dirt track chance (%)", "Map generator/Road/Surfaces", 15.0, 0.0, 100.0, true;
    gen_mud_share, "Most of the lap that is mud road (%)", "Map generator/Road/Surfaces", 15.0, 0.0, 100.0, true;
    gen_rule_sand_limit,"Keep sand sections short", "Map generator/Road/Surfaces", 1.0, 0.0, 1.0, true;
    gen_rule_snow, "Snowy surfaces on snow maps", "Map generator/Road/Surfaces", 1.0, 0.0, 1.0, true;
    gen_rule_paved_start, "Start and finish are tarmac", "Map generator/Road/Surfaces", 1.0, 0.0, 1.0, true;
    gen_rule_crossing_dirt, "Crossing ground is dirt", "Map generator/Crossings", 1.0, 0.0, 1.0, true;
    gen_fig8_paved, "Figure-8 chance, tarmac (%)", "Map generator/Crossings", 50.0, 0.0, 100.0, true;
    gen_fig8_other, "Figure-8 chance, other themes (%)", "Map generator/Crossings", 20.0, 0.0, 100.0, true;
    gen_cross_jump, "Jump share of crossings (%)", "Map generator/Crossings", 30.0, 0.0, 100.0, true;
    gen_cross_bridge, "Bridge share of crossings (%)", "Map generator/Crossings", 30.0, 0.0, 100.0, true;
    gen_wiggle_paved_min, "Detours on tarmac, least", "Map generator/Loop", 22.0, 0.0, 80.0, true;
    gen_wiggle_paved_max, "Detours on tarmac, most", "Map generator/Loop", 34.0, 0.0, 80.0, true;
    gen_wiggle_other_min, "Detours elsewhere, least", "Map generator/Loop", 40.0, 0.0, 160.0, true;
    gen_wiggle_other_max, "Detours elsewhere, most", "Map generator/Loop", 79.0, 0.0, 160.0, true;
    gen_rule_flow, "Judge the rhythm of the lap", "Map generator/Loop", 1.0, 0.0, 1.0, true;
    gen_flow_weight, "Rhythm weight (vs shape variety)", "Map generator/Loop", 10.0, 0.0, 40.0, true;
    gen_flow_tight_run, "Hairpins etc. in a row before it counts against", "Map generator/Loop", 2.0, 1.0, 6.0, true;
    gen_flow_corner_run, "Plain corners in a row before it counts against", "Map generator/Loop", 3.0, 1.0, 8.0, true;
    gen_rule_open, "Leave open land (don't fill the map)", "Map generator/Loop", 1.0, 0.0, 1.0, true;
    gen_open_weight, "Open land weight (vs shape variety)", "Map generator/Loop", 40.0, 0.0, 80.0, true;
    gen_open_region, "Open area that earns the full bonus (cells)", "Map generator/Loop", 12.0, 1.0, 30.0, true;
    gen_open_sliver_cost, "Cost per sliver of land between roads", "Map generator/Loop", 0.75, 0.0, 3.0, true;
    gen_open_ring_cost, "Cost of touching all four map edges", "Map generator/Loop", 1.5, 0.0, 6.0, true;
    gen_loop_inset, "Bare loop starts inside the border, most (cells)", "Map generator/Loop", 1.0, 0.0, 2.0, true;
    gen_lap_slack, "Lap length counted as on target within (half cells)", "Map generator/Loop", 4.0, 0.0, 8.0, true;
    gen_join_passes, "Join smoothing passes (0 = off)", "Map generator/Road/Shape", 16.0, 0.0, 60.0, true;
    gen_join_reach, "Join smoothing reach (samples of 8 px)", "Map generator/Road/Shape", 10.0, 2.0, 24.0, true;
    gen_brake_zone, "Wide road before a sharp bend chance (%)", "Map generator/Road/Shape", 60.0, 0.0, 100.0, true;
    gen_tries, "Loops tried per map", "Map generator/Loop", 200.0, 1.0, 300.0, true;
    gen_lap_length, "Lap length wanted (cells)", "Map generator/Loop", 30.0, 16.0, 56.0, true;
    gen_road_width, "Road width (% of the full width)", "Map generator/Road/Shape", 100.0, 50.0, 100.0, true;
    gen_inner_radius, "Sharpest inside curve of a barrier (px)", "Map generator/Road/Shape", 24.0, 8.0, 100.0, true;
    gen_shape_chance, "Chance a big shape is used (%)", "Map generator/Loop", 80.0, 0.0, 100.0, true;
    gen_zigzag_chance, "Zigzag climb chance (%)", "Map generator/Loop", 30.0, 0.0, 100.0, true;
    gen_zigzag_bonus, "Hairpin score on a zigzag", "Map generator/Loop", 6.0, 1.0, 12.0, true;
    gen_sections_min, "Surface sections, least", "Map generator/Road/Surfaces", 3.0, 1.0, 12.0, true;
    gen_sections_max, "Surface sections, most", "Map generator/Road/Surfaces", 5.0, 1.0, 12.0, true;
    gen_snow_switch, "Snow patch change (%)", "Map generator/Road/Surfaces", 40.0, 0.0, 100.0, true;
    gen_snow_clear, "Snow-free share (%)", "Map generator/Road/Surfaces", 25.0, 0.0, 100.0, true;
    gen_snow_dust, "Dusting-only share (%)", "Map generator/Road/Surfaces", 30.0, 0.0, 100.0, true;
    gen_berm_chance, "Gentle bend berm chance (%)", "Map generator/Road/Surfaces", 80.0, 0.0, 100.0, true;
    gen_berm_sharp_chance, "Sharp bend berm chance (%)", "Map generator/Road/Surfaces", 100.0, 0.0, 100.0, true;
    gen_hills_min, "Hills, least", "Map generator/Land/Terrain", 8.0, 0.0, 30.0, true;
    gen_hills_max, "Hills, most", "Map generator/Land/Terrain", 12.0, 0.0, 30.0, true;
    gen_dips_min, "Hollows, least", "Map generator/Land/Terrain", 3.0, 0.0, 15.0, true;
    gen_dips_max, "Hollows, most", "Map generator/Land/Terrain", 5.0, 0.0, 15.0, true;
    gen_lakes_green_min, "Lakes in meadow and autumn, least", "Map generator/Land/Terrain", 2.0, 0.0, 10.0, true;
    gen_lakes_green_max, "Lakes in meadow and autumn, most", "Map generator/Land/Terrain", 3.0, 0.0, 10.0, true;
    gen_lakes_snow_min, "Lakes in snow, least", "Map generator/Land/Terrain", 1.0, 0.0, 10.0, true;
    gen_lakes_snow_max, "Lakes in snow, most", "Map generator/Land/Terrain", 2.0, 0.0, 10.0, true;
    gen_lakes_dry_max, "Lakes on racetrack and desert, most", "Map generator/Land/Terrain", 1.0, 0.0, 10.0, true;
    gen_woods_min, "Woods, least", "Map generator/Land/Scenery", 6.0, 0.0, 30.0, true;
    gen_woods_max, "Woods, most", "Map generator/Land/Scenery", 10.0, 0.0, 30.0, true;
    gen_patches_min, "Grass and bush patches, least", "Map generator/Land/Scenery", 9.0, 0.0, 40.0, true;
    gen_patches_max, "Grass and bush patches, most", "Map generator/Land/Scenery", 14.0, 0.0, 40.0, true;
    gen_lone_trees, "Lone tree chance (%)", "Map generator/Land/Scenery", 4.0, 0.0, 30.0, true;
    gen_rock_tries, "Loose rock tries", "Map generator/Land/Scenery", 170.0, 0.0, 800.0, true;
    gen_peaks, "Peak boulders", "Map generator/Land/Scenery", 3.0, 0.0, 10.0, true;
    gen_clumps, "Boulder clumps", "Map generator/Land/Scenery", 3.0, 0.0, 10.0, true;
    gen_rings, "Boulder rings", "Map generator/Land/Scenery", 2.0, 0.0, 10.0, true;
    gen_singles, "Single boulders", "Map generator/Land/Scenery", 16.0, 0.0, 60.0, true;
    gen_puddles, "Puddle limit", "Map generator/Road/Hazards", 10.0, 0.0, 60.0, true;
    gen_mud, "Mud patch limit", "Map generator/Road/Hazards", 5.0, 0.0, 40.0, true;
    gen_rolling, "Rolling stretch limit", "Map generator/Road/Rolling", 3.0, 0.0, 10.0, true;
    gen_ramps, "Road ramp limit", "Map generator/Road/Ramps", 7.0, 0.0, 30.0, true;
    gen_stones, "Stone limit", "Map generator/Road/Hazards", 80.0, 0.0, 300.0, true;
    gen_lump_starts, "Dirt lump chain start limit", "Map generator/Road/Mounds", 60.0, 0.0, 100.0, true;
    gen_lump_curve_margin, "Mound clearance before a curve (steps)", "Map generator/Road/Mounds", 3.0, 0.0, 12.0, true;
    gen_small_mounds, "Small mound limit", "Map generator/Road/Mounds", 40.0, 0.0, 150.0, true;
    gen_small_mound_h, "Small mound height, tallest (px)", "Map generator/Road/Mounds", 7.0, 1.0, 20.0, true;
    gen_rule_ramps_horizontal, "Ramps only on straights across the screen", "Map generator/Road/Ramps", 1.0, 0.0, 1.0, true;
    gen_rule_ramps_tarmac, "Ramps allowed on tarmac", "Map generator/Road/Ramps", 0.0, 0.0, 1.0, true;
    gen_rule_ramps_clear, "Keep ramps clear of puddles, mud and lumps", "Map generator/Road/Ramps", 1.0, 0.0, 1.0, true;
    gen_rule_fluid_settle, "Fluids settle in the lowest ground", "Map generator/Road/Hazards", 1.0, 0.0, 1.0, true;
    gen_fluid_reach, "Fluid settling reach (samples)", "Map generator/Road/Hazards", 14.0, 0.0, 40.0, true;
    gen_rule_roll_straight, "Rolling only on straights across the screen", "Map generator/Road/Rolling", 0.0, 0.0, 1.0, true;
    gen_rule_roll_tarmac, "Rolling allowed on tarmac", "Map generator/Road/Rolling", 1.0, 0.0, 1.0, true;
    gen_rule_roll_clear, "Keep rolling clear of puddles, mud and lumps", "Map generator/Road/Rolling", 0.0, 0.0, 1.0, true;
    gen_ramp_gap, "Space between ramps (samples)", "Map generator/Road/Ramps", 90.0, 10.0, 300.0, true;
    gen_ramp_roll_gap, "Space between ramps and rolling stretches (samples)", "Map generator/Road/Ramps", 0.0, 0.0, 100.0, true;
    gen_ramp_runway, "Level runway either side (samples)", "Map generator/Road/Ramps", 6.0, 0.0, 20.0, true;
    gen_ramp_skip, "Chance a non-dirt ramp is dropped (%)", "Map generator/Road/Ramps", 60.0, 0.0, 100.0, true;
    gen_ramp_dirt_scale, "Dirt ramp size (%)", "Map generator/Road/Ramps", 135.0, 50.0, 250.0, true;
    gen_ramp_climb_min, "Climb length, least (samples)", "Map generator/Road/Ramps", 12.0, 4.0, 60.0, true;
    gen_ramp_climb_max, "Climb length, most (samples)", "Map generator/Road/Ramps", 26.0, 4.0, 60.0, true;
    gen_ramp_height_min, "Height, least (px)", "Map generator/Road/Ramps", 12.0, 2.0, 100.0, true;
    gen_ramp_height_max, "Height, most (px)", "Map generator/Road/Ramps", 40.0, 2.0, 100.0, true;
    gen_ramp_top_min, "Level top, least (samples)", "Map generator/Road/Ramps", 8.0, 0.0, 40.0, true;
    gen_ramp_top_max, "Level top, most (samples)", "Map generator/Road/Ramps", 20.0, 0.0, 40.0, true;
    gen_ramp_drop_min, "Drop length, least (samples)", "Map generator/Road/Ramps", 6.0, 2.0, 30.0, true;
    gen_ramp_drop_max, "Drop length, most (samples)", "Map generator/Road/Ramps", 10.0, 2.0, 30.0, true;
    gen_clearance, "Clearance round puddles, mud, lumps (px)", "Map generator/Road/Ramps", 24.0, 0.0, 100.0, true;
    gen_roll_mounds_min, "Rolling mounds, least", "Map generator/Road/Rolling", 3.0, 1.0, 12.0, true;
    gen_roll_mounds_max, "Rolling mounds, most", "Map generator/Road/Rolling", 6.0, 1.0, 12.0, true;
    gen_roll_amp_min, "Rolling mound height, least (px)", "Map generator/Road/Rolling", 6.0, 1.0, 40.0, true;
    gen_roll_amp_max, "Rolling mound height, most (px)", "Map generator/Road/Rolling", 15.0, 1.0, 40.0, true;
    gen_roll_skip, "Chance a non-dirt rolling stretch is dropped (%)", "Map generator/Road/Rolling", 50.0, 0.0, 100.0, true;
    gen_roll_dirt_scale, "Dirt rolling height (%)", "Map generator/Road/Rolling", 130.0, 50.0, 250.0, true;
    gen_roll_margin, "Rolling stretch margin (samples)", "Map generator/Road/Rolling", 6.0, 0.0, 20.0, true;
    gen_roll_wave_min, "Gap between mounds, least (samples)", "Map generator/Road/Rolling", 14.0, 4.0, 60.0, true;
    gen_roll_wave_max, "Gap between mounds, most (samples)", "Map generator/Road/Rolling", 24.0, 4.0, 60.0, true;
    gen_lump_straight, "Lump road straightness (1 = dead straight)", "Map generator/Road/Mounds", 0.75, 0.5, 1.0, true;
    gen_lump_horizontal, "Lump road direction (1 = dead horizontal)", "Map generator/Road/Mounds", 0.75, 0.0, 1.0, true;
    gen_lump_stride, "Lump straight length (samples per step)", "Map generator/Road/Mounds", 2.0, 1.0, 4.0, true;
    gen_lump_apart_dirt, "Chain start spacing on dirt (x lump spacing)", "Map generator/Road/Mounds", 1.0, 0.0, 4.0, true;
    gen_lump_apart_other, "Chain start spacing elsewhere (x lump spacing)", "Map generator/Road/Mounds", 2.0, 0.0, 4.0, true;
    gen_mud_mound_chance, "Chance a mud patch has a mound before it (%)", "Map generator/Road/Mounds", 70.0, 0.0, 100.0, true;
    gen_mud_mound_gap_min, "Mound crest to mud edge, least (px)", "Map generator/Road/Mounds", 10.0, 0.0, 100.0, true;
    gen_mud_mound_gap_max, "Mound crest to mud edge, most (px)", "Map generator/Road/Mounds", 50.0, 0.0, 100.0, true;
    gen_field_gap, "Rally field link spacing (samples)", "Map generator/Road/Mounds", 30.0, 0.0, 60.0, true;
    gen_field_stagger, "Rally field mound stagger (samples)", "Map generator/Road/Mounds", 10.0, 0.0, 30.0, true;
    gen_lump_width_min, "Lump half-width, narrowest (px)", "Map generator/Road/Mounds", 26.0, 4.0, 80.0, true;
    gen_lump_width_max, "Lump half-width, widest (px)", "Map generator/Road/Mounds", 50.0, 4.0, 80.0, true;
    gen_lump_full_chance, "Chance a lump spans the whole road (%)", "Map generator/Road/Mounds", 25.0, 0.0, 100.0, true;
    gen_cluster_height, "Cluster lump height (% of normal)", "Map generator/Road/Mounds", 60.0, 20.0, 100.0, true;
    gen_cluster_chance, "Big lump cluster chance (%)", "Map generator/Road/Mounds", 50.0, 0.0, 100.0, true;
    gen_cluster_min, "Big lumps in a cluster, least", "Map generator/Road/Mounds", 8.0, 2.0, 40.0, true;
    gen_cluster_max, "Big lumps in a cluster, most", "Map generator/Road/Mounds", 18.0, 2.0, 40.0, true;
    gen_cluster_spread, "Cluster spread (samples)", "Map generator/Road/Mounds", 16.0, 0.0, 60.0, true;
    gen_cluster_mix, "Small mounds mixed into clusters (%)", "Map generator/Road/Mounds", 30.0, 0.0, 100.0, true;
    gen_lump_jitter, "Randomness of chain spacing (%)", "Map generator/Road/Mounds", 30.0, 0.0, 90.0, true;
    gen_lump_gap, "Lump chain spacing (samples)", "Map generator/Road/Mounds", 14.0, 0.0, 40.0, true;
    gen_lump_links_min, "Lumps after the first, least", "Map generator/Road/Mounds", 1.0, 0.0, 6.0, true;
    gen_lump_links_max, "Lumps after the first, most", "Map generator/Road/Mounds", 4.0, 0.0, 6.0, true;
    gen_mud_lump_skip, "Chance a mud-road lump is dropped (%)", "Map generator/Road/Mounds", 35.0, 0.0, 100.0, true;
    gen_field_chance, "Rally field chance (%)", "Map generator/Road/Mounds", 75.0, 0.0, 100.0, true;
    gen_puddle_gap, "Space between puddles (samples)", "Map generator/Road/Hazards", 28.0, 4.0, 100.0, true;
    gen_puddle_deep, "Deep puddle chance (%)", "Map generator/Road/Hazards", 30.0, 0.0, 100.0, true;
    gen_wet_meadow, "Meadow and racetrack wetness (%)", "Map generator/Road/Hazards", 170.0, 0.0, 300.0, true;
    gen_wet_desert, "Desert wetness (%)", "Map generator/Road/Hazards", 20.0, 0.0, 300.0, true;
    gen_wet_snow, "Snow wetness (%)", "Map generator/Road/Hazards", 170.0, 0.0, 300.0, true;
    gen_wet_autumn, "Autumn wetness (%)", "Map generator/Road/Hazards", 120.0, 0.0, 300.0, true;
    gen_puddle_tarmac, "Most clear puddles on tarmac", "Map generator/Road/Hazards", 2.0, 0.0, 6.0, true;
    gen_mud_gap, "Space between mud patches (px)", "Map generator/Road/Hazards", 90.0, 20.0, 400.0, true;
    gen_mud_lump_gap, "Mud distance from lumps (samples)", "Map generator/Road/Hazards", 28.0, 0.0, 80.0, true;
    air_g, "Gravity in the air", "Car", 420.0, 100.0, 1200.0, false;
    fall_mult, "Extra gravity falling", "Car", 1.9, 1.0, 4.0, false;
    air_nitro, "Nitro earned in the air", "Car", 0.5, 0.0, 2.0, false;
    tyre_grip, "Tyre grip", "Car", 700.0, 200.0, 1600.0, false;
    slide_grip, "Grip share while sliding", "Car", 0.7, 0.2, 1.0, false;
    slide_turn, "Extra turn on slippery ground", "Car", 0.5, 0.0, 2.0, false;
    reverse_max, "Reverse top speed", "Car", 90.0, 20.0, 300.0, false;
    wall_bounce, "Wall bounce", "Car", 0.3, 0.0, 1.0, false;
    body_bounce, "Body bounce", "Car", 1.0, 0.0, 2.0, false;
    wall_drag, "Wall scrape drag", "Car", 0.15, 0.0, 1.0, false;
    takeoff_min_vz, "Min rise to take off", "Car", 30.0, 0.0, 120.0, false;
    drift_min_speed, "Slowest drift", "Car/Drift", 90.0, 20.0, 250.0, false;
    drift_min_angle, "Smallest drift angle", "Car/Drift", 0.12, 0.02, 0.6, false;
    drift_max_angle, "Spin-out angle", "Car/Drift", 1.1, 0.5, 1.6, false;
    drift_grip, "Grip share on the power", "Car/Drift", 0.5, 0.1, 1.0, false;
    drift_carry, "Speed carried through a drift", "Car/Drift", 0.6, 0.0, 1.0, false;
    drift_yaw, "Tail swing of a loose car", "Car/Drift", 4.0, 0.0, 12.0, false;
    drift_flick, "Brake flick swing", "Car/Drift", 1.6, 0.0, 3.0, false;
    drift_nitro, "Nitro earned drifting", "Car/Drift", 0.35, 0.0, 2.0, false;
}

/// One-line explanation of the value `name` (shown by the feature bench window).
pub fn help(name: &str) -> &'static str {
    match name {
        "ramp_len" => "Length of each ramp up to and down from the trench (px). A tall ramp is automatically made longer so it is never steeper than the default slope.",
        "ramp_h" => "Height of the jump ramps (px).",
        "bridge_h" => "Height of the bridge deck above the ground (px). Never more than approach length x gradient.",
        "bridge_ramp" => "Length of the approach that climbs onto and off the bridge (px). Deck plus approach has to fit on the straight road at the crossing, so a longer deck leaves a shorter approach.",
        "bridge_deck" => "Length of the flat deck over the other road (px), at least as long as the road it spans. A longer deck shortens the longest approach that fits.",
        "bridge_slope" => "How steep the approach is (height gained per px of length). Changing it keeps the height and changes the approach length to match.",
        "mound_h_max" => "Height of the tallest dirt lump on the road (px).",
        "launch_boost" => "Multiplier on how hard a jump ramp throws the car upward.",
        "launch_vz_per_speed" => "Highest upward take-off speed from a ramp, as a multiple of the car's forward speed.",
        "launch_max_vz" => "Absolute cap on the upward take-off speed from a ramp (px/s).",
        "slow_launch_bonus" => "Extra launch for slow cars so they still jump; fades out towards top speed.",
        "gap_landing_keep" => "Share of its speed a car keeps if it misses the landing ramp and drops into the trench.",
        "lump_boost" => "How much of a dirt lump's rise the car keeps when it leaves it.",
        "lump_max_vz" => "Cap on the upward take-off speed from a dirt lump (px/s).",
        "crest_keep" => "Share of an ordinary hill's rise the car carries over its crest.",
        "crest_max_vz" => "Cap on the upward take-off speed from an ordinary crest (px/s).",
        "takeoff_min_vz" => "Upward road speed below which a rise is just a bump and the car stays on the ground (px/s).",
        "air_g" => "Downward pull on a car in the air (px/s^2).",
        "fall_mult" => "Gravity is this much stronger once the car is falling, so jumps float up but drop back fast.",
        "tyre_grip" => "Sideways force the tyres can give on full-grip ground (px/s^2); beyond it the car slides.",
        "slide_grip" => "Share of its grip the tyres keep once they are sliding.",
        "slide_turn" => "How much faster the wheel swings the nose round on slippery ground.",
        "reverse_max" => "Top speed when backing up (px/s).",
        "drift_min_speed" => "Below this speed (px/s) a slide is just a skid, not a drift.",
        "drift_min_angle" => "Angle (rad) between where the car points and where it goes before a slide counts as a drift.",
        "drift_max_angle" => "Past this slide angle (rad) the car has spun: no drift help until it straightens up.",
        "drift_grip" => "Share of their sideways grip the tyres keep in a drift with the throttle down (lifting off restores it).",
        "drift_carry" => "How much of the speed a drift would scrub off is swung round to the nose instead (scaled by the drift setup).",
        "drift_yaw" => "How hard a loose car's tail keeps swinging out on the power, per unit of looseness (rad/s per rad of slide).",
        "drift_flick" => "Spin (rad/s) a fresh stab of the brake while steering gives the car, to start a drift.",
        "air_nitro" => "Seconds of nitro a car earns for each second it spends airborne off a ramp.",
        "drift_nitro" =>"Seconds of nitro a full-angle, top-speed, perfectly set-up drift earns per second.",
        "body_bounce" => "How much every car's body bounces on its springs (0 = rigid, 1 = usual); each design, part and dial scales it further.",
        "wall_bounce" => "Share of the speed into a wall that comes back out of it.",
        "wall_drag" => "Share of the speed into a wall that is also lost scraping along it.",
        "crest_height" => "How tall the road-ramp crests are (1 = usual).",
        "puddle_size" => "Size of puddles (1 = usual).",
        "puddle_depth" => "How deep puddles are (1 = usual, 0 = only thin films).",
        "puddle_shoal_band" => "Width of the puddle shoal where depth eases to the road (in radii).",
        "puddle_depth_band" => "Width of the puddle physics depth ramp (in radii).",
        "puddle_wet_outer" => "Squared-distance where wetness around a puddle reaches 0.",
        "puddle_wet_fade" => "Span of the wetness falloff beyond the puddle edge.",
        "puddle_paint_start" => "Where painted puddle/mud colour starts fading in (squared radii).",
        "puddle_paint_band" => "Width of the painted edge ramp (in radii).",
        "mud_size" => "Size of mud patches (1 = usual).",
        "mud_hump" => "Depth of mud bowls carved into the road (1 = usual, 0 = flat).",
        "mud_rim_start" => "Where mud firmness / paint starts fading (squared radii).",
        "mud_rim_band" => "Width of the mud rim ramp (in radii).",
        "mud_near_outer" => "Squared-distance where proximity to mud reaches 0.",
        "mud_near_fade" => "Span of the mud proximity falloff beyond the patch.",
        "mud_liquid_start" => "Where mud liquidity starts easing in (squared radii).",
        "mud_liquid_band" => "Width of the mud liquidity ramp (in radii).",
        "stone_size" => "Size of the stones on the road (1 = usual).",
        "bump_height" => "How tall the small undulation on loose roads is (1 = usual, 0 = smooth).",
        "kerb_height" => "How tall the raised kerbs on loose-surface bends stand (1 = usual, 0 = flat).",
        "berm_height" => "How tall the crest of the mound making up a berm stands (1 = usual, 0 = flat).",
        "berm_width" => "How far a berm reaches in from the road's outer edge, as a share of the whole road: 100 banks it all the way across, from the inside edge.",
        "berm_fade" => "How long each end of a berm takes to fade away (px). A longer fade runs further past the bend, making a longer berm.",
        "berm_width_fade" => "How much a berm narrows as it fades: 0 keeps its full width to the ends, 100 tapers it to a point.",
        "berm_spill" => "How far the back of a berm runs past the road's edge, under the barrier and out beyond the track (px). 0 ends it at the edge.",
        "berm_dirt_height" => "How many times taller berms stand on dirt than on other surfaces.",
        "berm_back" => "How far past the road's edge the peak of a berm sits (px). 0 puts it right on the edge, so the road only ever runs up its near side.",
        "berm_exit" => "How much further a berm carries on at full height past the way out of its corner, before it fades (px). Not shown on the bench strip, which has no corners.",
        "berm_catch" => "How quickly a berm turns a car's outward slide along the road (per second, at the top of the bank). The speed is kept, not scrubbed off.",
        "berm_nitro" => "Nitro earned by a drift is multiplied by this while the car rides a berm.",
        "gen_berm_chance" => "Chance, in percent, that a gentle bend gets a berm on the outside. Bends in between get a chance in between.",
        "gen_berm_sharp_chance" => "Chance, in percent, that a sharp corner gets a berm on the outside.",
        "runoff_width" => "How far a run-off strip opens the road past its usual edge (1 = usual, 0 = no extra width).",
        "rolling_height" => "How tall the rolling-road mounds are (1 = usual, 0 = flat).",
        "rolling_length" => "How long each rolling-road mound is (1 = usual).",
        "rolling_keep" => "How much of its climb over a rolling-road mound a car keeps as upward speed when it leaves the mound.",
        "rolling_max_vz" => "Absolute cap on the upward speed a car gets from a rolling-road mound (px/s).",
        "hill_height" => "Height of the hills in the landscape (1 = usual, 0 = flat land).",
        "hill_size" => "Width of the hills (1 = usual).",
        "dip_depth" => "Depth of the hollows in the ground (1 = usual).",
        "lake_size" => "Size of lakes (1 = usual).",
        "wood_size" => "Size of the round woods (1 = usual).",
        "tree_size" => "Size of every tree (1 = usual).",
        "rock_size" => "Size of the loose rocks scattered over the land (1 = usual).",
        "boulder_size" => "Size of all the big boulders (1 = usual).",
        "patch_size" => "Size of the grass and bush patches (1 = usual).",
        "gen_rule_crossings" => "Off: every circuit is a plain loop with no crossing (overrides crossing pins).",
        "gen_rule_shapes" => "Off: no hairpins, sweepers, esses and the like; the road is plain straights and single corners (long straights stay).",
        "gen_rule_zigzag" => "Off: no map is a zigzag climb, even if asked for.",
        "gen_rule_min_length" => "Off: loop length is ignored; otherwise the loop closest to the wanted lap length is kept.",
        "gen_theme_meadow" => "How likely a random map is a meadow (relative to the other weights).",
        "gen_theme_racetrack" => "How likely a random map is a racetrack, in any land (relative to the other weights).",
        "gen_theme_desert" => "How likely a random map is a desert (relative to the other weights).",
        "gen_theme_snow" => "How likely a random map is snowy (relative to the other weights).",
        "gen_theme_autumn" => "How likely a random map is autumn (relative to the other weights).",
        "gen_rule_track_racing" => "On: the first lap's racing line (following the best line through the bends) is laid. Off: only the wandering lines of other drivers.",
        "gen_rule_track_ramps" => "On: old tracks also run over ramps and jumps. Off: they stop short of them.",
        "gen_rule_track_puddles" => "On: old tracks also run through puddles. Off: they skip them.",
        "gen_rule_track_tarmac" => "On: old tracks are also drawn on paved road. Off: loose surfaces only.",
        "gen_track_racing_base" => "How strong (heavy and dark) the racing line is on a nearly clean road.",
        "gen_track_racing_busy" => "How much stronger the racing line gets as the road approaches the most laps.",
        "gen_track_other_min" => "Weakest strength of a wandering line from another driver.",
        "gen_track_other_max" => "Strongest strength of a wandering line from another driver.",
        "gen_track_cut_base" => "How patchy other drivers' lines are on a quiet road: higher breaks them into shorter stretches.",
        "gen_track_cut_busy" => "How much the patchiness falls as the road gets busier, so lines run longer.",
        "gen_track_sep" => "Distance between a car's left and right wheel track.",
        "gen_track_wander_min" => "Least sideways weave of another driver's line.",
        "gen_track_wander_max" => "Most sideways weave of another driver's line.",
        "gen_track_width" => "Width of each track line.",
        "gen_track_opacity" => "How dark the old tracks are: 100 is the usual, more makes them stand out.",
        "gen_history_min" => "Fewest laps of earlier traffic whose tyre tracks the road starts with (0 = can be clean).",
        "gen_history_max" => "Most laps of earlier traffic whose tyre tracks the road starts with, when the map does not fix the amount.",
        "gen_pure_dirt" => "Chance (%) that a map on loose ground is dirt all the way round (start line still tarmac).",
        "gen_rule_sections" => "Off: the whole lap is one surface.",
        "gen_mud_share" => "Most of the road shapes that may be deep-mud road; any more turn to dirt. 100 = no limit.",
        "gen_rule_sand_limit" => "Off: sand may run for several shapes in a row (brutal).",
        "gen_rule_snow" => "Off: snow maps use the ordinary surfaces.",
        "gen_rule_paved_start" => "Off: the start line pieces take the section's surface like any other.",
        "gen_rule_crossing_dirt" => "Off: the ground at a crossing takes the section's surface (tarmac, sand ...).",
        "gen_fig8_paved" => "Chance (%) that a tarmac map is a figure-8 whose road crosses itself (always on a bridge).",
        "gen_fig8_other" => "Chance (%) that a dirt, desert, snow or autumn map is a figure-8 that crosses itself.",
        "gen_cross_jump" => "Of the maps that cross themselves, the share (%) with a jump crossing. Tarmac always uses a bridge.",
        "gen_cross_bridge" => "Of the maps that cross themselves, the share (%) with a bridge. What is left after jump and bridge is a flat crossing.",
        "gen_wiggle_paved_min" => "Fewest random detours pushed into a tarmac loop. Each adds about two corners.",
        "gen_wiggle_paved_max" => "Most random detours pushed into a tarmac loop.",
        "gen_wiggle_other_min" => "Fewest random detours pushed into a loop on other themes.",
        "gen_wiggle_other_max" => "Most random detours pushed into a loop on other themes.",
        "gen_rule_open" => "Off: how much open land a lap leaves is ignored when picking between candidate loops.",
        "gen_open_weight" => "How much open land counts when comparing candidate loops (the rhythm uses Rhythm weight; each big shape is worth 10-40).",
        "gen_open_region" => "Size of the largest patch of open land (cells, not counting the insides of big shapes) that earns the whole bonus; smaller patches earn part of it.",
        "gen_open_sliver_cost" => "Score lost for every empty cell with road on three or four sides: the thin slivers of land a run of one-cell detours leaves.",
        "gen_open_ring_cost" => "Score lost when the lap touches all four edges of the map.",
        "gen_loop_inset" => "A loop without a crossing starts as a rectangle inside the map border by up to this many cells on the left, right and top (the bottom row keeps the start line). Detours may still push it outwards.",
        "gen_lap_slack" => "Loops whose length is within this many half cells of Lap length wanted all count as the right length, so the shape, rhythm and open-land scores decide between them. 0 = always the closest length.",
        "gen_rule_flow" => "Prefer loops with a good rhythm: a straight leading into a braking zone, no long runs of hairpins or plain corners, variety.",
        "gen_flow_weight" => "How much the rhythm of a lap counts next to how fancy its road shapes are when picking among candidate loops.",
        "gen_flow_tight_run" => "Hairpins, horseshoes and chicanes in a row beyond this many count against a loop.",
        "gen_flow_corner_run" => "Plain one-cell corners in a row beyond this many count against a loop (a staircase of corners looks stitched together).",
        "gen_join_passes" => "Extra smoothing passes applied near each place where one road shape hands over to the next, so bends are entered gradually. 0 turns it off.",
        "gen_join_reach" => "How far from each hand-over the extra smoothing reaches, in road samples of 8 px.",
        "gen_brake_zone" => "Chance that a widening of the road is placed just before a sharp bend, as a braking and overtaking zone.",
        "gen_tries" =>"How many random loops are generated per map; the one with the most interesting shapes is kept.",
        "gen_road_width" => "How wide roads are, as a share of the full width (96 px either side of the centre line). Roads still vary in width, narrow through bends and stay clear of neighbouring roads; they never grow wider than full.",
        "gen_inner_radius" => "Smallest radius the barrier on the inside of a bend may curve with (px). The road narrows through sharp bends to keep it; bigger means a narrower road in tight corners.",
        "gen_lap_length" => "Length of the road's centre line every map aims for, whatever its theme.",
        "gen_shape_chance" => "Chance (%) that a stretch of road that fits a big shape (hairpin, esses, ...) gets it instead of plain pieces.",
        "gen_zigzag_chance" => "Chance (%) that a non-tarmac map is a zigzag climb, steeper and full of hairpins.",
        "gen_zigzag_bonus" => "How much a hairpin counts when comparing candidate loops on a zigzag map (other shapes count 1 to 4).",
        "gen_sections_min" => "Fewest stretches of different road surface around the lap (1 = one surface all the way).",
        "gen_sections_max" => "Most stretches of different road surface around the lap.",
        "gen_snow_switch" => "Chance (%) per piece of road that the snow level is drawn again, so a patch is about 100/this pieces long.",
        "gen_snow_clear" => "Share (%) of snow patches that have no snow at all.",
        "gen_snow_dust" => "Share (%) of snow patches with only a dusting; the rest are fully snowy or icy.",
        "gen_hills_min" => "Fewest ordinary hills in the landscape.",
        "gen_hills_max" => "Most ordinary hills in the landscape.",
        "gen_dips_min" => "Fewest hollows in the ground.",
        "gen_dips_max" => "Most hollows in the ground.",
        "gen_lakes_green_min" => "Fewest lakes on meadow and autumn maps.",
        "gen_lakes_green_max" => "Most lakes on meadow and autumn maps.",
        "gen_lakes_snow_min" => "Fewest lakes on snow maps.",
        "gen_lakes_snow_max" => "Most lakes on snow maps.",
        "gen_lakes_dry_max" => "Most lakes on racetrack and desert maps (never fewer than none).",
        "gen_woods_min" => "Fewest round woods.",
        "gen_woods_max" => "Most round woods.",
        "gen_patches_min" => "Fewest patches of grass tufts or bushes.",
        "gen_patches_max" => "Most patches of grass tufts or bushes.",
        "gen_lone_trees" => "Chance (%) that a spot outside a wood holds a lone tree.",
        "gen_rock_tries" => "How many places are tried for loose rocks; the more tries the more rocks fit.",
        "gen_peaks" => "How many mountain-sized peak boulders are placed (room permitting).",
        "gen_clumps" => "How many boulder clumps are placed (room permitting).",
        "gen_rings" => "How many giant boulders with a ring of smaller ones are placed.",
        "gen_singles" => "How many individual medium boulders are placed.",
        "gen_puddles" => "Most puddles on the road (space permitting).",
        "gen_mud" => "Most mud patches on the road (space permitting).",
        "gen_rolling" => "Most rolling-road stretches.",
        "gen_ramps" => "Most gradual-climb road ramps (crests).",
        "gen_stones" => "Most stones lying on the road.",
        "gen_lump_starts" => "Most places a dirt lump chain may start from.",
        "gen_lump_curve_margin" => "How many lump strides of straight road must lie ahead of a mound, so it keeps clear of where a curve begins.",
        "gen_small_mounds" => "Most small mounds scattered along dirt and mud straights, on top of the usual chains.",
        "gen_small_mound_h" => "Tallest of the small scattered mounds (px); they start at a third of this.",
        "gen_rule_ramps_horizontal" => "On: road ramps only go on straights that run left or right, so they are seen from the side. Off: any straight direction.",
        "gen_rule_ramps_tarmac" => "On: road ramps may also go on paved stretches and tarmac maps. Off: loose surfaces only.",
        "gen_rule_fluid_settle" => "On: puddles and mud run downhill and collect at the bottom of dips, hollows and the valleys between mounds. Off: they stay where they were placed.",
        "gen_fluid_reach" => "How far (in road samples, 8 px each) a puddle or mud patch may slide downhill to find the lowest ground.",
        "gen_rule_roll_straight" =>"On: rolling stretches only go on straights that run left or right. Off: anywhere, corners included.",
        "gen_rule_roll_tarmac" => "On: rolling stretches may also go on paved stretches and tarmac maps. Off: loose surfaces only.",
        "gen_rule_roll_clear" => "On: a rolling stretch is only placed with free space round it. Off: it may run over puddles, mud, lumps and ramps (puddles and mud then settle in the nearest valley).",
        "gen_rule_ramps_clear" =>"On: a ramp is only placed with free space round it. Off: ramps may sit on top of puddles, mud and lumps.",
        "gen_ramp_gap" => "Least distance, in road samples (about 1 px each), between two road ramps.",
        "gen_ramp_runway" => "Plain straight road needed before and after a ramp, with nothing else on it.",
        "gen_ramp_skip" => "Chance (%) that a ramp candidate on a surface other than dirt is thrown away, so dirt gets most ramps.",
        "gen_ramp_dirt_scale" => "Size of ramps on dirt, as a percentage of the usual size. Dirt ramps are also always big-leaning.",
        "gen_ramp_climb_min" => "Shortest rising slope of a road ramp, for the smallest kicker.",
        "gen_ramp_climb_max" => "Longest rising slope of a road ramp, for the biggest one.",
        "gen_ramp_height_min" => "Height of the smallest road ramp (times Crest jump height).",
        "gen_ramp_height_max" => "Height of the biggest road ramp (times Crest jump height).",
        "gen_ramp_top_min" => "Shortest flat top between the climb and the drop.",
        "gen_ramp_top_max" => "Longest flat top between the climb and the drop.",
        "gen_ramp_drop_min" => "Shortest abrupt drop after the top of a ramp.",
        "gen_ramp_drop_max" => "Longest drop after the top of a ramp.",
        "gen_clearance" => "How far ramps and rolling stretches keep from puddles, mud patches and dirt lumps.",
        "gen_roll_mounds_min" => "Fewest rounded mounds in a rolling stretch.",
        "gen_roll_mounds_max" => "Most rounded mounds in a rolling stretch.",
        "gen_roll_amp_min" => "Lowest mound height in a rolling stretch (times Rolling height).",
        "gen_roll_amp_max" => "Highest mound height in a rolling stretch (times Rolling height).",
        "gen_roll_skip" => "Chance (%) that a rolling stretch candidate on a surface other than dirt is thrown away.",
        "gen_roll_dirt_scale" => "Height of rolling stretches on dirt, as a percentage of the usual.",
        "gen_roll_wave_min" => "Shortest distance from one rolling mound to the next, in road samples (about 1 px each; times Rolling length).",
        "gen_roll_wave_max" => "Longest distance from one rolling mound to the next, in road samples.",
        "gen_ramp_roll_gap" => "Least distance a road ramp keeps from a rolling stretch. 0 lets ramps sit on rolling road.",
        "gen_roll_margin" => "Plain road kept clear before and after a rolling stretch.",
        "gen_lump_straight" => "How straight the road must be for a lump chain or rally field to go on it: 1 is dead straight, lower lets gentle bends through.",
        "gen_lump_stride" => "How far along the road the straightness is checked: 3 was the old, strict value; lower accepts shorter straights.",
        "gen_lump_apart_dirt" => "Least distance between two lump chain starts on dirt, as a multiple of the lump spacing. 0 lets chains sit right on top of each other.",
        "gen_lump_apart_other" => "Same for mud and other loose ground.",
        "gen_lump_width_min" => "Narrowest lump: half its width across the road (px). Narrow ones leave room to drive round.",
        "gen_lump_width_max" => "Widest of the ordinary lumps: half the width across the road (px).",
        "gen_lump_full_chance" => "Chance (%) that a lump takes up the entire road width, whatever its height.",
        "gen_cluster_height" => "Height of the lumps in a cluster as a % of a normal lump, since overlapping lumps add up.",
        "gen_lump_horizontal" => "How close to horizontal across the screen the road must run for lumps: 1 is dead horizontal, 0 allows any direction.",
        "gen_mud_mound_chance" => "Chance (%) that a mud patch gets a mound just before it, so cars can jump over the mud or ride into it.",
        "gen_mud_mound_gap_min" => "Least distance from the mound's crest to the near edge of the mud (px).",
        "gen_mud_mound_gap_max" => "Greatest distance from the mound's crest to the near edge of the mud (px).",
        "gen_field_gap" => "Distance between the links of a rally field (samples). Small values pile the mounds into one another.",
        "gen_field_stagger" => "How far apart the three mounds of a rally field link sit along the road (samples). 0 stacks them.",
        "gen_cluster_chance" => "Chance (%) that a dirt lump start is a cluster: a knot of big lumps heaped together instead of a chain.",
        "gen_cluster_min" => "Fewest lumps in a cluster.",
        "gen_cluster_max" => "Most lumps in a cluster.",
        "gen_cluster_mix" => "Share (%) of the lumps in a cluster that are drawn at any size, small to big, instead of all being big.",
        "gen_lump_jitter" => "How much (%) each lump in a chain may be nudged along the road from its even spacing, so chains look irregular. 0 is evenly spaced.",
        "gen_cluster_spread" => "How far along the road (samples either side) a cluster's lumps are scattered; small packs them tighter.",
        "gen_lump_gap" => "Distance between the lumps of a chain. Also scales how far apart chain starts must be. 0 stacks the lumps of a chain on one spot.",
        "gen_lump_links_min" => "Fewest extra lumps after the first in a dirt chain.",
        "gen_lump_links_max" => "Most extra lumps after the first in a dirt chain.",
        "gen_mud_lump_skip" => "Chance (%) that a lump chain start on a mud road is thrown away, so mud gets fewer lumps than dirt.",
        "gen_field_chance" => "Chance (%) that a dirt lump chain is a rally field, with mounds across the whole road width.",
        "gen_puddle_gap" => "Least distance between two puddles.",
        "gen_wet_meadow" => "Scales the puddle and mud limits (and clear puddles on tarmac) on meadow and green racetrack maps.",
        "gen_wet_desert" => "Scales the puddle and mud limits (and clear puddles on tarmac) on desert maps: low means nearly dry.",
        "gen_wet_snow" => "Scales the puddle and mud limits on snow maps; puddles on snowy tarmac freeze.",
        "gen_wet_autumn" => "Scales the puddle and mud limits on autumn maps: high means sodden.",
        "gen_puddle_tarmac" => "Most clear puddles allowed on paved stretches and the racetrack (0 = none).",
        "gen_puddle_deep" =>"Chance (%) that a puddle is deep rather than a thin film.",
        "gen_mud_gap" => "Least distance between two mud patches.",
        "gen_mud_lump_gap" => "Least distance between a mud patch and a lump chain.",
        _ => "",
    }
}

/// Whether an on/off rule value is on.
pub fn on(v: f32) -> bool {
    v >= 0.5
}

/// Whole number from a slider value (never negative).
pub fn count(v: f32) -> usize {
    v.round().max(0.0) as usize
}

/// Random whole number between two slider values, both included (swapped if the wrong way round).
pub fn draw(lo: f32, hi: f32) -> usize {
    let (a, b) = (count(lo), count(hi));
    let (a, b) = (a.min(b), a.max(b));
    crate::gfx::rng::gen_range(a, b + 1)
}

/// Random number between two slider values (swapped if the wrong way round).
pub fn between(lo: f32, hi: f32) -> f32 {
    let (a, b) = (lo.min(hi), lo.max(hi));
    a + (b - a) * crate::gfx::rng::gen_range(0.0f32, 1.0)
}

/// True with a chance of `pct` percent.
pub fn chance(pct: f32) -> bool {
    crate::gfx::rng::gen_range(0.0f32, 100.0) < pct
}

/// How far either way from a crossing the road is guaranteed to be straight (px): the crossing
/// cell and its four neighbours are plain straights, 1.5 cells of 128 px. Half the bridge deck
/// plus an approach has to fit in this.
pub const CROSSING_STRAIGHT: f32 = 192.0;

/// Which of the four bridge figures was just moved (see [`bridge_link`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moved {
    Height,
    Length,
    Gradient,
    Deck,
}

/// Keeps the four bridge figures consistent after one of them moved, with every one inside its
/// range: height = approach length x gradient, and half the deck plus the approach fits on the
/// straight road at the crossing. Height and length keep the gradient, a change of gradient keeps
/// the height, and a longer deck shortens the approach (and so the height) when it has to.
/// Returns `(height, length, gradient, deck)`.
pub fn bridge_link(h: f32, len: f32, slope: f32, deck: f32, moved: Moved) -> (f32, f32, f32, f32) {
    let range = |name: &str| {
        let d = DEFS.iter().find(|d| d.name == name).expect("bridge value");
        (d.min, d.max)
    };
    let (hr, lr, sr, dr) = (
        range("bridge_h"),
        range("bridge_ramp"),
        range("bridge_slope"),
        range("bridge_deck"),
    );
    let c = |v: f32, (lo, hi): (f32, f32)| v.max(lo).min(hi);
    let deck = c(deck, dr);
    // The longest approach that still fits beside this deck.
    let room = (lr.0, lr.1.min(CROSSING_STRAIGHT - deck / 2.0).max(lr.0));
    let (mut h, mut len, mut slope) = (c(h, hr), c(len, lr), c(slope, sr));
    match moved {
        // Height and gradient: the approach length follows.
        Moved::Height | Moved::Gradient => len = h / slope,
        // Length: the height follows.
        Moved::Length => {
            len = c(len, room);
            h = len * slope;
        }
        // A longer deck leaves a shorter approach: keep the height and steepen the gradient.
        Moved::Deck => {
            len = c(len, room);
            slope = c(h / len, sr);
        }
    }
    // Settle on figures that all hold at once: the approach fits, the gradient is at least what
    // the smallest bridge needs over it, and the height never exceeds approach x gradient.
    let len = c(len, room);
    let slope = c(slope.max(hr.0 / len), sr);
    let h = c(h, hr).min(len * slope);
    (h, len, slope, deck)
}

/// Current values (f32 bits), initialised to the defaults.
static VALUES: LazyLock<Vec<AtomicU32>> = LazyLock::new(|| {
    DEFS.iter()
        .map(|d| AtomicU32::new(d.default.to_bits()))
        .collect()
});
/// Bumped on every change, so a UI can tell when to redraw or save.
static REVISION: AtomicU32 = AtomicU32::new(0);
/// Bumped when a value that needs a track rebuild changes.
static REBUILD_REVISION: AtomicU32 = AtomicU32::new(0);

#[inline]
fn get(i: usize) -> f32 {
    f32::from_bits(VALUES[i].load(Relaxed))
}

/// Current value of row `i` of [`DEFS`].
pub fn value(i: usize) -> f32 {
    get(i)
}

/// Sets row `i` (clamped to its range). Returns whether the value actually changed.
pub fn set(i: usize, v: f32) -> bool {
    let d = &DEFS[i];
    let v = if v.is_finite() {
        v.clamp(d.min, d.max)
    } else {
        d.default
    };
    if get(i) == v {
        return false;
    }
    VALUES[i].store(v.to_bits(), Relaxed);
    REVISION.fetch_add(1, Relaxed);
    if d.rebuild {
        REBUILD_REVISION.fetch_add(1, Relaxed);
    }
    true
}

/// Sets a value by name; false if no such value.
pub fn set_by_name(name: &str, v: f32) -> bool {
    match DEFS.iter().position(|d| d.name == name) {
        Some(i) => {
            set(i, v);
            true
        }
        None => false,
    }
}

/// Puts row `i` back to its default.
pub fn reset(i: usize) {
    set(i, DEFS[i].default);
}

/// Puts every value back to its default.
pub fn reset_all() {
    for i in 0..DEFS.len() {
        reset(i);
    }
}

/// Whether row `i` differs from its default.
pub fn changed(i: usize) -> bool {
    get(i) != DEFS[i].default
}

/// Changes whenever any value changes.
pub fn revision() -> u32 {
    REVISION.load(Relaxed)
}

/// Changes whenever a value that needs the track rebuilt changes.
pub fn rebuild_revision() -> u32 {
    REBUILD_REVISION.load(Relaxed)
}

/// `key=value` lines for every value in `values` that differs from its default.
fn overrides_for(values: &[f32]) -> String {
    let mut out = String::new();
    for (d, &v) in DEFS.iter().zip(values) {
        if v != d.default {
            out.push_str(&format!("{}={:?}\n", d.name, v));
        }
    }
    out
}

/// The changed values as `key=value` lines (the `tuning.txt` format).
pub fn overrides_text() -> String {
    overrides_for(&(0..DEFS.len()).map(get).collect::<Vec<_>>())
}

/// The changed values as rows of the `tunables!` table, ready to paste over the old rows.
pub fn rust_text() -> String {
    let mut out = String::new();
    for (i, d) in DEFS.iter().enumerate() {
        if changed(i) {
            out.push_str(&format!(
                "{}, {:?}, {:?}, {:?}, {:?}, {:?}, {};\n",
                d.name,
                d.label,
                d.group,
                get(i),
                d.min,
                d.max,
                d.rebuild
            ));
        }
    }
    out
}

/// Parses `key=value` pairs separated by newlines or commas (`#` starts a comment line).
fn parse_pairs(text: &str) -> Vec<(&str, f32)> {
    text.split(['\n', ','])
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') {
                return None;
            }
            let (k, v) = line.split_once('=')?;
            Some((k.trim(), v.trim().parse().ok()?))
        })
        .collect()
}

/// Applies `key=value` pairs; returns the keys that matched no value.
pub fn apply_text(text: &str) -> Vec<String> {
    let mut unknown = Vec::new();
    for (k, v) in parse_pairs(text) {
        if !set_by_name(k, v) {
            unknown.push(k.to_string());
        }
    }
    unknown
}

/// Loads `tuning.txt` (if any) and then `MICROTOYS_TUNE`. Call once at start-up.
pub fn init() {
    let mut unknown = Vec::new();
    if let Ok(text) = std::fs::read_to_string(FILE) {
        unknown.extend(apply_text(&text));
    }
    if let Ok(text) = std::env::var("MICROTOYS_TUNE") {
        unknown.extend(apply_text(&text));
    }
    for k in unknown {
        eprintln!("tuning: unknown value '{k}' ignored");
    }
    if std::env::var("MICROTOYS_TUNE_DUMP").is_ok() {
        let text = overrides_text();
        eprintln!(
            "tuning: {}",
            if text.is_empty() {
                "all defaults".into()
            } else {
                text
            }
        );
    }
}

/// Saves the changed values to `tuning.txt` (written via a tmp file + rename; removes the file
/// when everything is at its default).
pub fn save() -> std::io::Result<()> {
    let text = overrides_text();
    if text.is_empty() {
        return match std::fs::remove_file(FILE) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let tmp = format!("{FILE}.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_inside_their_ranges() {
        for d in DEFS {
            assert!(d.min < d.max, "{}: empty range", d.name);
            assert!(
                (d.min..=d.max).contains(&d.default),
                "{}: default {} outside {}..{}",
                d.name,
                d.default,
                d.min,
                d.max
            );
        }
    }

    #[test]
    fn every_value_has_help() {
        for d in DEFS {
            assert!(!help(d.name).is_empty(), "{} has no help text", d.name);
        }
    }

    #[test]
    fn bridge_figures_stay_consistent_and_in_range() {
        let range = |name: &str| {
            let d = DEFS.iter().find(|d| d.name == name).unwrap();
            (d.min, d.max)
        };
        let (hr, lr, sr, dr) = (
            range("bridge_h"),
            range("bridge_ramp"),
            range("bridge_slope"),
            range("bridge_deck"),
        );
        let inside = |v: f32, (lo, hi): (f32, f32)| v >= lo - 1e-3 && v <= hi + 1e-3;
        for moved in [Moved::Height, Moved::Length, Moved::Gradient, Moved::Deck] {
            for h in [5.0f32, 20.0, 30.0, 60.0, 90.0] {
                for len in [10.0f32, 60.0, 124.0, 300.0] {
                    for slope in [0.05f32, 0.2, 0.242, 0.5] {
                        for deck in [100.0f32, 136.0, 220.0, 400.0] {
                            let (h2, l2, s2, d2) = bridge_link(h, len, slope, deck, moved);
                            let tag = format!("{moved:?} {h} {len} {slope} {deck}");
                            assert!(
                                inside(h2, hr)
                                    && inside(l2, lr)
                                    && inside(s2, sr)
                                    && inside(d2, dr),
                                "{tag}"
                            );
                            // Never a steeper approach than the gradient allows...
                            assert!(h2 <= l2 * s2 + 1e-2, "{tag}: {h2} > {l2} x {s2}");
                            // ...and deck plus approach stay on the straight road.
                            assert!(
                                d2 / 2.0 + l2 <= CROSSING_STRAIGHT + 1e-2,
                                "{tag}: deck {d2} approach {l2}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn moving_one_bridge_figure_moves_the_others_to_match() {
        let (h, l, _, _) = bridge_link(20.0, 124.0, 0.242, 136.0, Moved::Height);
        assert!((h - 20.0).abs() < 0.01 && (l - 20.0 / 0.242).abs() < 0.01);
        let (h, l, _, _) = bridge_link(30.0, 100.0, 0.242, 136.0, Moved::Length);
        assert!((l - 100.0).abs() < 0.01 && (h - 24.2).abs() < 0.01);
        let (h, l, s, _) = bridge_link(30.0, 124.0, 0.3, 136.0, Moved::Gradient);
        assert!((s - 0.3).abs() < 1e-4 && (l - 100.0).abs() < 0.01 && (h - 30.0).abs() < 0.01);
        // A longer deck leaves less room, so the approach shrinks and the gradient steepens.
        let (h, l, _, d) = bridge_link(30.0, 124.0, 0.242, 200.0, Moved::Deck);
        assert!((d - 200.0).abs() < 0.01 && (l - 92.0).abs() < 0.01 && (h - 30.0).abs() < 0.01);
    }

    #[test]
    fn the_bridge_is_never_too_small() {
        for moved in [Moved::Height, Moved::Length, Moved::Gradient, Moved::Deck] {
            for h in [0.0f32, 5.0, 30.0, 90.0] {
                for len in [0.0f32, 30.0, 124.0, 300.0] {
                    for slope in [0.0f32, 0.17, 0.242, 0.9] {
                        for deck in [0.0f32, 136.0, 284.0, 500.0] {
                            let (h2, l2, _, _) = bridge_link(h, len, slope, deck, moved);
                            assert!(
                                h2 >= BRIDGE_MIN_H - 1e-3,
                                "{moved:?} {h} {len} {slope} {deck}: height {h2}"
                            );
                            assert!(l2 >= BRIDGE_MIN_APPROACH - 1e-3, "{moved:?}: approach {l2}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn names_are_unique() {
        for (i, a) in DEFS.iter().enumerate() {
            assert!(
                DEFS[i + 1..].iter().all(|b| b.name != a.name),
                "duplicate {}",
                a.name
            );
        }
    }

    #[test]
    fn pairs_parse_from_lines_and_commas() {
        let p = parse_pairs("# note\nramp_h=32.5, air_g = 500\nbad\nx=y");
        assert_eq!(p, vec![("ramp_h", 32.5), ("air_g", 500.0)]);
    }

    #[test]
    fn only_changed_values_are_written() {
        let mut v: Vec<f32> = DEFS.iter().map(|d| d.default).collect();
        assert_eq!(overrides_for(&v), "");
        v[2] = 30.0;
        assert_eq!(overrides_for(&v), format!("{}=30.0\n", DEFS[2].name));
    }
}
