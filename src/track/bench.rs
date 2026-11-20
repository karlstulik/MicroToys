//! Sliding window of an infinite eastbound straight for `cargo tune -- <feature>`.

use super::*;
use crate::gfx::rng as rand;
use crate::track::spec::{self, BRIDGES, JUMPS, LUMP_CHAINS, MUD, PUDDLES, RAMPS, ROLLING, STONES};

use crate::bench::{BENCH_LANE_Y, BENCH_X0};

/// Open straight covering `[x0, x_end]` (a camera-sized window, not a circuit).
pub(super) fn layout(feature: usize, x0: f32, x_end: f32, seed: u64) -> Layout {
    let line = vec![
        vec2(x0, BENCH_LANE_Y),
        vec2(x_end.max(x0 + STEP), BENCH_LANE_Y),
    ];
    let mut part = Part::new(vec![(0, 3)], line, true);
    part.surface = Surface::Dirt;
    let land = Land::bench_flat();
    let mut road = build_bench_straight(x0, x_end, BENCH_LANE_Y);
    stamp_features(&mut road, feature, x0, x_end, seed);
    shape_road(&mut road, feature);

    let mut owner = vec![vec![None; COLS]; ROWS];
    owner[3][0] = Some(0);

    Layout {
        theme: 0,
        parts: vec![part],
        owner,
        pit_cells: vec![vec![false; COLS]; ROWS],
        land,
        road,
        counts: vec![0; layout::PATTERNS.len() + 2],
    }
}

/// Flat open straight at constant height (not a closed circuit).
pub(super) fn build_bench_straight(x0: f32, x1: f32, y: f32) -> Road {
    let len = (x1 - x0).max(STEP * 2.0);
    let n = ((len / STEP).ceil() as usize).max(2) + 1;
    let pos: Vec<Vec2> = (0..n)
        .map(|k| vec2(x0 + len * k as f32 / (n - 1) as f32, y))
        .collect();
    let nrm = vec![vec2(0.0, -1.0); n];
    let h = vec![0.0; n];
    let surface = vec![Surface::Dirt; n];
    let hw = vec![ROAD_HALF; n];
    let zf = |v: f32| vec![v; n];
    let zb = || vec![false; n];
    let buckets = Buckets::new_open(&pos);
    Road {
        open: true,
        pos,
        nrm,
        h,
        part: vec![0; n],
        local: (0..n).map(|k| k as f32 * STEP).collect(),
        surface,
        buckets,
        hw,
        kerb: zf(0.0),
        puddles: vec![],
        mud: vec![],
        lumps: vec![],
        stones: vec![],
        lift: zf(0.0),
        crest: zb(),
        rolling: zb(),
        gap: zb(),
        span: zf(0.0),
        bridge: false,
        no_wall: zb(),
        pit_side: zf(0.0),
        cross: None,
        cross_near: vec![],
        pit_out: zf(0.0),
        pit_wall: zb(),
    }
}

/// Place features from world-x slot index so the same x always gets the same puddle, even as
/// the sliding window moves.
fn stamp_features(road: &mut Road, feature: usize, x0: f32, x_end: f32, seed: u64) {
    road.puddles.clear();
    road.mud.clear();
    road.lumps.clear();
    road.stones.clear();
    if x_end <= x0 + STEP {
        return;
    }
    let tangent = vec2(1.0, 0.0);
    let nrm = vec2(0.0, 1.0);
    let spacing = match feature {
        PUDDLES => 72.0,
        MUD => 90.0,
        STONES => 64.0,
        LUMP_CHAINS => 110.0,
        _ => 80.0,
    };
    let i0 = ((x0 - BENCH_X0) / spacing).floor() as i32 - 1;
    let i1 = ((x_end - BENCH_X0) / spacing).ceil() as i32 + 1;
    for i in i0..=i1 {
        let x = BENCH_X0 + i as f32 * spacing;
        if x < x0 || x > x_end {
            continue;
        }
        rand::srand(seed.wrapping_add(i as u64));
        let jitter = rand::gen_range(-5.0f32, 5.0);
        let centre = vec2(x, BENCH_LANE_Y) + nrm * jitter;
        match feature {
            PUDDLES => road.puddles.push(puddle_at(centre, tangent)),
            MUD => road.mud.push(mud_patch_at(centre, tangent)),
            STONES => road.stones.push(stone_at(centre, tangent)),
            LUMP_CHAINS | spec::FIELDS => road.lumps.push(lump_at(centre, tangent)),
            _ => {}
        }
    }
}

fn puddle_at(c: Vec2, dir: Vec2) -> Puddle {
    let ry = rand::gen_range(14.0f32, 18.0) * crate::tuning::puddle_size();
    Puddle {
        c,
        dir,
        rx: rand::gen_range(22.0, 30.0) * crate::tuning::puddle_size(),
        ry,
        z: 0.0,
        hump: 0.0,
        waves: 0.0,
        firm: 0.0,
        kind: Liquid::Clear,
        depth: (0.4 + 0.5 * rand::gen_range(0.0f32, 1.0)) * crate::tuning::puddle_depth(),
    }
}

fn mud_patch_at(c: Vec2, dir: Vec2) -> Puddle {
    let ry = rand::gen_range(20.0f32, 28.0) * crate::tuning::mud_size();
    Puddle {
        c,
        dir,
        rx: rand::gen_range(36.0, 48.0) * crate::tuning::mud_size(),
        ry,
        z: 0.0,
        hump: rand::gen_range(0.35f32, 0.75) * crate::tuning::mud_hump(),
        waves: 0.0,
        firm: 0.2,
        kind: Liquid::Mud,
        depth: 0.85,
    }
}

