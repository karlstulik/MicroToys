//! Sliding window of an infinite eastbound straight for `cargo tune -- <feature>`.

use super::*;
use crate::gfx::rng as rand;
use crate::track::spec::{
    BERMS, BRIDGES, BUMPS, FIELDS, ICE, JUMPS, KERBS, LUMP_CHAINS, MUD, PUDDLES, RAMPS, ROLLING,
    RUNOFFS, STONES,
};

use crate::bench::{hash01, BENCH_LANE_Y, BENCH_X0};

/// Open straight covering `[x0, x_end]` (a camera-sized window, not a circuit).
pub(super) fn layout(
    feature: usize,
    x0: f32,
    x_end: f32,
    seed: u64,
    surfaces: &[Surface],
) -> Layout {
    let line = vec![
        vec2(x0, BENCH_LANE_Y),
        vec2(x_end.max(x0 + STEP), BENCH_LANE_Y),
    ];
    let mut part = Part::new(vec![(0, 3)], line, true);
    part.surface = surfaces.first().copied().unwrap_or(Surface::Dirt);
    let land = Land::bench_flat();
    let mut road = build_bench_straight(x0, x_end, BENCH_LANE_Y, surfaces);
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
pub(super) fn build_bench_straight(x0: f32, x1: f32, y: f32, surfaces: &[Surface]) -> Road {
    let len = (x1 - x0).max(STEP * 2.0);
    let n = ((len / STEP).ceil() as usize).max(2) + 1;
    let pos: Vec<Vec2> = (0..n)
        .map(|k| vec2(x0 + len * k as f32 / (n - 1) as f32, y))
        .collect();
    let nrm = vec![vec2(0.0, -1.0); n];
    let h = vec![0.0; n];
    let surface: Vec<Surface> = pos
        .iter()
        .map(|p| crate::bench::surface_at(p.x, surfaces))
        .collect();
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
        berm: zf(0.0),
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
        open_edge: vec![[false; 2]; n],
        pit_side: zf(0.0),
        cross: None,
        cross_near: vec![],
        pit_out: zf(0.0),
        pit_wall: zb(),
    }
}

/// Place features from a world-x slot so the same place always grows the same puddle, even as
/// the window slides. Slot, size and side all vary; nothing sits on a fixed beat.
fn stamp_features(road: &mut Road, feature: usize, x0: f32, x_end: f32, seed: u64) {
    road.puddles.clear();
    road.mud.clear();
    road.lumps.clear();
    road.stones.clear();
    if x_end <= x0 + STEP {
        return;
    }
    let span = match feature {
        PUDDLES | ICE => 118.0,
        MUD => 300.0,
        STONES => 54.0,
        FIELDS => 220.0,
        LUMP_CHAINS => 148.0,
        _ => return,
    };
    let reach = match feature {
        PUDDLES | ICE => 18.0,
        MUD => 12.0,
        STONES => 30.0,
        _ => 20.0,
    };
    let margin = 80.0;
    let i0 = ((x0 - margin - BENCH_X0) / span).floor() as i32 - 1;
    let i1 = ((x_end + margin - BENCH_X0) / span).ceil() as i32 + 1;
    for i in i0..=i1 {
        let gate = hash01(i, feature as u32);
        let count = match feature {
            STONES => {
                if gate < 0.2 {
                    0
                } else if gate < 0.58 {
                    1
                } else if gate < 0.86 {
                    2
                } else {
                    3
                }
            }
            FIELDS => {
                if gate < 0.15 {
                    2
                } else {
                    3
                }
            }
            LUMP_CHAINS => {
                if gate < 0.16 {
                    0
                } else if gate < 0.68 {
                    1
                } else {
                    2
                }
            }
            _ => usize::from(gate > 0.14),
        };
        if count == 0 {
            continue;
        }
        let x = BENCH_X0 + (i as f32 + 0.16 + 0.68 * hash01(i, 90 + feature as u32)) * span;
        if x < x0 - margin || x > x_end + margin {
            continue;
        }
        rand::srand(seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9) ^ feature as u64));
        let scale = if feature == FIELDS { 0.72 } else { 1.0 };
        for k in 0..count {
            let along = if count == 1 {
                0.0
            } else {
                (k as f32 - (count - 1) as f32 * 0.5) * rand::gen_range(26.0f32, 48.0)
            };
            let side = rand::gen_range(-reach, reach);
            let centre = vec2(x + along, BENCH_LANE_Y + side);
            let ang = rand::gen_range(-0.55f32, 0.55);
            let dir = vec2(ang.cos(), ang.sin());
            match feature {
                PUDDLES => road.puddles.push(puddle_at(centre, dir)),
                ICE => road.puddles.push(ice_at(centre, dir)),
                // Same patches as on a circuit: lying along the road, offset across it there.
                MUD => road.mud.push(road::mud_patch(
                    vec2(centre.x, BENCH_LANE_Y),
                    vec2(0.0, -1.0),
                    ROAD_HALF,
                    0.0,
                )),
                STONES => road.stones.push(stone_at(centre)),
                LUMP_CHAINS | FIELDS => road.lumps.push(lump_at(centre, dir, scale)),
                _ => {}
            }
        }
    }
}

