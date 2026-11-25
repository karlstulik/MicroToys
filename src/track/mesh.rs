//! Building the road and terrain meshes, and small polygon helpers.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// When set, UVs map world pixels into one picture instead of the land map.
static BAKE_ON: AtomicBool = AtomicBool::new(false);
static BAKE_X0: AtomicU32 = AtomicU32::new(0);
static BAKE_Y0: AtomicU32 = AtomicU32::new(0);
static BAKE_W: AtomicU32 = AtomicU32::new(1);
static BAKE_H: AtomicU32 = AtomicU32::new(1);

/// Draw with UVs that cover the rectangle `origin` + `size` (the bench's painted map).
#[cfg_attr(not(feature = "bench"), allow(dead_code))]
pub(super) fn with_baked_uv<T>(origin: Vec2, size: Vec2, f: impl FnOnce() -> T) -> T {
    BAKE_ON.store(true, Ordering::Relaxed);
    BAKE_X0.store(origin.x.to_bits(), Ordering::Relaxed);
    BAKE_Y0.store(origin.y.to_bits(), Ordering::Relaxed);
    BAKE_W.store(size.x.to_bits(), Ordering::Relaxed);
    BAKE_H.store(size.y.to_bits(), Ordering::Relaxed);
    let out = f();
    BAKE_ON.store(false, Ordering::Relaxed);
    out
}

/// Depth of a world point for the depth buffer: points further down the map (towards the
/// camera) and higher up are nearer. The ratio matches the view's tilt, so every pixel ends up
/// showing whatever is truly in front.
pub fn depth_z(p: Vec2, h: f32) -> f32 {
    ((p.y + 1.1 * h) - SCREEN_H * 0.55) / (SCREEN_H * 1.1)
}

/// Add a world point to a mesh. The mesh is in screen space: x right, y up (so screen y is negated)
/// and z is the depth used by the depth buffer.
pub(super) fn vertex(m: &mut GMesh, v: Vec3, col: Color) -> u32 {
    vertex_uv(m, v, vec2(v.x, v.y), col)
}

/// `vertex`, textured as the ground at `from` is.
fn vertex_uv(m: &mut GMesh, v: Vec3, from: Vec2, col: Color) -> u32 {
    let s = project3(vec2(v.x, v.y), v.z);
    let uv = if BAKE_ON.load(Ordering::Relaxed) {
        let x0 = f32::from_bits(BAKE_X0.load(Ordering::Relaxed));
        let y0 = f32::from_bits(BAKE_Y0.load(Ordering::Relaxed));
        let w = f32::from_bits(BAKE_W.load(Ordering::Relaxed)).max(1.0);
        let h = f32::from_bits(BAKE_H.load(Ordering::Relaxed)).max(1.0);
        [
            ((from.x - x0) / w).clamp(0.0, 0.999),
            ((from.y - y0) / h).clamp(0.0, 0.999),
        ]
    } else {
        [
            (from.x - LAND_ORIGIN.x) / LAND_W as f32,
            (from.y - LAND_ORIGIN.y) / LAND_H as f32,
        ]
    };
    m.push([s.x, -s.y, depth_z(vec2(v.x, v.y), v.z)], uv, col)
}

/// Collects polygons into one big mesh so the whole track draws in a handful of calls.
pub(super) struct Builder {
    pub(super) mesh: GMesh,
}

impl Builder {
    pub(super) fn new() -> Self {
        Builder {
            mesh: GMesh::default(),
        }
    }

    /// `poly`, with each corner textured as the ground at the matching point of `from` is.
    fn poly_from(&mut self, v: &[Vec3], from: &[Vec2], col: Color) {
        let first = self.mesh.pos.len() as u32;
        for (&p, &t) in v.iter().zip(from) {
            vertex_uv(&mut self.mesh, p, t, col);
        }
        self.mesh.fan_from(first);
    }

    /// A flat polygon (3 or 4 corners, in order round the edge), all one colour.
    pub(super) fn poly(&mut self, v: &[Vec3], col: Color) {
        draw_poly(&mut self.mesh, v, col);
    }
}

pub(super) const LIGHT: Vec3 = Vec3::new(-0.37, -0.46, 0.80);

/// Brightness of a surface facing `normal` (1.0 for flat ground), shared by land and road so the
/// two match where they meet.
pub(super) fn lighting(normal: Vec3) -> f32 {
    let n = if normal.z < 0.0 { -normal } else { normal };
    ((0.55 + 0.6 * n.normalize().dot(LIGHT.normalize()).max(0.0)) / 1.0).min(1.08)
}

/// How wide the barrier may be at each road sample, for the left (`[0]`, -normal) and right
/// (`[1]`, +normal) sides. Normally `BARRIER`, but it never reaches past the line halfway between
/// this road's edge and the edge of any other stretch. That keeps barriers from overlapping where
/// two stretches run close together (they meet in the middle instead), and stops the inner
/// barrier of a tight bend from folding over itself past the bend's centre.
pub(super) fn barrier_widths(road: &Road) -> [Vec<f32>; 2] {
    raw_barrier_widths(road)
}

