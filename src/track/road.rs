//! The road as one smooth ribbon: centre line, heights, banking, puddles and lookup.

use super::*;

/// Tallest mound added to the road's height.
pub(super) const MOUND_H_MAX: f32 = 48.0;

/// A puddle lying on the road: an ellipse (`rx` along the road, `ry` across it) at height `z`.
pub(super) struct Puddle {
    pub(super) c: Vec2,
    pub(super) dir: Vec2,
    pub(super) rx: f32,
    pub(super) ry: f32,
    pub(super) z: f32,
}
/// Spacing of the road's sample points (pixels).
pub(super) const STEP: f32 = 8.0;
/// Size of the spatial-index buckets used for "what road is near here?" questions.
pub(super) const BUCKET: f32 = 64.0;

/// Spatial index over the road's segments (sample i to sample i+1).
pub(super) struct Buckets {
    pub(super) cols: i32,
    pub(super) rows: i32,
    pub(super) cells: Vec<Vec<usize>>,
}

impl Buckets {
    pub(super) fn new(pos: &[Vec2]) -> Self {
        // One spare ring of buckets round the map so slightly-outside points still work.
        let cols = (SCREEN_W / BUCKET).ceil() as i32 + 2;
        let rows = (SCREEN_H / BUCKET).ceil() as i32 + 2;
        let mut b = Buckets {
            cols,
            rows,
            cells: vec![vec![]; (cols * rows) as usize],
        };
        let n = pos.len();
        for i in 0..n {
            let (p, q) = (pos[i], pos[(i + 1) % n]);
            let (lo, hi) = (b.cell(p.min(q)), b.cell(p.max(q)));
            for cy in lo.1..=hi.1 {
                for cx in lo.0..=hi.0 {
                    b.cells[(cy * cols + cx) as usize].push(i);
                }
            }
        }
        b
    }

    pub(super) fn cell(&self, p: Vec2) -> (i32, i32) {
        (
            (((p.x + BUCKET) / BUCKET).floor() as i32).clamp(0, self.cols - 1),
            (((p.y + BUCKET) / BUCKET).floor() as i32).clamp(0, self.rows - 1),
        )
    }