fn ice_at(c: Vec2, dir: Vec2) -> Puddle {
    let mut u = puddle_at(c, dir);
    u.kind = Liquid::Ice;
    u
}

fn puddle_at(c: Vec2, dir: Vec2) -> Puddle {
    let size = crate::tuning::puddle_size();
    let ry = (rand::gen_range(8.0f32, 26.0) * size).clamp(6.0, ROAD_HALF * 0.72);
    let shallow = rand::gen_range(0.0f32, 1.0) < 0.62;
    let depth = (if shallow {
        rand::gen_range(0.04f32, 0.22)
    } else {
        rand::gen_range(0.3f32, 1.0)
    }) * crate::tuning::puddle_depth();
    let kind = if rand::gen_range(0, 5) == 0 {
        Liquid::Dirty
    } else {
        Liquid::Clear
    };
    Puddle {
        c,
        dir,
        rx: rand::gen_range(14.0, 48.0) * size,
        ry,
        z: 0.0,
        hump: 0.0,
        waves: 0.0,
        firm: 0.0,
        kind,
        depth,
    }
}

fn stone_at(c: Vec2) -> Stone {
    let unit = 1.6 + 16.0 * rand::gen_range(0.0f32, 1.0).powi(3);
    Stone {
        c,
        r: unit * crate::tuning::stone_size(),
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
        BUMPS => shape_bumps(road),
        KERBS => shape_kerbs(road),
        BERMS => shape_berms(road),
        RUNOFFS => shape_runoff(road),
        _ => {}
    }
}

fn slot_of(x: f32, cell: f32) -> (i32, f32) {
    let t = (x - BENCH_X0) / cell;
    (t.floor() as i32, t.rem_euclid(1.0) * cell)
}

/// Smooth noise locked to world x, so the strip does not ripple as the window moves.
fn noise_at(x: f32, freq: f32, salt: u32) -> f32 {
    let t = (x - BENCH_X0) * freq;
    let i = t.div_euclid(1.0) as i32;
    let f = t.rem_euclid(1.0);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash01(i, salt) * 2.0 - 1.0;
    let b = hash01(i + 1, salt) * 2.0 - 1.0;
    a + (b - a) * s
}

fn shape_bumps(road: &mut Road) {
    let amp = 2.8 * crate::tuning::bump_height();
    for i in 0..road.n() {
        if road.surface[i].is_paved() {
            continue;
        }
        let x = road.pos[i].x;
        let w =
            noise_at(x, 0.035, 1) * 0.5 + noise_at(x, 0.08, 2) * 0.32 + noise_at(x, 0.16, 3) * 0.18;
        road.h[i] += amp * w;
    }
}

fn shape_kerbs(road: &mut Road) {
    if crate::tuning::kerb_height() <= 0.0 {
        return;
    }
    let cell = 190.0;
    for i in 0..road.n() {
        if road.surface[i] == Surface::Asphalt {
            continue;
        }
        let (slot, local) = slot_of(road.pos[i].x, cell);
        let pick = hash01(slot, 5151);
        let side = if pick < 0.3 {
            0.0
        } else if pick < 0.65 {
            1.0
        } else {
            -1.0
        };
        if side == 0.0 {
            continue;
        }
        let span = cell * (0.5 + 0.38 * hash01(slot, 5152));
        let edge = 26.0;
        let window = if local >= span {
            0.0
        } else if local < edge {
            local / edge
        } else if local > span - edge {
            (span - local) / edge
        } else {
            1.0
        };
        let strength = 0.5 + 0.5 * hash01(slot, 5153);
        let s = window * window * (3.0 - 2.0 * window);
        road.kerb[i] = side * strength * s;
    }
}