fn raw_barrier_widths(road: &Road) -> [Vec<f32>; 2] {
    let n = road.n();
    let mut out = [vec![BARRIER; n], vec![BARRIER; n]];
    let mut cand = vec![];
    let widest = road.hw.iter().copied().fold(ROAD_HALF, f32::max);
    for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let w = &mut out[s];
        for i in 0..n {
            let hw = road.hw[i];
            // Step outwards from the road edge until the point is nearer some other stretch's
            // edge than this one's.
            let mut o = hw + 1.0;
            while o <= hw + BARRIER {
                let q = road.pos[i] + road.nrm[i] * side * o;
                let own = o - hw;
                cand.clear();
                road.buckets.near(q, own + widest + 2.0, &mut cand);
                let crowded = cand.iter().any(|&k| {
                    let arc = (k + n - i) % n;
                    if arc.min(n - arc) <= 3 {
                        return false; // this stretch itself
                    }
                    if (road.h[k] - road.h[i]).abs() > 14.0 {
                        return false; // on another level (a bridge): not in the way
                    }
                    let (d, t) = road.seg_dist(q, k);
                    d - road.hw_at(k, t) < own
                });
                if crowded {
                    w[i] = (o - 1.0 - hw).max(0.0);
                    break;
                }
                o += 1.0;
            }
        }
        // No single-sample spikes: each sample takes the narrowest of itself and its neighbours.
        let raw = w.clone();
        for i in 0..n {
            w[i] = raw[(i + n - 1) % n].min(raw[i]).min(raw[(i + 1) % n]);
        }
        // Sharp kinks: the outer edge must keep moving forward along the road. Where it would
        // run backwards (fold over), narrow the barrier until it doesn't.
        let edge = |i: usize, wi: f32| road.pos[i] + road.nrm[i] * side * (road.hw[i] + wi);
        for _ in 0..30 {
            let mut changed = false;
            for i in 0..n {
                let j = (i + 1) % n;
                let tangent = road.pos[j] - road.pos[i];
                let folds = |wi: f32, wj: f32| (edge(j, wj) - edge(i, wi)).dot(tangent) <= 0.5;
                if w[i].max(w[j]) >= 1.5 && folds(w[i], w[j]) {
                    if folds(0.0, 0.0) {
                        (w[i], w[j]) = (0.0, 0.0); // the road edge itself folds: no barrier
                    } else {
                        (w[i], w[j]) = (w[i] * 0.7, w[j] * 0.7);
                    }
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }
    keep_walls_off_fences(road, &mut out);
    out
}

/// A side squeezed to (almost) nothing is drawn as a thin fence on the road's edge. A full wall
/// of another stretch (the far side of a hairpin, the leg after a bend) must not run over that
/// fence, so such walls stop short of it, leaving the fence its own line.
fn keep_walls_off_fences(road: &Road, out: &mut [Vec<f32>; 2]) {
    let widest = road.hw.iter().copied().fold(ROAD_HALF, f32::max);
    let mut cand = vec![];
    // A wall that is cut short can itself become a fence, so repeat until nothing changes.
    for _ in 0..6 {
        if !cut_walls_once(road, out, widest, &mut cand) {
            break;
        }
    }
}

fn cut_walls_once(road: &Road, out: &mut [Vec<f32>; 2], widest: f32, cand: &mut Vec<usize>) -> bool {
    let n = road.n();
    let mut cut: Vec<(usize, usize, f32)> = vec![];
    for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        for i in 0..n {
            let j = (i + 1) % n;
            if out[s][i] >= 1.5 || road.no_wall[i] || road.gap[i] {
                continue;
            }
            let edge = |k: usize| road.pos[k] + road.nrm[k] * side * road.hw[k];
            if (edge(j) - edge(i)).dot(road.pos[j] - road.pos[i]) <= 0.5 {
                continue; // the road edge folds here: no fence is drawn
            }
            let p = edge(i);
            cand.clear();
            road.buckets.near(p, BARRIER + widest + 2.0, cand);
            for &k in cand.iter() {
                let arc = (k + n - i) % n;
                if arc.min(n - arc) <= 3 || (road.h[k] - road.h[i]).abs() > 14.0 {
                    continue;
                }
                let (d, t) = road.seg_dist(p, k);
                let ks = usize::from((p - road.pos[k]).dot(road.nrm[k]) >= 0.0);
                let off = d - road.hw_at(k, t);
                if out[ks][k] >= 1.5 && off > 0.5 && off < out[ks][k] - 0.5 {
                    cut.push((ks, k, (off - 1.0).max(0.0)));
                }
            }
        }
    }
    let before = out.clone();
    for (s, k, w) in cut {
        out[s][k] = out[s][k].min(w);
    }
    // No single-sample spikes, as above.
    for w in out.iter_mut() {
        let raw = w.clone();
        for i in 0..n {
            w[i] = raw[(i + n - 1) % n].min(raw[i]).min(raw[(i + 1) % n]);
        }
    }
    *out != before
}

/// How battered and dirty a barrier is at one road sample.
#[derive(Clone, Copy)]
pub(super) struct Wear {
    /// 0..1: crash damage (dented, leaning, torn tyres, scrapes).
    pub(super) damage: f32,
    /// 0..1: how badly cars racing this race have mashed the tyres in (see `Track::batter`).
    /// Dents the face, flattens and leans the tops and adds fresh scratches. It never removes the
    /// barrier: the outer edge stays put and the wall stays solid.
    pub(super) crush: f32,
    /// 0..1: how much dirt from the road has been thrown or washed up the barrier.
    pub(super) dirt: f32,
    /// Colour of that dirt (what the road next to it is made of).
    pub(super) dirt_col: (f32, f32, f32),
}

/// Smooth noise along the lap (0..1), varying over about `len` samples.
fn lap_noise(i: usize, len: usize, salt: usize) -> f32 {
    let (a, f) = (i / len, (i % len) as f32 / len as f32);
    let f = f * f * (3.0 - 2.0 * f);
    hash01(a, salt) * (1.0 - f) + hash01(a + 1, salt) * f
}

/// Every map starts with some history on its barriers. Damage piles up where cars most often
/// crash: the outside of a bend, worst where a long straight feeds into a sharp one (so cars
/// arrive fast), a little on the inside where they clip the apex, and a few random old knocks
/// along the straights. Dirt comes from the road beside the barrier (mud and dirt, sand, snow,
/// the splash of puddles) and is worst on the outside of bends where cars throw it out.
/// Each map gets its own overall amount of both. `[0]` is the -normal side, `[1]` the +normal.
pub(super) fn barrier_wear(road: &Road) -> [Vec<Wear>; 2] {
    let n = road.n();
    let dmg_scale = rand::gen_range(0.45f32, 1.0);
    let dirt_scale = rand::gen_range(0.5f32, 1.0);
    let risk = crash_risk(road);

    let surface_dirt = |sf: Surface| match sf {
        Surface::Dirt => (0.55, (0.46, 0.33, 0.2)),
        Surface::Mud => (0.8, (0.27, 0.18, 0.11)),
        Surface::Sand => (0.45, (0.78, 0.68, 0.46)),
        Surface::Snow => (0.45, (0.88, 0.9, 0.94)),
        Surface::SnowDirt => (0.5, (0.55, 0.5, 0.45)),
        Surface::Slush => (0.6, (0.45, 0.4, 0.37)),
        Surface::Asphalt => (0.12, (0.33, 0.33, 0.35)),
        Surface::Ice => (0.1, (0.55, 0.6, 0.65)),
    };

    let mut out = [Vec::with_capacity(n), Vec::with_capacity(n)];
    for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        for i in 0..n {
            let patch = lap_noise(i, 6, 101 + s);
            let old_knocks = if lap_noise(i, 14, 211 + s) > 0.78 {
                0.3
            } else {
                0.0
            };
            let damage = ((risk[s][i] * (0.5 + 0.7 * patch) + old_knocks * patch + 0.04)
                * dmg_scale)
                .clamp(0.0, 1.0);

            let (base, col) = surface_dirt(road.surface[i]);
            // Mud and puddles beside the barrier add more (splashed and thrown up).
            let q = road.pos[i] + road.nrm[i] * side * (road.hw[i] + 4.0);
            let mut near = 0.0f32;
            for u in road.mud.iter() {
                near = near.max(0.7 * ((3.0 - Road::puddle_d2(u, q)) / 2.0).clamp(0.0, 1.0));
            }
            for u in road.puddles.iter() {
                near = near.max(0.4 * ((3.0 - Road::puddle_d2(u, q)) / 2.0).clamp(0.0, 1.0));
            }
            let thrown = 0.15 * risk[s][i];
            let dirt =
                ((base + near + thrown) * (0.55 + 0.9 * lap_noise(i, 9, 307 + s)) * dirt_scale)
                    .clamp(0.0, 1.0);
            out[s].push(Wear {
                damage,
                crush: 0.0,
                dirt,
                dirt_col: col,
            });
        }
    }
    out
}

/// Crash risk (0..1) per side (`[0]` -normal, `[1]` +normal) and road sample: highest on the
/// outside of a bend, worst where a long straight feeds into a sharp one (cars arrive fast), a
/// little on the inside where they clip the apex. Spread a short way along the road.
fn crash_risk(road: &Road) -> [Vec<f32>; 2] {
    let n = road.n();
    // How sharp each bend is, and which side is its outside.
    let tangent = |i: usize| (road.pos[(i + 1) % n] - road.pos[i]).normalize_or_zero();
    let turn: Vec<f32> = (0..n)
        .map(|i| tangent(i).perp_dot(tangent((i + 1) % n)))
        .collect();
    let sharp: Vec<f32> = turn
        .iter()
        .map(|t| (t.abs() / 0.12).clamp(0.0, 1.0))
        .collect();
    // Run of straight road leading into each sample (cars arrive faster after a long one).
    let mut run = vec![0usize; n];
    let mut r = 0;
    for k in 0..2 * n {
        let i = k % n;
        r = if sharp[i] < 0.1 { (r + 1).min(50) } else { 0 };
        if k >= n {
            run[i] = r;
        }
    }
    // Crash risk per side, spreading a bend's risk a little way along the road.
    let mut risk = [vec![0.0f32; n], vec![0.0f32; n]];
    for i in 0..n {
        if sharp[i] < 0.1 {
            continue;
        }
        let approach = 0.6 + 0.4 * (run[(i + n - 8) % n] as f32 / 50.0);
        let outer = if turn[i] > 0.0 { 0 } else { 1 };
        for d in -10i32..=10 {
            let k = (i as i32 + d).rem_euclid(n as i32) as usize;
            let fall = 1.0 - d.abs() as f32 / 13.0;
            // (the outside edge is hit hardest on the way out of the bend)
            let bias = if d > 0 { 1.0 } else { 0.85 };
            let v = sharp[i] * approach * fall * bias;
            risk[outer][k] = risk[outer][k].max(v);
            risk[1 - outer][k] = risk[1 - outer][k].max(0.3 * v);
        }
    }
    risk
}

/// Crash risk above which a side of the road gets the big tyre wall instead of a low fence.
const BIG_RISK: f32 = 0.3;

/// Per side and road sample: true where the full tyre wall stands. Racetracks (paved stretches)
/// keep it everywhere, as do bridge decks; elsewhere only the places cars most often crash into
/// (see `crash_risk`) get it, and the rest of the road is lined with a small wooden fence.
pub(super) fn big_walls(road: &Road) -> [Vec<bool>; 2] {
    let risk = crash_risk(road);
    let n = road.n();
    let mut out = [vec![false; n], vec![false; n]];
    for s in 0..2 {
        for i in 0..n {
            out[s][i] = road.surface[i].is_paved() || road.span[i] > 0.0 || risk[s][i] > BIG_RISK;
        }
    }
    out
}

/// Crash deformation of one tyre of the barrier, from its damage: how far the face is pushed
/// out (negative) or bulges in (positive), the height of the top (a torn-off tyre is just
/// rubble) and how far the top leans towards the road.
fn wreck(k: usize, s: usize, dmg: f32, crush: f32) -> (f32, f32, f32) {
    let h = |salt: usize| hash01(k, salt + 17 * s);
    // Fresh impacts mash the tyre in towards the barrier's own thickness (at most 6.5px of its
    // 12px, so the wall is never breached), squash its top down and tilt it.
    let (cp, ct, cl) = (
        -crush * (3.0 + 3.5 * h(12)),
        crush * (1.0 + 2.8 * h(24)),
        crush * (h(32) - 0.5) * 7.0,
    );
    if dmg < 0.12 {
        return (cp, WALL_H - ct, cl);
    }
    let push = if h(11) < 0.5 {
        -(0.5 - h(11)) * 6.0 * dmg
    } else {
        (h(11) - 0.5) * 4.0 * dmg
    };
    let mut top = WALL_H - dmg * h(23) * 2.4 - ct;
    if dmg > 0.8 && h(41) > 0.72 {
        top = 1.4 + 1.2 * h(43); // torn off, only rubble left
    }
    (push + cp, top.max(1.4), dmg * (h(31) - 0.5) * 3.0 + cl)
}