fn stone_at(c: Vec2, _dir: Vec2) -> Stone {
    let s = rand::gen_range(0.8f32, 1.2) * crate::tuning::stone_size();
    Stone {
        c,
        r: rand::gen_range(8.0, 14.0) * s,
        seed: rand::gen_range(0, 10_000),
        cap: f32::INFINITY,
    }
}

/// Write the feature's tuned profile into the road height so a slider move shows up on the strip.
fn shape_road(road: &mut Road, feature: usize) {
    match feature {
        ROLLING => shape_rolling(road),
        RAMPS => shape_crests(road),
        JUMPS => shape_jumps(road),
        BRIDGES => shape_bridges(road),
        _ => {}
    }
}

fn shape_rolling(road: &mut Road) {
    let len = (18.0 * crate::tuning::rolling_length()).max(4.0) * STEP;
    let amp = 10.0 * crate::tuning::rolling_height();
    for i in 0..road.n() {
        let t = (road.pos[i].x - BENCH_X0) / len;
        let mound = 0.5 - 0.5 * (std::f32::consts::TAU * t).cos();
        road.h[i] = amp * mound;
        road.rolling[i] = true;
    }
}

fn shape_crests(road: &mut Road) {
    let hill = 22.0 * crate::tuning::crest_height();
    let up = 18.0 * STEP;
    let top = 12.0 * STEP;
    let down = 8.0 * STEP;
    let span = up + top + down;
    let period = span + 96.0;
    for i in 0..road.n() {
        let phase = (road.pos[i].x - BENCH_X0).rem_euclid(period);
        if phase > span {
            continue;
        }
        let rise = if phase <= up {
            let u = phase / up;
            u * u * (3.0 - 2.0 * u)
        } else if phase <= up + top {
            1.0
        } else {
            let d = (phase - up - top) / down;
            1.0 - d * d * (3.0 - 2.0 * d)
        };
        road.h[i] = hill * rise;
        road.crest[i] = phase <= up;
    }
}

fn shape_jumps(road: &mut Road) {
    let gap = ROAD_HALF + 4.0;
    let ramp = crate::tuning::ramp_len()
        .max(crate::tuning::ramp_h() / 0.24)
        .min(360.0);
    let height = crate::tuning::ramp_h();
    let period = (gap + ramp) * 2.0 + 64.0;
    let centre = period * 0.5;
    for i in 0..road.n() {
        let phase = (road.pos[i].x - BENCH_X0).rem_euclid(period);
        let ax = (phase - centre).abs();
        if ax < gap {
            road.gap[i] = true;
            road.no_wall[i] = true;
            road.h[i] = 0.0;
        } else if ax < gap + ramp {
            let u = (1.0 - (ax - gap) / ramp).clamp(0.0, 1.0);
            let lift = height * u * u * (1.5 - 0.5 * u);
            road.lift[i] = lift;
            road.h[i] = lift;
        }
    }
}

fn shape_bridges(road: &mut Road) {
    let deck = (crate::tuning::bridge_deck() * 0.5).clamp(40.0, 180.0);
    let approach = crate::tuning::bridge_ramp().clamp(40.0, 220.0);
    let height = crate::tuning::bridge_h();
    let period = (deck + approach) * 2.0 + 80.0;
    let centre = period * 0.5;
    road.bridge = true;
    for i in 0..road.n() {
        let phase = (road.pos[i].x - BENCH_X0).rem_euclid(period);
        let ax = (phase - centre).abs();
        if ax < deck {
            road.h[i] = height;
            road.lift[i] = height;
            road.span[i] = height;
        } else if ax < deck + approach {
            let u = (1.0 - (ax - deck) / approach).clamp(0.0, 1.0);
            let s = {
                let t = u;
                t * t * t * (t * (6.0 * t - 15.0) + 10.0)
            };
            road.h[i] = height * s;
            road.lift[i] = road.h[i];
        }
    }
}

fn lump_at(c: Vec2, dir: Vec2) -> Lump {
    let h = crate::tuning::mound_h_max() * rand::gen_range(0.65f32, 1.0);
    Lump {
        c,
        dir,
        len: h / 0.3,
        hw: rand::gen_range(20.0, 28.0),
        h,
    }
}

impl Land {
    pub(super) fn bench_flat() -> Self {
        Land {
            phases: (0.0, 0.0, 0.0),
            scale: 0.04,
            tilt: 0.0,
            hills: vec![],
            dips: vec![],
            lakes: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(feature: usize) -> f32 {
        layout(feature, 0.0, 900.0, 1)
            .road
            .h
            .iter()
            .copied()
            .fold(0.0, f32::max)
    }

    #[test]
    fn slider_changes_the_strip() {
        let ramp = crate::tuning::ramp_h();
        let crest = crate::tuning::crest_height();
        crate::tuning::set_by_name("ramp_h", 20.0);
        let low_jump = peak(JUMPS);
        crate::tuning::set_by_name("ramp_h", 70.0);
        let high_jump = peak(JUMPS);
        crate::tuning::set_by_name("crest_height", 0.4);
        let low_crest = peak(RAMPS);
        crate::tuning::set_by_name("crest_height", 2.2);
        let high_crest = peak(RAMPS);
        crate::tuning::set_by_name("ramp_h", ramp);
        crate::tuning::set_by_name("crest_height", crest);
        assert!(high_jump > low_jump + 20.0, "{high_jump} vs {low_jump}");
        assert!(high_crest > low_crest + 10.0, "{high_crest} vs {low_crest}");
    }
}