/// Berms along the strip, alternating sides at random: the straight has no outside of a bend,
/// so this is just for seeing the bank and feeling a slide caught by it.
fn shape_berms(road: &mut Road) {
    let fade = crate::tuning::berm_fade();
    // Longer fades make longer berms, spaced further apart.
    let cell = 240.0 + 2.0 * fade;
    for i in 0..road.n() {
        let (slot, local) = slot_of(road.pos[i].x, cell);
        let pick = hash01(slot, 6161);
        let side = if pick < 0.25 {
            0.0
        } else if pick < 0.62 {
            1.0
        } else {
            -1.0
        };
        if side == 0.0 {
            continue;
        }
        let span = 2.0 * fade + 40.0 + 150.0 * hash01(slot, 6162);
        let edge = fade;
        let window = if local >= span {
            0.0
        } else if local < edge {
            local / edge
        } else if local > span - edge {
            (span - local) / edge
        } else {
            1.0
        };
        road.berm[i] = side * window * window * (3.0 - 2.0 * window);
    }
}

fn shape_runoff(road: &mut Road) {
    let extra = 0.28 * crate::tuning::runoff_width();
    let cell = 260.0;
    for i in 0..road.n() {
        let (slot, local) = slot_of(road.pos[i].x, cell);
        if hash01(slot, 4242) < 0.38 {
            continue;
        }
        let span = cell * (0.42 + 0.4 * hash01(slot, 4243));
        let edge = 32.0;
        let window = if local >= span {
            0.0
        } else if local < edge {
            local / edge
        } else if local > span - edge {
            (span - local) / edge
        } else {
            1.0
        };
        let amp = 0.45 + 0.7 * hash01(slot, 4244);
        let s = window * window * (3.0 - 2.0 * window);
        road.hw[i] = ROAD_HALF * (1.0 + extra * amp * s);
    }
}

fn shape_rolling(road: &mut Road) {
    let len = (18.0 * crate::tuning::rolling_length()).max(4.0) * STEP;
    let amp = 10.0 * crate::tuning::rolling_height();
    for i in 0..road.n() {
        let x = road.pos[i].x;
        let n = noise_at(x, 1.0 / len, 8) * 0.65 + noise_at(x, 2.2 / len, 9) * 0.35;
        road.h[i] = amp * (0.55 + 0.45 * n).clamp(0.0, 1.0);
        road.rolling[i] = true;
    }
}