/// Road surface and barriers.
pub(super) fn build_road_meshes(
    road: &Road,
    th: &Theme,
    textured: &mut Builder,
    plain: &mut Builder,
    water: &mut Builder,
) -> [Vec<Wear>; 2] {
    let n = road.n();
    let at = |i: usize, off: f32, dh: f32| {
        let p = road.pos[i] + road.nrm[i] * off;
        vec3(p.x, p.y, road.h[i] + dh)
    };
    let c = |r: u8, g: u8, b: u8| Color::from_rgba(r, g, b, 255);
    let shade = |col: Color, k: f32| {
        Color::new(
            (col.r * k).min(1.0),
            (col.g * k).min(1.0),
            (col.b * k).min(1.0),
            1.0,
        )
    };

    // The barriers' history (the mesh itself is built apart, see `build_barrier_mesh`).
    let wear = barrier_wear(road);

    let segs = road.segment_count();
    for i in 0..segs {
        let j = road.seg_end(i);
        let (hi, hj) = (road.hw[i], road.hw[j]);
        // The trench of a jump: no road across it, just a cliff down to the road below.
        if road.gap[i] != road.gap[j] {
            let (bank, floor) = if road.gap[i] { (j, i) } else { (i, j) };
            let drop = road.h[bank] - road.h[floor];
            let hw = road.hw[bank];
            let wall = [
                at(bank, -hw, 0.0),
                at(bank, hw, 0.0),
                at(bank, hw, -drop),
                at(bank, -hw, -drop),
            ];
            // The lip of a jump is always concrete, on any theme.
            plain.poly(&wall, shade(c(150, 148, 142), 0.85));
        }
        if road.gap[i] || road.gap[j] {
            continue;
        }
        // Road top, reaching just under the barriers so no gap can show.
        let top = [
            at(i, -hi - 2.0, 0.0),
            at(i, hi + 2.0, 0.0),
            at(j, hj + 2.0, 0.0),
            at(j, -hj - 2.0, 0.0),
        ];
        let normal = (top[3] - top[0]).cross(top[1] - top[0]);
        let lit = lighting(normal);
        textured.poly(&top, Color::new(lit, lit, lit, 1.0));
        // A jump ramp stands on concrete sides, down to the ground, on any theme.
        if (road.lift[i] > 0.0 || road.lift[j] > 0.0) && road.span[i] == 0.0 && road.span[j] == 0.0
        {
            for side in [-1.0f32, 1.0] {
                let (oi, oj) = (side * (hi + 2.0), side * (hj + 2.0));
                let face = [
                    at(i, oi, 0.0),
                    at(j, oj, 0.0),
                    at(j, oj, -road.lift[j] - 8.0),
                    at(i, oi, -road.lift[i] - 8.0),
                ];
                let k = lighting((face[1] - face[0]).cross(face[3] - face[0]));
                plain.poly(&face, shade(c(150, 148, 142), k.max(0.55)));
            }
        }
    }

    // Raised kerbs on the inside of some bends of non-tar roads: a low ridge of weathered
    // concrete blocks (two samples each), stained with the road's own dirt. The red/white
    // stripes are kept for tarmac's painted kerbs.
    for i in 0..segs {
        let j = road.seg_end(i);
        let (ki, kj) = (road.kerb[i], road.kerb[j]);
        if ki * kj <= 0.0 || road.gap[i] || road.gap[j] || road.no_wall[i] || road.no_wall[j] {
            continue; // none here, or the side flips between the two samples
        }
        let side = ki.signum();
        let block = if (i / 2) % 2 == 0 { 0.62 } else { 0.52 };
        let block = block + 0.05 * (hash01(i / 2, 977) - 0.5);
        let (dr, dg, db) = wear[usize::from(side > 0.0)][i].dirt_col;
        let col = Color::new(
            block * 0.7 + dr * 0.3,
            block * 0.7 + dg * 0.3,
            block * 0.68 + db * 0.3,
            1.0,
        );
        let rise = [0.0, 1.0, 1.0, 0.0];
        let vert = |s: usize, k: usize, kv: f32| {
            // Measured from the road's own edge there, so the kerb lies just inside the barrier.
            let r = road.hw[k].min(ROAD_HALF);
            let cols = [r - KERB_W, r - KERB_W + KERB_FALL, r, r + KERB_FALL];
            at(
                k,
                side * cols[s],
                0.4 + KERB_H * crate::tuning::kerb_height() * kv.abs().min(1.0) * rise[s],
            )
        };
        for s in 0..3 {
            let q = [
                vert(s, i, ki),
                vert(s + 1, i, ki),
                vert(s + 1, j, kj),
                vert(s, j, kj),
            ];
            let nrm = (q[3] - q[0]).cross(q[1] - q[0]);
            let lit = lighting(vec3(-nrm.x, -nrm.y, nrm.z.abs()));
            plain.poly(&q, shade(col, lit.min(1.0)));
        }
    }

    // Berms on the outside of some bends: the road's own surface heaped into a mound that runs
    // under the barrier (the land carries on down its back), a few strips across so the curve of the bank catches the light. The loose earth at the top
    // is a shade darker and redder than the packed racing surface; on tarmac it is dark grit, on snow
    // a white snowbank.
    const BERM_STRIPS: usize = 32;
    // Strips across the part outside the road, and the widths of the barriers there.
    const BERM_OUT: usize = 8;
    let widths = barrier_widths(road);
    for i in 0..segs {
        let j = road.seg_end(i);
        let (bi, bj) = (road.berm[i], road.berm[j]);
        if bi * bj <= 0.0 || road.gap[i] || road.gap[j] {
            continue; // none here, or the side flips between the two samples
        }
        let side = bi.signum();
        // How much darker the loosest material at the top is, per colour channel.
        // (A snow bank stays white, just a little blue in its own shadow.)
        let grime = match road.surface[i] {
            Surface::Snow | Surface::SnowDirt | Surface::Slush | Surface::Ice => (0.10, 0.07, 0.0),
            s if s.is_paved() => (0.22, 0.22, 0.20),
            _ => (0.08, 0.16, 0.24),
        };
        // Each corner: where it stands, how high up the mound it is, and which spot of road
        // lends it its texture (outside the road there is only grass underneath, so the dirt
        // inside the edge is mirrored out).
        let vert = |s: usize, k: usize, bv: f32| {
            let edge = road.hw[k];
            let strength = bv.abs().min(1.0);
            let reach = berm_taper_reach(edge, strength);
            // Where another stretch of road squeezes the barrier, the mound stops short too.
            let width = widths[usize::from(side > 0.0)][k];
            // Past the barrier the banked-up land is the surface (see `Road::berm_ground`).
            let mut spill = berm_spill_at(strength).min(BARRIER + 2.0);
            if width < BARRIER - 0.5 {
                spill = spill.min(width);
            }
            let skirt = s > BERM_STRIPS + BERM_OUT;
            let off = if s <= BERM_STRIPS {
                edge - reach + reach * s as f32 / BERM_STRIPS as f32
            } else if skirt {
                edge + spill.max(2.0) + 1.0
            } else {
                edge + spill.max(2.0) * (s - BERM_STRIPS) as f32 / BERM_OUT as f32
            };
            let up = strength * berm_profile(off, edge, strength);
            // (lifted a hair off the road top so the two never fight for the same pixels; the
            // last strip turns down into the ground so no gap shows under the outer end)
            let z = if skirt {
                -4.0
            } else {
                0.05 + 0.25 * up.sqrt() + road.berm_tall(k) * up
            };
            let from = if off > edge {
                (edge - 3.0 - (off - edge)).max(0.0)
            } else {
                off
            };
            let uv = road.pos[k] + road.nrm[k] * side * from;
            (at(k, side * off, z), up, uv)
        };
        for s in 0..=BERM_STRIPS + BERM_OUT {
            let ((a, ua, ta), (b, ub, tb)) = (vert(s, i, bi), vert(s + 1, i, bi));
            let ((c, _, tc), (d, _, td)) = (vert(s + 1, j, bj), vert(s, j, bj));
            let q = [a, b, c, d];
            let nrm = (q[3] - q[0]).cross(q[1] - q[0]);
            // The slope's light and shade is exaggerated, or a mound seen from this high up
            // reads as a flat stain; its crown also catches a little extra light.
            let slope_lit = 1.0 + (lighting(nrm) - lighting(vec3(0.0, 0.0, 1.0))) * 1.8;
            let loose = 0.5 * (ua + ub);
            let lit = (slope_lit * (1.0 + 0.12 * loose * loose)).clamp(0.4, 1.3);
            let tint = Color::new(
                lit * (1.0 - grime.0 * loose),
                lit * (1.0 - grime.1 * loose),
                lit * (1.0 - grime.2 * loose),
                1.0,
            );
            textured.poly_from(&q, &[ta, tb, tc, td], tint);
        }
    }

    // A bridge casts a shadow on the road beneath it, so it reads as a deck overhead (and so cars
    // passing under it are seen to be below it, not on it).
    if let (true, Some(x)) = (road.bridge, road.cross) {
        let floors: Vec<f32> = (0..n)
            .filter(|&i| road.span[i] > 0.0)
            .map(|i| road.h[i] - road.span[i])
            .collect();
        if !floors.is_empty() {
            let floor = floors.iter().sum::<f32>() / floors.len() as f32 + 0.5;
            let d = bridge_h() * 0.3; // cast away from the light, like the cars' shadows
            let (hx, hy) = (bridge_span() + d, ROAD_HALF + BARRIER);
            let corner = |sx: f32, sy: f32| vec3(x.x + sx * hx + d, x.y + sy * hy + d, floor);
            water.poly(
                &[
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                ],
                Color::new(0.0, 0.0, 0.0, 0.55),
            );
        }
    }

    // Dirt lumps: a grid of quads over each heap, with the road's dirt texture.
    for l in road.lumps.iter() {
        let side = vec2(-l.dir.y, l.dir.x);
        let mut along: Vec<f32> = (0..=10).map(|s| -l.len + l.len * s as f32 / 10.0).collect();
        along.extend((1..=3).map(|s| LUMP_LIP * s as f32 / 3.0));
        // Fine across the road, so the wheel ruts worn into the heap show as real grooves.
        const ACROSS: usize = 32;
        let vert = |a: f32, bi: usize| {
            let b = -l.hw + 2.0 * l.hw * bi as f32 / ACROSS as f32;
            let p = l.c + l.dir * a + side * b;
            let (_, seg, t) = road.nearest(p);
            let hgt = l.height_at(p);
            let other = road.lump_h(p) - hgt;
            (
                vec3(p.x, p.y, road.lerp_h(seg, t) + road.berm_on(p, seg, t).0 + other + hgt + 0.4),
                0.0f32,
            )
        };
        for w in along.windows(2) {
            for bi in 0..ACROSS {
                let vs = [
                    vert(w[0], bi),
                    vert(w[0], bi + 1),
                    vert(w[1], bi + 1),
                    vert(w[1], bi),
                ];
                let q = vs.map(|v| v.0);
                // Textured with the road's own dirt and lit by the slope only, so the heap is
                // exactly the colour of the road it sits on (the ruts show as grooves).
                let lit = lighting((q[3] - q[0]).cross(q[1] - q[0]));
                textured.poly(&q, Color::new(lit, lit, lit, 1.0));
            }
        }
    }

    // Mud bowls: each patch is a dip in the road, rings of quads from the deep middle to the rim.
    const RINGS: usize = 12;
    const SEGS: usize = 36;
    for (k, u) in road.mud.iter().enumerate() {
        let side = vec2(-u.dir.y, u.dir.x);
        let other_heaps = |p: Vec2| road.lump_h(p) - road.mud_h(p);
        let vert = |ring: usize, s: usize| {
            let (r, a) = (
                ring as f32 / RINGS as f32,
                s as f32 * std::f32::consts::TAU / SEGS as f32,
            );
            let wob = if ring == 0 {
                1.0
            } else {
                0.90 + 0.20 * hash01(k * 41 + s, 9)
            };
            let p = u.c + u.dir * (a.cos() * u.rx * r * wob) + side * (a.sin() * u.ry * r * wob);
            let (_, seg, t) = road.nearest(p);
            let bank = road.berm_on(p, seg, t).0;
            let h = road.lerp_h(seg, t) + bank + other_heaps(p) + u.mud_bowl_at(p) + 0.4;
            vec3(p.x, p.y, h)
        };
        for ring in 0..RINGS {
            for s in 0..SEGS {
                let s2 = (s + 1) % SEGS;
                let shade = |n: Vec3| lighting(vec3(-n.x, -n.y, n.z.abs()));
                if ring == 0 {
                    let q = [vert(0, 0), vert(1, s), vert(1, s2)];
                    let lit = shade((q[2] - q[0]).cross(q[1] - q[0]));
                    textured.poly(&q, Color::new(lit, lit, lit, 1.0));
                } else {
                    let q = [
                        vert(ring, s),
                        vert(ring, s2),
                        vert(ring + 1, s2),
                        vert(ring + 1, s),
                    ];
                    let lit = shade((q[3] - q[0]).cross(q[1] - q[0]));
                    textured.poly(&q, Color::new(lit, lit, lit, 1.0));
                }
            }
        }
        // Soupy patches: liquid mud filling the bowl, a little higher in the deep centre.
        if u.firm < 0.5 && u.depth > 0.15 {
            let pool_z = |pt: Vec2| {
                let (_, seg, t) = road.nearest(pt);
                let d2 = Road::puddle_d2(u, pt);
                let fill = 0.12 * u.depth * shoal(d2);
                let bank = road.berm_on(pt, seg, t).0;
                road.lerp_h(seg, t) + bank + other_heaps(pt) + u.mud_bowl_at(pt) + 0.41 + fill
            };
            let ring: Vec<Vec3> = (0..14)
                .map(|v| {
                    let a = v as f32 * std::f32::consts::TAU / 14.0;
                    let wob = 0.86 + 0.28 * hash01(k * 31 + v, 7);
                    let pt = u.c
                        + u.dir * (a.cos() * u.rx * wob * 0.9)
                        + side * (a.sin() * u.ry * wob * 0.9);
                    vec3(pt.x, pt.y, pool_z(pt))
                })
                .collect();
            let dp = 0.35 + 0.65 * u.depth * (1.0 - u.firm);
            let target = (0.88 * dp).min(0.95);
            let per = 1.0 - (1.0 - target).powf(0.25);
            let layer = Color::new(0.24, 0.15, 0.08, per);
            let shrunk = |s: f32, dz: f32| -> Vec<Vec3> {
                ring.iter()
                    .map(|pt| {
                        vec3(
                            u.c.x + (pt.x - u.c.x) * s,
                            u.c.y + (pt.y - u.c.y) * s,
                            pt.z + dz,
                        )
                    })
                    .collect()
            };
            water.poly(&ring, layer);
            water.poly(&shrunk(0.75, 0.02), layer);
            water.poly(&shrunk(0.5, 0.04), layer);
            water.poly(&shrunk(0.4, 0.06), Color::new(0.38, 0.26, 0.14, 0.35 * dp));
        }
    }

    // Puddles: wobbly pools that follow the road surface (including lumps and humps).
    for (k, u) in road.puddles.iter().enumerate() {
        let side = vec2(-u.dir.y, u.dir.x);
        let surface_z = |pt: Vec2| {
            let (_, seg, t) = road.nearest(pt);
            road.lerp_h(seg, t) + road.lump_h(pt) + road.berm_on(pt, seg, t).0 + 0.41
        };
        // The outline moulds around dirt mounds: each spoke stops where earth rises above the
        // pool's floor.
        const SPOKES: usize = 28;
        let ring: Vec<Vec3> = (0..SPOKES)
            .map(|v| {
                let a = v as f32 * std::f32::consts::TAU / SPOKES as f32;
                let wob = 0.86 + 0.28 * hash01(k * 31 + v / 2, 7);
                let dir_pt = |s: f32| {
                    u.c + u.dir * (a.cos() * u.rx * wob * s) + side * (a.sin() * u.ry * wob * s)
                };
                let mut reach = 1.0f32;
                for step in 1..=8 {
                    let s = step as f32 / 8.0;
                    if !road.puddle_holds(u, dir_pt(s)) {
                        reach = (s - 1.0 / 8.0).max(0.0);
                        break;
                    }
                }
                let pt = dir_pt(reach);
                vec3(pt.x, pt.y, surface_z(pt))
            })
            .collect();
        // Each liquid has its own colour and opacity: clean water is clear and bright, dirty
        // water murky brown, mud thick and dark, ice a pale glassy sheet.
        let col = match u.kind {
            Liquid::Clear => Color::new(
                th.water.0 + 0.12,
                th.water.1 + 0.14,
                th.water.2 + 0.12,
                0.62,
            ),
            Liquid::Dirty => Color::new(0.48, 0.36, 0.24, 0.88),
            Liquid::Mud => Color::new(0.26, 0.17, 0.09, 0.96),
            Liquid::Ice => Color::new(0.78, 0.9, 0.98, 0.94),
        };
        // Depth: a shallow film lets the road show through; the pool also shoals towards its
        // rim, so it is drawn as nested rings whose opacity builds up towards the middle (the
        // liquid thins out to nothing where the road turns solid again). Ice is a solid sheet.
        let dp = if u.kind == Liquid::Ice {
            1.0
        } else {
            0.3 + 0.7 * u.depth
        };
        // The surface of a deep pool stands above the road in the middle (a car wading through
        // is partly under it), easing down to road level at the rim.
        let lift = u.kind.lift() * u.depth;
        let shrunk = |s: f32, dz: f32| -> Vec<Vec3> {
            let rise = lift * shoal(s * s);
            ring.iter()
                .map(|p| {
                    vec3(
                        u.c.x + (p.x - u.c.x) * s,
                        u.c.y + (p.y - u.c.y) * s,
                        p.z + dz + rise,
                    )
                })
                .collect()
        };
        if u.kind == Liquid::Ice {
            water.poly(&ring, col);
        } else {
            // How opaque the middle is: thin liquids (clear water) stay see-through even when
            // deep, thick ones (mud) turn solid as they get deeper. The rings stack up to that.
            let target = (u.kind.opacity() * (0.35 + 0.65 * u.depth)).min(0.97);
            let per = 1.0 - (1.0 - target).powf(0.25);
            let layer = Color::new(col.r, col.g, col.b, per);
            water.poly(&ring, layer);
            water.poly(&shrunk(0.78, 0.03), layer);
            water.poly(&shrunk(0.55, 0.06), layer);
            water.poly(&shrunk(0.3, 0.09), layer);
        }
        // A lighter patch gives the surface a sheen (for ice a frosty centre, for mud a wet gloss).
        let (shine, shrink) = match u.kind {
            Liquid::Clear => (Color::new(0.88, 0.96, 1.0, 0.38 * dp), 0.48),
            Liquid::Dirty => (Color::new(0.65, 0.52, 0.36, 0.32 * dp), 0.5),
            Liquid::Mud => (Color::new(0.42, 0.29, 0.17, 0.4 * dp), 0.45),
            Liquid::Ice => (Color::new(0.96, 0.99, 1.0, 0.58), 0.58),
        };
        water.poly(&shrunk(shrink, 0.12), shine);
        // Cracks across a frozen puddle.
        if u.kind == Liquid::Ice {
            for v in 0..4 {
                let a = (v as f32 + hash01(k * 17 + v, 3)) * std::f32::consts::FRAC_PI_2;
                let (c, s) = (a.cos(), a.sin());
                let (w, l) = (0.9, 0.85);
                let p0 = u.c - (u.dir * c * u.rx + side * s * u.ry) * l;
                let p1 = u.c + (u.dir * c * u.rx + side * s * u.ry) * l;
                let n = vec2(-(p1 - p0).y, (p1 - p0).x).normalize_or_zero() * w;
                let q = [p0 + n, p1 + n, p1 - n, p0 - n];
                let crack: Vec<Vec3> = q
                    .iter()
                    .map(|p| vec3(p.x, p.y, surface_z(*p) + 0.15))
                    .collect();
                water.poly(&crack, Color::new(0.98, 1.0, 1.0, 0.6));
            }
        }
    }

    // Stones: faceted little rocks (a base ring, a wider middle ring and a peak) on the road.
    const FACES: usize = 7;
    // (The paved theme's rock colour is the grass green, so it gets plain grey stones.)
    let rock = if th.paved { (128, 126, 124) } else { th.rocks };
    for s in road.stones.iter() {
        let (_, seg, t) = road.nearest(s.c);
        let z = road.lerp_h(seg, t) + road.lump_h(s.c) + road.berm_on(s.c, seg, t).0 + 0.15;
        let tone = 0.8 + 0.4 * hash01(s.seed, 11);
        let base = Color::new(
            (rock.0 as f32 / 255.0 * tone).min(1.0),
            (rock.1 as f32 / 255.0 * tone).min(1.0),
            (rock.2 as f32 / 255.0 * tone).min(1.0),
            1.0,
        );
        let h = s.peak();
        let ring = |k: usize, rad: f32, dz: f32| {
            let a = std::f32::consts::TAU * k as f32 / FACES as f32;
            let w = rad * (0.82 + 0.36 * hash01(s.seed * 13 + k, (dz * 8.0) as usize));
            vec3(s.c.x + a.cos() * w, s.c.y + a.sin() * w, z + dz)
        };
        let peak = vec3(
            s.c.x + (hash01(s.seed, 13) - 0.5) * s.r * 0.4,
            s.c.y + (hash01(s.seed, 14) - 0.5) * s.r * 0.4,
            z + h,
        );
        for k in 0..FACES {
            let j = (k + 1) % FACES;
            let jit = 0.8 + 0.3 * hash01(s.seed + k, 15);
            let side = [
                ring(k, s.r * 0.85, 0.2),
                ring(j, s.r * 0.85, 0.2),
                ring(j, s.r, h * 0.5),
                ring(k, s.r, h * 0.5),
            ];
            let cap = [ring(k, s.r, h * 0.5), ring(j, s.r, h * 0.5), peak];
            let lit = |q: &[Vec3]| {
                let l = lighting((q[2] - q[0]).cross(q[1] - q[0]));
                shade(base, l * jit)
            };
            plain.poly(&side, lit(&side));
            plain.poly(&cap, lit(&cap));
        }
    }
    wear
}