    /// Every segment that might come within `r` of `p`.
    pub(super) fn near(&self, p: Vec2, r: f32, out: &mut Vec<usize>) {
        out.clear();
        let (lo, hi) = (self.cell(p - Vec2::splat(r)), self.cell(p + Vec2::splat(r)));
        for cy in lo.1..=hi.1 {
            for cx in lo.0..=hi.0 {
                out.extend_from_slice(&self.cells[(cy * self.cols + cx) as usize]);
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

/// The whole circuit as evenly spaced samples along one smooth closed centre line. Everything is
/// built from this: the road surface, the barriers, the land blending into it and the physics,
/// so they all agree with each other and there are no joins between pieces.
pub(super) struct Road {
    pub(super) pos: Vec<Vec2>,
    pub(super) nrm: Vec<Vec2>,
    pub(super) h: Vec<f32>,
    /// Which shape each sample came from, and how far along that shape it is.
    pub(super) part: Vec<usize>,
    pub(super) local: Vec<f32>,
    pub(super) surface: Vec<Surface>,
    pub(super) buckets: Buckets,
    /// Half-width of the road surface at each sample (it pinches and opens out along the lap).
    pub(super) hw: Vec<f32>,
    pub(super) puddles: Vec<Puddle>,
    /// Patches of thick mud on dirt stretches (slow the cars down).
    pub(super) mud: Vec<Puddle>,
    /// Where the road is raised into a mound (0 = flat); used to keep those stretches plain.
    pub(super) mound: Vec<f32>,
}

impl Road {
    pub(super) fn n(&self) -> usize {
        self.pos.len()
    }

    pub(super) fn hw_at(&self, i: usize, t: f32) -> f32 {
        self.hw[i] + (self.hw[(i + 1) % self.n()] - self.hw[i]) * t
    }

    /// Squared distance from `u`'s centre in units of its radii (< 1 is inside the water).
    pub(super) fn puddle_d2(u: &Puddle, p: Vec2) -> f32 {
        let q = p - u.c;
        let (a, b) = (q.dot(u.dir) / u.rx, q.dot(vec2(-u.dir.y, u.dir.x)) / u.ry);
        a * a + b * b
    }

    /// Water surface height if `p` is in a puddle.
    pub(super) fn puddle_at(&self, p: Vec2) -> Option<f32> {
        self.puddles
            .iter()
            .find(|u| Self::puddle_d2(u, p) < 1.0)
            .map(|u| u.z)
    }

    /// True if `p` is in a patch of mud.
    pub(super) fn in_mud(&self, p: Vec2) -> bool {
        self.mud.iter().any(|u| Self::puddle_d2(u, p) < 1.0)
    }

    /// How muddy the road is at `p`: 1 in a patch, fading out over its ragged rim.
    pub(super) fn mud_at(&self, p: Vec2) -> f32 {
        self.mud
            .iter()
            .map(|u| ((1.5 - Self::puddle_d2(u, p)) / 0.5).clamp(0.0, 1.0))
            .fold(0.0, f32::max)
    }

    /// How wet the road is at `p`: 1 in a puddle, fading to 0 at twice its size.
    pub(super) fn wetness(&self, p: Vec2) -> f32 {
        self.puddles
            .iter()
            .map(|u| ((4.0 - Self::puddle_d2(u, p)) / 3.0).clamp(0.0, 1.0))
            .fold(0.0, f32::max)
    }

    /// Closest point on segment `i`: (distance, t along the segment).
    pub(super) fn seg_dist(&self, p: Vec2, i: usize) -> (f32, f32) {
        let (a, b) = (self.pos[i], self.pos[(i + 1) % self.n()]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
        (p.distance(a + ab * t), t)
    }

    /// Nearest point on the centre line: (distance, segment, t). Searches the buckets round `p`
    /// first and only falls back to the whole loop when nothing is close.
    pub(super) fn nearest(&self, p: Vec2) -> (f32, usize, f32) {
        let mut cand = vec![];
        self.buckets.near(p, BUCKET, &mut cand);
        let mut best = (f32::MAX, 0, 0.0);
        for &i in &cand {
            let (d, t) = self.seg_dist(p, i);
            if d < best.0 {
                best = (d, i, t);
            }
        }
        if best.0 > BUCKET {
            for i in 0..self.n() {
                let (d, t) = self.seg_dist(p, i);
                if d < best.0 {
                    best = (d, i, t);
                }
            }
        }
        best
    }

    /// Like `nearest`, but only looks at the `span` segments either side of segment `hint`, so a
    /// point is never handed over to another part of the circuit that happens to run close by.
    pub(super) fn nearest_from(&self, p: Vec2, hint: usize, span: usize) -> (f32, usize, f32) {
        let n = self.n();
        let mut best = (f32::MAX, hint % n, 0.0);
        for k in 0..=2 * span {
            let i = (hint + n + k - span) % n;
            let (d, t) = self.seg_dist(p, i);
            if d < best.0 {
                best = (d, i, t);
            }
        }
        best
    }

    pub(super) fn lerp_h(&self, i: usize, t: f32) -> f32 {
        self.h[i] + (self.h[(i + 1) % self.n()] - self.h[i]) * t
    }

    pub(super) fn lerp_nrm(&self, i: usize, t: f32) -> Vec2 {
        (self.nrm[i] * (1.0 - t) + self.nrm[(i + 1) % self.n()] * t).normalize_or_zero()
    }

    /// Which shape a point on segment `i` belongs to, and how far along that shape it is.
    pub(super) fn part_at(&self, i: usize, t: f32) -> (usize, f32) {
        let j = (i + 1) % self.n();
        if self.part[i] == self.part[j] {
            (
                self.part[i],
                self.local[i] + (self.local[j] - self.local[i]) * t,
            )
        } else if t < 0.5 {
            (self.part[i], self.local[i] + STEP * t)
        } else {
            (self.part[j], (self.local[j] - STEP * (1.0 - t)).max(0.0))
        }
    }
}

/// Join all the shapes' centre lines, resample evenly, smooth out the joins between shapes and lay
/// the result on the land.
pub(super) fn build_road(parts: &[Part], land: &mut Land) -> Road {
    // 1. One dense polyline, remembering which shape each point came from.
    let mut dense: Vec<(Vec2, usize, f32)> = vec![];
    for (pi, part) in parts.iter().enumerate() {
        for (k, &p) in part.line.iter().enumerate() {
            if dense.last().is_some_and(|&(q, _, _)| q.distance(p) < 0.5) {
                continue;
            }
            dense.push((p, pi, part.cum[k]));
        }
    }
    if dense.len() > 2 && dense.last().is_some_and(|l| dense[0].0.distance(l.0) < 0.5) {
        dense.pop();
    }
    let m = dense.len();
    let mut dcum = vec![0.0f32];
    for k in 0..m {
        dcum.push(dcum[k] + dense[k].0.distance(dense[(k + 1) % m].0));
    }
    let total = dcum[m];

    // 2. Evenly spaced samples.
    let n = (total / STEP).round().max(8.0) as usize;
    let (mut pos, mut part, mut local) = (vec![], vec![], vec![]);
    let mut j = 0;
    for k in 0..n {
        let s = total * k as f32 / n as f32;
        while j + 1 < m && dcum[j + 1] < s {
            j += 1;
        }
        let (a, b) = (dense[j], dense[(j + 1) % m]);
        let seg = (dcum[j + 1] - dcum[j]).max(1e-4);
        let t = ((s - dcum[j]) / seg).clamp(0.0, 1.0);
        pos.push(a.0 + (b.0 - a.0) * t);
        if a.1 == b.1 {
            part.push(a.1);
            local.push(a.2 + (b.2 - a.2) * t);
        } else {
            // The segment crossing from one shape into the next belongs to the next one.
            part.push(b.1);
            local.push((b.2 - seg * (1.0 - t)).max(0.0));
        }
    }

    // 3. Start at the middle of the start straight (shape 0).
    let start = (0..n)
        .filter(|&k| part[k] == 0)
        .min_by(|&a, &b| (local[a] - 64.0).abs().total_cmp(&(local[b] - 64.0).abs()))
        .unwrap_or(0);
    pos.rotate_left(start);
    part.rotate_left(start);
    local.rotate_left(start);

    // 4. Gentle smoothing: rounds off the change in curvature where shapes meet, without
    //    noticeably moving the road.
    for _ in 0..12 {
        let old = pos.clone();
        for i in 0..n {
            pos[i] = old[i] * 0.5 + (old[(i + n - 1) % n] + old[(i + 1) % n]) * 0.25;
        }
    }
    let nrm: Vec<Vec2> = (0..n)
        .map(|i| {
            let d = (pos[(i + 1) % n] - pos[(i + n - 1) % n]).normalize();
            vec2(-d.y, d.x)
        })
        .collect();

    // 5. Heights: the ground under the road (averaged over a ring so little bumps do not matter),
    //    smoothed, then relaxed so that it is never too steep along the road and neighbouring
    //    stretches of road are never far apart in height.
    let ring = |c: Vec2| {
        let mut sum = land.natural(c);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::TAU / 8.0;
            sum += land.natural(c + vec2(a.cos(), a.sin()) * 40.0);
        }
        sum / 9.0
    };
    let mut h: Vec<f32> = pos.iter().map(|&p| ring(p).max(-2.0)).collect();
    for _ in 0..50 {
        let old = h.clone();
        for i in 0..n {
            h[i] = 0.5 * old[i] + 0.25 * (old[(i + n - 1) % n] + old[(i + 1) % n]);
        }
    }
    let buckets = Buckets::new(&pos);
    let mut pairs: Vec<(usize, usize, f32)> = vec![];
    let mut cand = vec![];
    for i in 0..n {
        buckets.near(pos[i], 180.0, &mut cand);
        for &j in &cand {
            let gap = (i as i32 - j as i32).unsigned_abs() as usize;
            let along = gap.min(n - gap) as f32 * STEP;
            let d = pos[i].distance(pos[j]);
            if j > i && along > 400.0 && d < 180.0 {
                pairs.push((i, j, d));
            }
        }
    }
    let relax = |h: &mut Vec<f32>, i: usize, j: usize, max: f32| {
        let d = h[j] - h[i];
        if d.abs() > max {
            let e = (d.abs() - max) * 0.5 * d.signum();
            h[i] += e;
            h[j] -= e;
        }
    };
    for _ in 0..80 {
        for i in 0..n {
            relax(&mut h, i, (i + 1) % n, 0.27 * STEP);
        }
        for &(i, j, d) in &pairs {
            relax(&mut h, i, j, 0.12 * d);
        }
    }
    // A final light smooth takes the corners off any kinks the limits left behind.
    for _ in 0..6 {
        let old = h.clone();
        for i in 0..n {
            h[i] = 0.5 * old[i] + 0.25 * (old[(i + n - 1) % n] + old[(i + 1) % n]);
        }
    }

    // 5b. The road must never dip down as it heads towards the back of the map: the view looks
    //     down from the front, so a stretch falling away from the camera is foreshortened and
    //     hidden behind its own near barrier. Wherever a step along the road moves backwards
    //     (or forwards) it may not drop (or climb); sideways steps are free. The two ends of a
    //     step that breaks this are pulled level, repeatedly, until none are left.
    for _ in 0..400 {
        let mut worst = 0.0f32;
        for i in 0..n {
            let j = (i + 1) % n;
            let d = pos[j] - pos[i];
            let back = -d.y / d.length().max(1e-4); // >0 heading to the back, <0 to the front
            if back.abs() < 0.2 {
                continue;
            }
            let rise = h[j] - h[i];
            if rise * back < 0.0 {
                h[i] += rise * 0.5;
                h[j] -= rise * 0.5;
                worst = worst.max(rise.abs());
            }
        }
        if worst < 0.01 {
            break;
        }
    }

    // 5c. Keep the road on screen: a stretch near the back of the map must not be lifted so high
    //     that it (or its barriers, or a ramp on it) rides off the top of the window. Rather than
    //     flattening those stretches (which would lay them edge-on to the camera), all heights
    //     (road and land alike) are scaled down together until everything fits.
    const TOP_MARGIN: f32 = 70.0;
    let mut fit = 1.0f32;
    for i in 0..n {
        let (sp, scale) = project(pos[i]);
        let ceiling = (sp.y - TOP_MARGIN) / scale - WALL_H - MOUND_H_MAX - 3.0;
        if h[i] > ceiling.max(1.0) {
            fit = fit.min(ceiling.max(1.0) / h[i]);
        }
    }
    for v in h.iter_mut() {
        *v *= fit;
    }
    land.scale = fit;

    // 6. Surface detail, added last so the smoothing above does not flatten it.
    //    a) Bumpy road: small random undulation along the whole lap.
    let mut bump: Vec<f32> = (0..n).map(|_| rand::gen_range(-1.0f32, 1.0)).collect();
    for _ in 0..3 {
        let old = bump.clone();
        for i in 0..n {
            bump[i] = 0.5 * old[i] + 0.25 * (old[(i + n - 1) % n] + old[(i + 1) % n]);
        }
    }
    let peak = bump.iter().fold(1e-4f32, |m, b| m.max(b.abs()));
    for i in 0..n {
        // Paved stretches are smooth; loose surfaces stay bumpy.
        let rough = if parts[part[i]].surface == Surface::Asphalt {
            0.0
        } else {
            1.6
        };
        h[i] += bump[i] / peak * rough;
    }

    //    b) Width: the road pinches in and opens out again along the lap.
    let lap_len = n as f32 * STEP;
    let (c1, c2) = (
        (lap_len / 520.0).round().max(2.0),
        (lap_len / 260.0).round().max(3.0),
    );
    let (p1, p2) = (
        rand::gen_range(0.0, std::f32::consts::TAU),
        rand::gen_range(0.0, std::f32::consts::TAU),
    );
    //       A few stretches open out much wider than normal (up to 1.55x ROAD_HALF).
    let wide: Vec<(usize, f32, f32)> = (0..rand::gen_range(3, 6))
        .map(|_| {
            (
                rand::gen_range(0, n),
                rand::gen_range(18.0f32, 40.0),
                rand::gen_range(0.4f32, 0.65),
            )
        })
        .collect();
    let hw: Vec<f32> = (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            let base =
                (0.82 + 0.14 * (c1 * a + p1).sin() + 0.08 * (c2 * a + p2).sin()).clamp(0.6, 1.0);
            let extra = wide
                .iter()
                .map(|&(c, r, amp)| {
                    let g = (i as i32 - c as i32).unsigned_abs() as usize;
                    amp * ease(1.0 - g.min(n - g) as f32 / r)
                })
                .fold(0.0, f32::max);
            ROAD_HALF * (base + extra).min(1.55)
        })
        .collect();

    //    c) Ramps: dirt ramps (slope up, sharp drop) across the road on long straight dirt runs
    //       well away from the start line, to be driven over.
    const MOUND_HALF: i32 = 20;
    let loose = |k: usize| matches!(parts[part[k]].surface, Surface::Dirt | Surface::Mud);
    let dir = |k: usize| (pos[(k + 4) % n] - pos[(k + n - 4) % n]).normalize_or_zero();
    let straight_run = |i: usize| {
        let d0 = dir(i);
        // Ramps are only ever driven horizontally across the screen (left or right), so the
        // profile is seen from the side; never on a stretch running up or down the screen.
        if d0.x.abs() < 0.8 {
            return false;
        }
        (0..=11).all(|s| {
            let k = (i + n + s * 5) % n; // from 0 to 55 samples ahead (the ramp spans 20 each way)
            let kb = (i + n - s * 4) % n; // and 44 behind, so no corner touches a ramp
            part[k] != 0
                && part[kb] != 0
                && loose(k)
                && loose(kb)
                && dir(k).dot(d0) > 0.998
                && dir(kb).dot(d0) > 0.998
        })
    };
    let mut order: Vec<usize> = (0..n).collect();
    for k in (1..n).rev() {
        order.swap(k, rand::gen_range(0, k + 1));
    }
    let mut starts: Vec<usize> = vec![];
    for i in order {
        let far = starts.iter().all(|&s| {
            let gap = (i as i32 - s as i32).unsigned_abs() as usize;
            gap.min(n - gap) > 40
        });
        if far && starts.len() < 9 && straight_run(i) {
            starts.push(i);
        }
    }
    let mut mound = vec![0.0f32; n];
    for &i in &starts {
        let height = rand::gen_range(MOUND_H_MAX * 0.6, MOUND_H_MAX);
        // A dirt ramp in the direction of travel: a long, steady slope up to a crest, then an
        // abrupt drop-off lip that throws cars into the air.
        const LIP: i32 = 3;
        for s in -MOUND_HALF..=MOUND_HALF {
            let idx = (i as i32 + s).rem_euclid(n as i32) as usize;
            let up = ((s + MOUND_HALF) as f32 / MOUND_HALF as f32).clamp(0.0, 1.0);
            let rise = up * up * (3.0 - 2.0 * up) * 0.35 + up * 0.65; // mostly linear, eased at the foot
            let drop = if s <= 0 {
                1.0
            } else {
                (1.0 - s as f32 / LIP as f32).max(0.0)
            };
            h[idx] += height * rise * drop;
            mound[idx] = 1.0;
        }
    }

    //    d) Puddles: flatten a short stretch of road and lay a pool of water on it, away from the
    //       mounds and the start line.
    let mut puddles: Vec<Puddle> = vec![];
    let mut centres: Vec<usize> = vec![];
    let mut tries: Vec<usize> = (0..n).collect();
    for k in (1..n).rev() {
        tries.swap(k, rand::gen_range(0, k + 1));
    }
    let gap = |a: usize, b: usize| {
        let g = (a as i32 - b as i32).unsigned_abs() as usize;
        g.min(n - g)
    };
    for i in tries {
        if puddles.len() >= 10 {
            break;
        }
        if part[i] == 0 || part[(i + 12) % n] == 0 || part[(i + n - 12) % n] == 0 {
            continue;
        }
        if !(loose(i) && loose((i + 12) % n) && loose((i + n - 12) % n)) {
            continue;
        }
        if starts.iter().any(|&s| gap(i, s) < 24) || centres.iter().any(|&c| gap(i, c) < 28) {
            continue;
        }
        let ry = rand::gen_range(14.0f32, 20.0).min(hw[i] * 0.5);
        let reach = hw[i] - 12.0 - ry;
        if reach < 0.0 {
            continue;
        }
        let off = rand::gen_range(-reach, reach);
        let tangent = vec2(nrm[i].y, -nrm[i].x);
        let zc = h[i];
        for k in -9i32..=9 {
            let idx = (i as i32 + k).rem_euclid(n as i32) as usize;
            let w = if k.abs() <= 4 {
                1.0
            } else {
                1.0 - (k.abs() - 4) as f32 / 5.0
            };
            h[idx] += (zc - h[idx]) * w;
        }
        puddles.push(Puddle {
            c: pos[i] + nrm[i] * off,
            dir: tangent,
            rx: rand::gen_range(24.0, 34.0),
            ry,
            z: zc + 0.9,
        });
        centres.push(i);
    }

    //    e) Mud: wide, ragged patches of thick mud on dirt and mud stretches, clear of the mounds
    //       and puddles.
    let mut mud: Vec<Puddle> = vec![];
    let mut tries: Vec<usize> = (0..n).collect();
    for k in (1..n).rev() {
        tries.swap(k, rand::gen_range(0, k + 1));
    }
    for i in tries {
        if mud.len() >= 10 {
            break;
        }
        if part[i] == 0 || part[(i + 14) % n] == 0 || part[(i + n - 14) % n] == 0 {
            continue;
        }
        if !(loose(i) && loose((i + 14) % n) && loose((i + n - 14) % n)) {
            continue;
        }
        if starts.iter().any(|&s| gap(i, s) < 28)
            || centres.iter().any(|&c| gap(i, c) < 24)
            || mud.iter().any(|m| m.c.distance(pos[i]) < 90.0)
        {
            continue;
        }
        let ry = (hw[i] * rand::gen_range(0.6f32, 0.95)).max(16.0);
        let off = rand::gen_range(-0.3f32, 0.3) * hw[i];
        let tangent = vec2(nrm[i].y, -nrm[i].x);
        mud.push(Puddle {
            c: pos[i] + nrm[i] * off,
            dir: tangent,
            rx: rand::gen_range(32.0, 56.0),
            ry,
            z: h[i],
        });
    }

    let surface = part.iter().map(|&p| parts[p].surface).collect();
    Road {
        pos,
        nrm,
        h,
        part,
        local,
        surface,
        buckets,
        hw,
        puddles,
        mud,
        mound,
    }
}