fn shape_crests(road: &mut Road) {
    let hill = 22.0 * crate::tuning::crest_height();
    let up0 = 18.0 * STEP;
    let top0 = 12.0 * STEP;
    let down0 = 8.0 * STEP;
    let cell = up0 + top0 + down0 + 160.0;
    for i in 0..road.n() {
        let (slot, local) = slot_of(road.pos[i].x, cell);
        let widen = 0.72 + 0.5 * hash01(slot, 21);
        let up = up0 * widen;
        let top = top0 * (0.55 + 0.9 * hash01(slot, 22));
        let down = down0 * (0.7 + 0.6 * hash01(slot, 25));
        let span = up + top + down;
        let spare = (cell - span).max(0.0);
        let phase = local - spare * (0.2 + 0.6 * hash01(slot, 23));
        if phase < 0.0 || phase > span {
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
        road.h[i] = hill * (0.6 + 0.4 * hash01(slot, 24)) * rise;
        road.crest[i] = phase <= up;
    }
}

fn shape_jumps(road: &mut Road) {
    let gap0 = ROAD_HALF + 4.0;
    let ramp0 = crate::tuning::ramp_len()
        .max(crate::tuning::ramp_h() / 0.24)
        .min(360.0);
    let height0 = crate::tuning::ramp_h();
    let cell = (gap0 + ramp0) * 2.0 + 180.0;
    for i in 0..road.n() {
        let (slot, local) = slot_of(road.pos[i].x, cell);
        let gap = gap0 * (0.82 + 0.3 * hash01(slot, 31));
        let ramp = ramp0 * (0.8 + 0.2 * hash01(slot, 32));
        let height = height0 * (0.84 + 0.16 * hash01(slot, 33));
        let half = gap + ramp;
        let spare = (cell * 0.5 - half).max(0.0);
        let centre = cell * 0.5 + (hash01(slot, 34) - 0.5) * 2.0 * spare * 0.8;
        let ax = (local - centre).abs();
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
    let deck0 = (crate::tuning::bridge_deck() * 0.5).clamp(40.0, 180.0);
    let approach0 = crate::tuning::bridge_ramp().clamp(40.0, 220.0);
    let height = crate::tuning::bridge_h();
    let cell = (deck0 + approach0) * 2.2 + 120.0;
    road.bridge = true;
    for i in 0..road.n() {
        let (slot, local) = slot_of(road.pos[i].x, cell);
        let deck = deck0 * (0.78 + 0.4 * hash01(slot, 41));
        let mut approach = approach0 * (0.75 + 0.4 * hash01(slot, 42));
        let room = cell * 0.5 - deck - 12.0;
        approach = approach.min(room.max(24.0));
        let spare = (cell * 0.5 - deck - approach).max(0.0);
        let centre = cell * 0.5 + (hash01(slot, 43) - 0.5) * 2.0 * spare * 0.8;
        let ax = (local - centre).abs();
        if ax < deck {
            road.h[i] = height;
            road.lift[i] = height;
            road.span[i] = height;
        } else if ax < deck + approach {
            let u = (1.0 - (ax - deck) / approach).clamp(0.0, 1.0);
            let t = u;
            let s = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
            road.h[i] = height * s;
            road.lift[i] = road.h[i];
        }
    }
    if let Some(i) = deck_sample(road) {
        road.cross = Some(road.pos[i]);
    }
}

/// Deck sample nearest the middle of this window, so the bridge shadow lands on the road under it.
fn deck_sample(road: &Road) -> Option<usize> {
    let mid = (road.pos.first()?.x + road.pos.last()?.x) * 0.5;
    (0..road.n())
        .filter(|&i| road.span[i] > 0.0)
        .min_by(|&a, &b| {
            (road.pos[a].x - mid)
                .abs()
                .total_cmp(&(road.pos[b].x - mid).abs())
        })
}

fn lump_at(c: Vec2, dir: Vec2, scale: f32) -> Lump {
    let mut r = rand::gen_range(0.15f32, 1.0);
    if rand::gen_range(0.0f32, 1.0) < 0.16 {
        r = 0.85 + 0.15 * rand::gen_range(0.0f32, 1.0);
    }
    let h = crate::tuning::mound_h_max() * r * scale;
    Lump {
        c,
        dir,
        len: h / rand::gen_range(0.24f32, 0.38),
        hw: (12.0 + 34.0 * r) * rand::gen_range(0.85f32, 1.15),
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
        layout(feature, 0.0, 900.0, 1, &[])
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

    #[test]
    fn jump_and_bridge_keep_a_road_through() {
        let jump = layout(JUMPS, 0.0, 900.0, 1, &[]).road;
        assert!(jump.gap.iter().any(|g| *g));
        let bridge = layout(BRIDGES, 0.0, 900.0, 1, &[]).road;
        assert!(bridge.span.iter().any(|s| *s > 0.0));
        assert!(bridge.cross.is_some());
    }

    #[test]
    fn mixture_reaches_the_samples() {
        let road = layout(
            PUDDLES,
            0.0,
            900.0,
            1,
            &[Surface::Dirt, Surface::Sand, Surface::Ice],
        )
        .road;
        assert!(road.surface.contains(&Surface::Dirt));
        assert!(road.surface.contains(&Surface::Sand));
        assert!(road.surface.contains(&Surface::Ice));
    }

    #[test]
    fn puddles_are_not_on_a_grid() {
        let road = layout(PUDDLES, 0.0, 1600.0, 3, &[]).road;
        let mut xs: Vec<f32> = road.puddles.iter().map(|p| p.c.x).collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        assert!(xs.len() >= 4, "{}", xs.len());
        let gaps: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
        let min = gaps.iter().copied().fold(f32::MAX, f32::min);
        let max = gaps.iter().copied().fold(0.0f32, f32::max);
        assert!(max - min > 25.0, "{gaps:?}");
        let y0 = road.puddles[0].c.y;
        assert!(road.puddles.iter().any(|p| (p.c.y - y0).abs() > 8.0));
    }
}