/// Low-poly terrain: the land is a mesh of triangles whose corners sit at different heights, so it
/// rolls into hills and sinks into holes. Each triangle is lit flat, which gives the faceted look.
/// Holes that dip below the water line fill with water. Near the road the land settles onto the
/// road's own height, so the road lies in the ground rather than floating over it.
pub(super) fn build_terrain(
    land: &Land,
    road: &Road,
    parts: &[Part],
    ti: usize,
    th: &Theme,
    pit: &[Vec<bool>],
    textured: &mut Builder,
    plain: &mut Builder,
    water: &mut Builder,
) {
    let in_pit_cell = |p: Vec2| {
        let (cx, cy) = ((p.x / PIECE as f32).floor(), (p.y / PIECE as f32).floor());
        cx >= 0.0
            && cy >= 0.0
            && (cx as usize) < COLS
            && (cy as usize) < ROWS
            && pit[cy as usize][cx as usize]
    };

    let mut hgt = vec![vec![0.0f32; GCOLS + 1]; GROWS + 1];
    for vy in 0..=GROWS {
        for vx in 0..=GCOLS {
            let p = LAND_ORIGIN + vec2(vx as f32 * GRID, vy as f32 * GRID);
            hgt[vy][vx] = land_height(p, land, road, in_pit_cell(p));
        }
    }

    // Fine surface detail: small lumps and ripples on top of the broad shape, so the facets break
    // up into a varied, hand-made surface instead of smooth rolling sheets. It fades out towards
    // the road so the land still settles cleanly onto it, and stays out of the pits.
    let seed = (land.phases.0 * 1000.0) as usize;
    for vy in 0..=GROWS {
        for vx in 0..=GCOLS {
            let p = LAND_ORIGIN + vec2(vx as f32 * GRID, vy as f32 * GRID);
            if in_pit_cell(p) {
                continue;
            }
            let fade = ease((road.nearest(p).0 - ROAD_FLAT - 10.0) / (ROAD_BLEND * 0.8));
            if fade <= 0.0 {
                continue;
            }
            let lumps = value_noise(p / 56.0, seed) - 0.5;
            let ripples = value_noise(p / 22.0, seed + 17) - 0.5;
            // Rough single-vertex jitter gives the faceted, chiselled low-poly look.
            let grit = hash01(vx + seed, vy + 7 * seed) - 0.5;
            // Higher ground (hills, the mountain flank) gets rougher than the low meadows.
            let rough = 1.0 + (hgt[vy][vx] / 120.0).clamp(0.0, 1.5);
            hgt[vy][vx] += fade * land.scale * rough * (16.0 * lumps + 7.0 * ripples + 2.5 * grit);
        }
    }

    // The ground behind each berm rises to form the back of the mound, before anything is stood
    // on it.
    let mut near = vec![];
    for vy in 0..=GROWS {
        for vx in 0..=GCOLS {
            let p = LAND_ORIGIN + vec2(vx as f32 * GRID, vy as f32 * GRID);
            if in_pit_cell(p) {
                continue;
            }
            if let Some(bank) = road.berm_ground(p, &mut near) {
                hgt[vy][vx] = hgt[vy][vx].max(bank);
            }
        }
    }

    // Decide what stands around the circuit; this levels the ground under the big things.
    let scenery = scenery::plan(ti, road, parts, &mut hgt);

    // Keep the road in view: land in front of the road (nearer the camera) may not rise faster
    // than the view tilts, or it would hide the road behind it. So in front of any stretch of
    // road the ground can only climb gently, and mountains fall away into slopes towards the
    // camera instead of walling the road off.
    const VIEW_SLOPE: f32 = 0.5; // height gained per pixel towards the camera
    const SIDE: f32 = 100.0; // how far to the side a road still counts as "behind"
    for vy in 0..=GROWS {
        for vx in 0..=GCOLS {
            let p = LAND_ORIGIN + vec2(vx as f32 * GRID, vy as f32 * GRID);
            // Right next to the road the land already sits on the road; leave that alone.
            if road.nearest(p).0 < ROAD_FLAT + 20.0 {
                continue;
            }
            let mut cap = f32::MAX;
            for k in 0..road.n() {
                let (r, rh) = (road.pos[k], road.h[k]);
                let dy = p.y - r.y;
                let dx = (p.x - r.x).abs();
                if dy > 0.0 && dx < SIDE {
                    cap = cap.min(rh + 20.0 + VIEW_SLOPE * dy + 0.6 * (dx - 40.0).max(0.0));
                }
            }
            if hgt[vy][vx] > cap {
                hgt[vy][vx] = cap;
            }
        }
    }

    // Everything that stands on the finished ground.
    scenery.emit(&hgt, plain);

    // How much each corner sits in a hollow (+) or on a crest (-) compared to its neighbours, for
    // a cheap ambient-occlusion: creases darken, ridges catch a little extra light.
    let mut hollow = vec![vec![0.0f32; GCOLS + 1]; GROWS + 1];
    for vy in 1..GROWS {
        for vx in 1..GCOLS {
            let around =
                (hgt[vy - 1][vx] + hgt[vy + 1][vx] + hgt[vy][vx - 1] + hgt[vy][vx + 1]) * 0.25;
            hollow[vy][vx] = around - hgt[vy][vx];
        }
    }
    let (hmin, hmax) = hgt
        .iter()
        .flatten()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
    let hspan = (hmax - hmin).max(1.0);

    for cy in 0..GROWS {
        for cx in 0..GCOLS {
            let (x0, y0) = (
                LAND_ORIGIN.x + cx as f32 * GRID,
                LAND_ORIGIN.y + cy as f32 * GRID,
            );
            let (x1, y1) = (x0 + GRID, y0 + GRID);
            let a = vec3(x0, y0, hgt[cy][cx]);
            let b = vec3(x1, y0, hgt[cy][cx + 1]);
            let c = vec3(x1, y1, hgt[cy + 1][cx + 1]);
            let d = vec3(x0, y1, hgt[cy + 1][cx]);
            // Alternate the diagonal so the facets do not all lean the same way.
            let tris = if (cx + cy) % 2 == 0 {
                [[a, b, c], [a, c, d]]
            } else {
                [[a, b, d], [b, c, d]]
            };
            let hol = [
                hollow[cy][cx],
                hollow[cy][cx + 1],
                hollow[cy + 1][cx + 1],
                hollow[cy + 1][cx],
            ];
            for (ti_, t) in tris.into_iter().enumerate() {
                let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
                let avg = (t[0].z + t[1].z + t[2].z) / 3.0;
                // Flat shading, with steep faces turning to bare earth and holes darkening.
                let lit = lighting(normal);
                let steep = 1.0 - normal.z.abs();
                let earth = (steep * 2.2).clamp(0.0, 0.8);
                // The steepest faces go past earth to grey rock.
                let rock = ((steep - 0.3) * 2.5).clamp(0.0, 0.7);
                let dark = if avg < WATER_H { 0.8 } else { 1.0 };
                // Creases darken, crests lighten a touch.
                let cav = (hol[0] + hol[1] + hol[2] + hol[3]) * 0.25;
                let ao = 1.0 - (cav * 0.035).clamp(-0.06, 0.16);
                // Low ground is a little richer and darker, high ground paler and sunnier.
                let rise = ((avg - hmin) / hspan).clamp(0.0, 1.0);
                let alt = 0.93 + 0.12 * rise;
                // Each facet varies slightly so neighbouring triangles read as separate faces.
                let facet = 0.96 + 0.08 * hash01(cx * 2 + ti_ + seed, cy + 3 * seed);
                // A damp, darker band along the shore just above the water line.
                let shore = 1.0 - 0.18 * (1.0 - ((avg - WATER_H) / 6.0).clamp(0.0, 1.0));
                let k = lit * dark * ao * alt * facet * shore;
                let grey = |c: f32| c * (1.0 - rock) + 0.72 * rock;
                textured.poly(
                    &t,
                    Color::new(
                        k * grey(1.0 - 0.1 * earth),
                        k * grey(1.0 - 0.3 * earth),
                        k * grey(1.0 - 0.5 * earth) * (1.0 + 0.04 * rise),
                        1.0,
                    ),
                );

                // The part of this triangle that is below the water line becomes water.
                let mut poly: Vec<Vec3> = vec![];
                for i in 0..3 {
                    let (p, q) = (t[i], t[(i + 1) % 3]);
                    let (pin, qin) = (p.z <= WATER_H, q.z <= WATER_H);
                    if pin {
                        poly.push(vec3(p.x, p.y, WATER_H));
                    }
                    if pin != qin {
                        let k = (WATER_H - p.z) / (q.z - p.z);
                        poly.push(vec3(p.x + (q.x - p.x) * k, p.y + (q.y - p.y) * k, WATER_H));
                    }
                }
                if poly.len() >= 3 {
                    water.poly(
                        &poly[..poly.len().min(4)],
                        Color::new(th.water.0, th.water.1, th.water.2, 0.72),
                    );
                }
            }
        }
    }
}

/// Smooth value noise in 0..1 (lattice of random values, eased between), for terrain detail.
pub(super) fn value_noise(p: Vec2, seed: usize) -> f32 {
    let (fx, fy) = (p.x.floor(), p.y.floor());
    let (tx, ty) = (ease(p.x - fx), ease(p.y - fy));
    // Offset so negative coordinates still hash to distinct cells.
    let (ix, iy) = ((fx as i64 + 10_000) as usize, (fy as i64 + 10_000) as usize);
    let h = |x: usize, y: usize| hash01(x * 7 + seed, y * 13 + seed * 3);
    let top = h(ix, iy) * (1.0 - tx) + h(ix + 1, iy) * tx;
    let bot = h(ix, iy + 1) * (1.0 - tx) + h(ix + 1, iy + 1) * tx;
    top * (1.0 - ty) + bot * ty
}

/// Like `draw_poly`, but each corner has its own colour (blended across the face).
pub fn draw_poly_shaded(out: &mut GMesh, v: &[Vec3], cols: &[Color]) {
    let first = out.pos.len() as u32;
    for (&p, &c) in v.iter().zip(cols) {
        vertex(out, p, c);
    }
    out.fan_from(first);
}

/// Add a flat polygon in the world (for the cars and effects) to a mesh.
pub fn draw_poly(out: &mut GMesh, v: &[Vec3], col: Color) {
    let first = out.pos.len() as u32;
    for &p in v {
        vertex(out, p, col);
    }
    out.fan_from(first);
}

/// The striped tyre barriers along both sides of the road, built from their wear. Kept apart from
/// the rest of the road so they can be rebuilt on their own when cars batter them.
pub(super) fn build_barrier_mesh(
    road: &Road,
    th: &Theme,
    wear: &[Vec<Wear>; 2],
    plain: &mut Builder,
) {
    let at = |i: usize, off: f32, dh: f32| {
        let p = road.pos[i] + road.nrm[i] * off;
        vec3(p.x, p.y, road.h[i] + road.berm_lift(i, off.signum()) + dh)
    };
    let c = |r: u8, g: u8, b: u8| Color::from_rgba(r, g, b, 255);
    let shade = |col: Color, k: f32| {
        Color::new(
            (col.r * k).min(1.0),
            (col.g * k).min(1.0),
            (col.b * k).min(1.0),
            1.0,
        )
    };
    let widths = barrier_widths(road);
    let stacks = build_corner_stacks(road, th, plain);
    let big = big_walls(road);
    let segs = road.segment_count();
    let segs_n = road.n();
    for i in 0..segs {
        let j = road.seg_end(i);
        let (hi, hj) = (road.hw[i], road.hw[j]);
        if road.gap[i] || road.gap[j] {
            continue;
        }
        // Striped tyre barriers, a stripe every 16px.
        let stripe = if (i / 2) % 2 == 0 {
            c(th.stripe_a.0, th.stripe_a.1, th.stripe_a.2)
        } else {
            c(th.stripe_b.0, th.stripe_b.1, th.stripe_b.2)
        };
        // Each 8px segment is one tyre; alternate tyres sit a shade darker so the stack reads as
        // separate tyres rather than one smooth wall.
        let stripe = shade(stripe, if i % 2 == 0 { 1.0 } else { 0.92 });
        const RIDGE: f32 = 2.5; // how much the rounded top bulges above the wall's edges
        const SCUFF: f32 = 2.5; // height of the dark, scuffed band along the bottom
        let mix = |a: Color, b: Color, t: f32| {
            let t = t.clamp(0.0, 1.0);
            Color::new(
                a.r + (b.r - a.r) * t,
                a.g + (b.g - a.g) * t,
                a.b + (b.b - a.b) * t,
                1.0,
            )
        };
        for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let (wi, wj) = (widths[s][i], widths[s][j]);
            let open = road.pit_side[i] == side || road.pit_side[j] == side;
            if road.no_wall[i] || road.no_wall[j] || open {
                continue; // in the way of a jump or the pit lane
            }
            if road.open_edge[i][s] || road.open_edge[j][s] {
                continue; // a corner left open for cutting
            }
            // Barrier and fence stop at a corner's tyre stack: nothing runs through or past it.
            let near = |k: usize| {
                let d = (k + segs_n - i) % segs_n;
                d.min(segs_n - d) <= 1
            };
            if stacks.iter().any(|&(k, ks)| ks == s && near(k)) {
                continue;
            }
            if wi.max(wj) < 1.5 {
                // No tyre wall here (squeezed out between two stretches),
                // but the fence runs on without a break right up to the tyres, also round the
                // inside of a bend (only where the road edge itself folds back is it left out).
                let edge = |k: usize| road.pos[k] + road.nrm[k] * side * road.hw[k];
                let folds = (edge(j) - edge(i)).dot(road.pos[j] - road.pos[i]) <= 0.5;
                if !folds {
                    build_fence(road, th, i, j, side, (0.0, 0.0), &wear[s][i], plain);
                }
                continue;
            }
            if !(big[s][i] || big[s][j]) {
                build_fence(road, th, i, j, side, (0.0, 0.0), &wear[s][i], plain);
                continue;
            }
            // The fence runs on behind the tyre walls too, so it encloses the whole track
            // (bridge decks have no ground beside them for it to stand on).
            if road.span[i] <= 0.0 && road.span[j] <= 0.0 {
                build_fence(road, th, i, j, side, (wi, wj), &wear[s][i], plain);
            }
            let (we, wf) = (wear[s][i], wear[s][j]);
            // Crash damage reshapes each tyre: dents, leans, flattened and torn-off tops.
            let (pi_, ti, li) = wreck(i, s, we.damage, we.crush);
            let (pj_, tj, lj) = wreck(j, s, wf.damage, wf.crush);
            // The rounded top shrinks with a barrier squeezed narrower than usual (or torn).
            let ridge_i = RIDGE * (wi / BARRIER).clamp(0.3, 1.0) * (ti / WALL_H);
            let ridge_j = RIDGE * (wj / BARRIER).clamp(0.3, 1.0) * (tj / WALL_H);
            // Face: bottom edge, top edge; outer edge.
            let (abi, abj) = (side * (hi - pi_), side * (hj - pj_));
            let (ati, atj) = (abi - side * li, abj - side * lj);
            let (bi, bj) = (side * (hi + wi), side * (hj + wj));
            let (mi, mj) = ((ati + bi) * 0.5, (atj + bj) * 0.5);
            let face_in = 0.55 + 0.45 * (-side * (road.nrm[i].y)).max(0.0);
            let face_out = 0.45 + 0.4 * (side * (road.nrm[i].y)).max(0.0);

            // Wear on the paint: crashes scuff it grey and dark, the road's dirt stains it.
            let worn = |col: Color, w: &Wear| {
                let d = (w.damage + 0.2 * w.crush).min(1.0);
                let scuffed = mix(col, c(70, 68, 66), 0.25 * d);
                shade(scuffed, 1.0 - 0.08 * d)
            };
            let dirty = |col: Color, w: &Wear, k: f32| {
                let (r, g, b) = w.dirt_col;
                mix(col, Color::new(r, g, b, 1.0), (w.dirt * k).min(0.95))
            };
            let base_i = worn(stripe, &we);
            let base_j = worn(stripe, &wf);

            // Rubber marks and shadow where the tyres meet the road (and the dirt thrown up).
            let band = |col: Color, w: &Wear, k: f32| dirty(shade(col, face_in * 0.45), w, k);
            draw_poly_shaded(
                &mut plain.mesh,
                &[
                    at(i, abi, 0.0),
                    at(j, abj, 0.0),
                    at(j, abj, SCUFF),
                    at(i, abi, SCUFF),
                ],
                &[
                    band(base_i, &we, 1.0),
                    band(base_j, &wf, 1.0),
                    band(base_j, &wf, 0.8),
                    band(base_i, &we, 0.8),
                ],
            );
            // The face itself: dirt is thickest at the bottom and thins out going up.
            draw_poly_shaded(
                &mut plain.mesh,
                &[
                    at(i, abi, SCUFF),
                    at(j, abj, SCUFF),
                    at(j, atj, tj),
                    at(i, ati, ti),
                ],
                &[
                    dirty(shade(base_i, face_in), &we, 0.8),
                    dirty(shade(base_j, face_in), &wf, 0.8),
                    dirty(shade(base_j, face_in), &wf, 0.12),
                    dirty(shade(base_i, face_in), &we, 0.12),
                ],
            );
            // Rounded top: two faces meeting at a ridge, each lit by the way it faces (and
            // dusted with dirt).
            for (pi, pj, qi, qj, up) in [(ati, atj, mi, mj, true), (mi, mj, bi, bj, false)] {
                let (z0i, z1i, z0j, z1j) = if up {
                    (ti, ti + ridge_i, tj, tj + ridge_j)
                } else {
                    (ti + ridge_i, ti, tj + ridge_j, tj)
                };
                let face = [
                    at(i, pi, z0i),
                    at(i, qi, z1i),
                    at(j, qj, z1j),
                    at(j, pj, z0j),
                ];
                let k = lighting((face[1] - face[0]).cross(face[3] - face[0]));
                draw_poly_shaded(
                    &mut plain.mesh,
                    &face,
                    &[
                        dirty(shade(base_i, k), &we, 0.18),
                        dirty(shade(base_i, k), &we, 0.18),
                        dirty(shade(base_j, k), &wf, 0.18),
                        dirty(shade(base_j, k), &wf, 0.18),
                    ],
                );
            }
            // The outer face reaches below the land so it always meets the ground.
            // (a bridge deck is a slab hanging in the air, not a solid embankment)
            let deep = |k: usize| -8.0 - (road.lift[k] - road.span[k]) - road.span[k].min(8.0);
            plain.poly(
                &[
                    at(i, bi, deep(i)),
                    at(j, bj, deep(j)),
                    at(j, bj, tj),
                    at(i, bi, ti),
                ],
                shade(base_i, face_out),
            );

            // A point on this tyre's inner face, `u` of the way from sample i to j, height z
            // (just in front of the face so it shows over it).
            let face_pt = |u: f32, z: f32| {
                let f = |ab: f32, at_: f32, top: f32| {
                    let t = ((z - SCUFF) / (top - SCUFF).max(0.5)).clamp(0.0, 1.0);
                    ab + (at_ - ab) * t - side * 0.5
                };
                let pa = road.pos[i] + road.nrm[i] * f(abi, ati, ti);
                let pb = road.pos[j] + road.nrm[j] * f(abj, atj, tj);
                let p = pa + (pb - pa) * u;
                let (li, lj) = (road.berm_lift(i, side), road.berm_lift(j, side));
                let lift = li + (lj - li) * u;
                vec3(p.x, p.y, road.h[i] + (road.h[j] - road.h[i]) * u + lift + z)
            };
            // Scrapes: rubber streaks, bare scuffs and paint swapped from cars that hit it.
            let dmg = we.damage.max(wf.damage);
            let crush = we.crush.max(wf.crush);
            if dmg + crush > 0.2 {
                let count = (dmg * 2.4 + crush * 7.0 + hash01(i, 61 + s)) as usize;
                for m in 0..count {
                    let hh = |salt: usize| hash01(i * 7 + m, salt + 29 * s);
                    let u0 = hh(1) * 0.5;
                    let u1 = (u0 + 0.3 + 0.5 * hh(2)).min(1.0);
                    let top = ti.min(tj);
                    if top < SCUFF + 1.2 {
                        continue;
                    }
                    let z0 = SCUFF + 0.4 + hh(3) * (top - SCUFF - 1.0);
                    let z1 = (z0 + (hh(4) - 0.5) * 2.0).clamp(SCUFF + 0.3, top - 0.3);
                    let th = 0.3 + 0.6 * hh(5);
                    let col = {
                        let r = hh(6);
                        if r < 0.45 {
                            Color::new(0.04, 0.04, 0.05, 0.85)
                        } else if r < 0.7 {
                            mix(stripe, Color::new(0.95, 0.95, 0.95, 1.0), 0.6)
                        } else {
                            let pal = [
                                (0.85, 0.12, 0.1),
                                (0.15, 0.35, 0.85),
                                (0.95, 0.8, 0.15),
                                (0.2, 0.7, 0.3),
                                (0.9, 0.9, 0.92),
                            ];
                            let (r, g, b) = pal[(hh(7) * 5.0) as usize % 5];
                            Color::new(r, g, b, 1.0)
                        }
                    };
                    plain.poly(
                        &[
                            face_pt(u0, z0 - th * 0.5),
                            face_pt(u1, z1 - th * 0.5),
                            face_pt(u1, z1 + th * 0.5),
                            face_pt(u0, z0 + th * 0.5),
                        ],
                        col,
                    );
                }
            }
            // Dirt splatters, thickest low down.
            let dirt = we.dirt.max(wf.dirt);
            if dirt > 0.15 {
                let count = (dirt * 3.2 + hash01(i, 83 + s)) as usize;
                let (r, g, b) = we.dirt_col;
                for m in 0..count {
                    let hh = |salt: usize| hash01(i * 11 + m, salt + 37 * s);
                    let top = ti.min(tj);
                    if top < SCUFF + 1.0 {
                        continue;
                    }
                    let u = 0.15 + 0.7 * hh(1);
                    let low = hh(2) * hh(3);
                    let z = SCUFF + low * (top - SCUFF - 0.6) * (0.4 + 0.6 * dirt);
                    let rad = (0.5 + 1.1 * hh(4)) * (0.5 + 0.7 * dirt);
                    let k = 0.75 + 0.35 * hh(5);
                    let blot: Vec<Vec3> = (0..5)
                        .map(|q| {
                            let a = q as f32 * std::f32::consts::TAU / 5.0;
                            let rr = rad * (0.6 + 0.8 * hash01(i * 5 + q, m + 53));
                            face_pt(
                                (u + rr * a.cos() / (STEP * 1.0)).clamp(0.0, 1.0),
                                (z + rr * a.sin() * 0.8).max(SCUFF + 0.1),
                            )
                        })
                        .collect();
                    plain.poly(&blot, Color::new(r * k, g * k, b * k, 1.0));
                }
            }
        }
    }
}

/// A small wooden fence on one side of road segment `i`..`j` (two rails and a post every other
/// segment), standing just outside the road edge where the tyre wall would start (`behind` moves
/// it further out, to stand behind a tyre wall). Cars still
/// stop at the same line (`Track::constrain`); it is only lower and slimmer to look at.
fn build_fence(
    road: &Road,
    th: &Theme,
    i: usize,
    j: usize,
    side: f32,
    behind: (f32, f32),
    wear: &Wear,
    plain: &mut Builder,
) {
    const THICK: f32 = 2.0;
    const RAILS: [(f32, f32); 2] = [(1.6, 2.9), (3.7, 5.0)];
    const POST_H: f32 = 5.8;
    let (hi, hj) = (road.hw[i] + behind.0, road.hw[j] + behind.1);
    let at = |u: f32, o: f32, dh: f32| {
        let (a, b) = (hi + o, hj + o);
        let pi = road.pos[i] + road.nrm[i] * side * a;
        let pj = road.pos[j] + road.nrm[j] * side * b;
        let p = pi + (pj - pi) * u;
        let (li, lj) = (road.berm_lift(i, side), road.berm_lift(j, side));
        let lift = li + (lj - li) * u;
        vec3(p.x, p.y, road.h[i] + (road.h[j] - road.h[i]) * u + lift + dh)
    };
    // The barrier's own stripes: same theme colours, same pattern along the road.
    let s = if (i / 2) % 2 == 0 {
        th.stripe_a
    } else {
        th.stripe_b
    };
    let (sr, sg, sb_) = (s.0 as f32 / 255.0, s.1 as f32 / 255.0, s.2 as f32 / 255.0);
    let tone = if i % 2 == 0 { 1.0 } else { 0.92 };
    let col = |k: f32| {
        let k = k * tone;
        let (r, g, b) = ((sr * k).min(1.0), (sg * k).min(1.0), (sb_ * k).min(1.0));
        let (dr, dg, db) = wear.dirt_col;
        let m = (wear.dirt * 0.3).min(0.4);
        Color::new(
            r + (dr * k - r) * m,
            g + (dg * k - g) * m,
            b + (db * k - b) * m,
            1.0,
        )
    };
    let face_in = 0.55 + 0.45 * (-side * road.nrm[i].y).max(0.0);
    let face_out = 0.45 + 0.4 * (side * road.nrm[i].y).max(0.0);
    for (z0, z1) in RAILS {
        let q = |u0: f32, u1: f32, o0: f32, o1: f32, a: f32, b: f32| {
            [at(u0, o0, a), at(u1, o1, a), at(u1, o1, b), at(u0, o0, b)]
        };
        plain.poly(&q(0.0, 1.0, 0.0, 0.0, z0, z1), col(face_in)); // inner face
        plain.poly(&q(0.0, 1.0, THICK, THICK, z0, z1), col(face_out)); // outer face
        plain.poly(
            &[
                at(0.0, 0.0, z1),
                at(1.0, 0.0, z1),
                at(1.0, THICK, z1),
                at(0.0, THICK, z1),
            ],
            col(1.1),
        ); // top
    }
    if i % 2 == 0 {
        // Post: a slim square column, slightly proud of the rails.
        let (u0, u1, o0, o1) = (0.0, 0.25, -0.4, THICK + 0.4);
        let mut face = |a: [f32; 2], b: [f32; 2], k: f32| {
            plain.poly(
                &[
                    at(a[0], a[1], 0.0),
                    at(b[0], b[1], 0.0),
                    at(b[0], b[1], POST_H),
                    at(a[0], a[1], POST_H),
                ],
                col(k),
            );
        };
        face([u0, o0], [u1, o0], face_in);
        face([u0, o1], [u1, o1], face_out);
        face([u1, o0], [u1, o1], 0.85);
        plain.poly(
            &[
                at(u0, o0, POST_H),
                at(u1, o0, POST_H),
                at(u1, o1, POST_H),
                at(u0, o1, POST_H),
            ],
            col(1.15),
        );
    }
}

/// Radius of a corner's tyre stack.
const STACK_R: f32 = 8.0;

/// A tight bend's inside: `(first sample, length, side, middle sample)` of each run of samples
/// where side `s` is on the inside of a bend tighter than `TIGHT`, away from crossings, pit lane
/// and raised road. Each such corner is either given a tyre stack or left open for cars to cut.
fn corner_runs(road: &Road) -> Vec<(usize, usize, usize, usize)> {
    const TIGHT: f32 = 90.0; // bends tighter than this radius count as corners
    let n = road.n();
    let inner = |i: usize, s: usize| {
        let side = if s == 0 { -1.0f32 } else { 1.0 };
        let (a, b, c) = (road.pos[(i + n - 1) % n], road.pos[i], road.pos[(i + 1) % n]);
        let bend = a + c - 2.0 * b;
        bend.length() > 1e-3
            && bend.dot(road.nrm[i] * side) > 0.0
            && c.distance(b).powi(2) / bend.length() < TIGHT
    };
    let mut out = vec![];
    for s in 0..2 {
        for start in 0..n {
            if !inner(start, s) || inner((start + n - 1) % n, s) {
                continue;
            }
            let len = (0..n).take_while(|k| inner((start + k) % n, s)).count();
            let i = (start + len / 2) % n;
            if len < 8
                || len >= n
                || road.gap[i]
                || road.no_wall[i]
                || road.pit_side[i] != 0.0
                || road.span[i] != 0.0
                || road.lift[i] != 0.0
                || road.crest[i]
                || road.rolling[i]
                || road.cross.is_some_and(|x| x.distance(road.pos[i]) < 300.0)
            {
                continue;
            }
            out.push((start, len, s, i));
        }
    }
    out
}

/// Which corners get a tyre stack (the rest of the loose-ground ones are left open).
fn has_stack(start: usize, s: usize) -> bool {
    hash01(start, 91 + s) < 0.5
}

/// Per sample, `[left, right]`: the inside of a tight bend on loose ground that has no tyre stack.
/// There the barrier and fence are left out and the ground is dirt, so cars may cut the corner
/// a little (`Track::constrain`). Racetracks (paved stretches) keep their walls.
pub(super) fn cut_corners(road: &Road) -> Vec<[bool; 2]> {
    let n = road.n();
    let mut out = vec![[false; 2]; n];
    for (start, len, s, mid) in corner_runs(road) {
        if has_stack(start, s) || road.surface[mid].is_paved() {
            continue;
        }
        // A little spread, so the cut-off has no stubs left at its ends.
        for k in 0..len + 4 {
            out[(start + n + k - 2) % n][s] = true;
        }
    }
    out
}

/// Corner tyre stacks: on some tight bends one column of three black tyres stands at the
/// innermost point of the corner, on the road edge. The barrier and fence from both sides lead up
/// to it and stop there (see `build_barrier_mesh`). Returns the (road sample, side) of each stack.
fn build_corner_stacks(road: &Road, th: &Theme, plain: &mut Builder) -> Vec<(usize, usize)> {
    const TYRES: usize = 3;
    const H: f32 = 6.0;
    const SIDES: usize = 10;
    let mut placed = vec![];
    if th.paved {
        return placed; // racetracks keep their walls
    }
    let n = road.n();
    for (start, _, s, i) in corner_runs(road) {
        let side = if s == 0 { -1.0f32 } else { 1.0 };
        {
            if !has_stack(start, s) {
                continue;
            }
            // Standing on the road edge, where the barrier's face would be.
            let off = road.hw[i] + STACK_R;
            let ctr = road.pos[i] + road.nrm[i] * side * off;
            // Not on or under another stretch of road.
            let clear = (0..n).all(|j| {
                let gap = (i as i32 - j as i32).unsigned_abs() as usize;
                gap.min(n - gap) < 60 || road.pos[j].distance(ctr) > road.hw[j] + STACK_R + 6.0
            });
            if !clear {
                continue;
            }
            placed.push((i, s));
            for t in 0..TYRES {
                let z0 = road.h[i] + road.berm_lift(i, side) + t as f32 * H;
                let col = if (t + i) % 2 == 0 {
                    Color::from_rgba(30, 30, 33, 255)
                } else {
                    Color::from_rgba(22, 22, 24, 255)
                };
                for k in 0..SIDES {
                    let a0 = std::f32::consts::TAU * k as f32 / SIDES as f32;
                    let a1 = std::f32::consts::TAU * (k + 1) as f32 / SIDES as f32;
                    let p0 = ctr + Vec2::from_angle(a0) * STACK_R;
                    let p1 = ctr + Vec2::from_angle(a1) * STACK_R;
                    let am = (a0 + a1) * 0.5;
                    // Lit like the ground: faces turned to the south-west catch the light.
                    let lit = 0.7 + 0.3 * (-am.cos() * 0.5 - am.sin() * 0.6).max(0.0);
                    let col = Color::new(col.r * lit, col.g * lit, col.b * lit, 1.0);
                    plain.poly(
                        &[
                            vec3(p0.x, p0.y, z0),
                            vec3(p1.x, p1.y, z0),
                            vec3(p1.x, p1.y, z0 + H),
                            vec3(p0.x, p0.y, z0 + H),
                        ],
                        col,
                    );
                }
                let ring = |r: f32, z: f32| -> Vec<Vec3> {
                    (0..SIDES)
                        .map(|k| {
                            let a = std::f32::consts::TAU * k as f32 / SIDES as f32;
                            let p = ctr + Vec2::from_angle(a) * r;
                            vec3(p.x, p.y, z)
                        })
                        .collect()
                };
                plain.poly(&ring(STACK_R, z0 + H), Color::new(0.16, 0.16, 0.17, 1.0));
                if t + 1 == TYRES {
                    plain.poly(&ring(STACK_R * 0.45, z0 + H + 0.2), Color::new(0.05, 0.05, 0.05, 1.0));
                }
            }
        }
    }
    placed
}

/// Short north-south road through a bench jump trench or under a bench bridge deck.
///
/// Long enough to come out both sides of the east-west road, not a full vertical road.
#[cfg(feature = "bench")]
pub(super) fn draw_bench_crossings(road: &Road, textured: &mut Builder) {
    if !road.open {
        return;
    }
    let half_len = ROAD_HALF + 80.0;
    let hw = ROAD_HALF;
    for (c, z) in crossing_floors(road) {
        let n = ((2.0 * half_len) / STEP).ceil() as usize;
        for k in 0..n {
            let y0 = c.y - half_len + 2.0 * half_len * k as f32 / n as f32;
            let y1 = c.y - half_len + 2.0 * half_len * (k + 1) as f32 / n as f32;
            let q = [
                vec3(c.x - hw, y0, z),
                vec3(c.x + hw, y0, z),
                vec3(c.x + hw, y1, z),
                vec3(c.x - hw, y1, z),
            ];
            let lit = lighting((q[3] - q[0]).cross(q[1] - q[0]));
            textured.poly(&q, Color::new(lit, lit, lit, 1.0));
        }
    }
}

/// Centre and floor height of each jump trench and bridge deck on this strip.
#[cfg(feature = "bench")]
fn crossing_floors(road: &Road) -> Vec<(Vec2, f32)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < road.n() {
        if road.gap[i] {
            let start = i;
            while i < road.n() && road.gap[i] {
                i += 1;
            }
            let mid = (start + i - 1) / 2;
            out.push((road.pos[mid], road.h[mid]));
        } else if road.span[i] > 0.0 {
            let start = i;
            while i < road.n() && road.span[i] > 0.0 {
                i += 1;
            }
            let mid = (start + i - 1) / 2;
            out.push((road.pos[mid], road.h[mid] - road.span[mid]));
        } else {
            i += 1;
        }
    }
    out
}
