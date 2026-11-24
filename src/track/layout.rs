//! The circuit layout: a random loop of grid cells, covered with a library of road shapes.

use super::*;

//
// A pattern says: "when the loop passes through these cells (entering heading East), it can be
// replaced by this road shape". Patterns are written for one orientation; the generator tries
// every rotation and mirror image. Coordinates are in cell units, origin at the top-left of the
// first cell, y pointing down. `extra` cells are empty cells the shape also needs (inside a bend).

pub(super) struct Pattern {
    pub(super) name: &'static str,
    pub(super) cells: &'static [(i32, i32)],
    /// Heading when leaving the last cell (0 = E, 1 = S, 2 = W, 3 = N).
    pub(super) exit: usize,
    pub(super) extra: &'static [(i32, i32)],
    pub(super) line: fn() -> Vec<Vec2>,
    /// How much the generator likes this shape when comparing candidate maps.
    pub(super) weight: usize,
    pub(super) style: Style,
}

use std::f32::consts::FRAC_PI_2;

/// Wide sweeper: a 90 degree right turn with a radius of 1.5 cells, over a 2x2 block.
pub(super) fn sweeper_line() -> Vec<Vec2> {
    (0..=18)
        .map(|k| {
            let a = -FRAC_PI_2 + k as f32 / 18.0 * FRAC_PI_2;
            vec2(1.5 * a.cos(), 2.0 + 1.5 * a.sin())
        })
        .collect()
}

/// Smooth chicane: shifts the road one cell sideways over three cells (two long opposite bends).
pub(super) fn chicane_line() -> Vec<Vec2> {
    let r = 2.5f32;
    let first: Vec<Vec2> = (0..=10)
        .map(|k| {
            let x = 1.5 * k as f32 / 10.0;
            vec2(x, 3.0 - (r * r - x * x).sqrt())
        })
        .collect();
    let mut line = first.clone();
    for p in first.iter().rev().skip(1) {
        line.push(vec2(3.0 - p.x, 2.0 - p.y));
    }
    line
}

/// Wide hairpin: a 180 degree turn of radius 1 cell that sends the road back two cells over.
pub(super) fn hairpin_line() -> Vec<Vec2> {
    let mut line = vec![vec2(0.0, 0.5), vec2(1.0, 0.5)];
    for k in 1..=20 {
        let a = -FRAC_PI_2 + k as f32 / 20.0 * 2.0 * FRAC_PI_2;
        line.push(vec2(1.0 + a.cos(), 1.5 + a.sin()));
    }
    line.push(vec2(0.0, 2.5));
    line
}

/// Round off the corners of a polyline with small curves, each starting at most `reach` before
/// the corner (and never more than halfway along a side), so angled roads still flow.
pub(super) fn rounded(pts: &[Vec2], reach: f32) -> Vec<Vec2> {
    let mut out = vec![pts[0]];
    for w in pts.windows(3) {
        let (a, b, c) = (w[0], w[1], w[2]);
        let t = reach.min(a.distance(b) * 0.5).min(b.distance(c) * 0.5);
        let (p, q) = (b + (a - b).normalize() * t, b + (c - b).normalize() * t);
        for k in 0..=8 {
            let s = k as f32 / 8.0;
            out.push(p * ((1.0 - s) * (1.0 - s)) + b * (2.0 * s * (1.0 - s)) + q * (s * s));
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// Dogleg: like the chicane, but the road cuts across at 45 degrees between two straight bits.
pub(super) fn dogleg_line() -> Vec<Vec2> {
    rounded(
        &[
            vec2(0.0, 0.5),
            vec2(1.0, 0.5),
            vec2(2.0, 1.5),
            vec2(3.0, 1.5),
        ],
        0.5,
    )
}

/// Chamfer: a 90 degree turn taken as two 45 degree bends with a diagonal between them.
pub(super) fn chamfer_line() -> Vec<Vec2> {
    rounded(
        &[
            vec2(0.0, 0.5),
            vec2(0.55, 0.5),
            vec2(1.5, 1.45),
            vec2(1.5, 2.0),
        ],
        0.5,
    )
}

/// Long straights: the road runs dead straight through several cells in a row.
pub(super) fn straight3_line() -> Vec<Vec2> {
    vec![vec2(0.0, 0.5), vec2(1.5, 0.5), vec2(3.0, 0.5)]
}

pub(super) fn straight4_line() -> Vec<Vec2> {
    vec![vec2(0.0, 0.5), vec2(2.0, 0.5), vec2(4.0, 0.5)]
}

/// Grand sweeper: a long 90 degree right turn of radius 2 cells over a 3x3 block (like the big
/// flowing corners at Laguna Seca or Phoenix).
pub(super) fn grand_sweeper_line() -> Vec<Vec2> {
    let mut line = vec![vec2(0.0, 0.5)];
    line.extend((0..=24).map(|k| {
        let a = -FRAC_PI_2 + k as f32 / 24.0 * FRAC_PI_2;
        vec2(0.5 + 2.0 * a.cos(), 2.5 + 2.0 * a.sin())
    }));
    line.push(vec2(2.5, 3.0));
    line
}

/// Long esses: a gentle smoothstep that moves the road one cell sideways over five cells, the
/// flowing left-right of a road course rather than a sharp chicane.
pub(super) fn esses_line() -> Vec<Vec2> {
    (0..=30)
        .map(|k| {
            let s = k as f32 / 30.0;
            vec2(5.0 * s, 0.5 + s * s * (3.0 - 2.0 * s))
        })
        .collect()
}

/// Horseshoe: a wide 180 degree turn of radius 1.5 cells over a 3x4 block, sending the road back
/// three cells over (the big loops of Mid-Ohio or Road America).
pub(super) fn horseshoe_line() -> Vec<Vec2> {
    let mut line = vec![vec2(0.0, 0.5), vec2(1.0, 0.5)];
    for k in 1..=28 {
        let a = -FRAC_PI_2 + k as f32 / 28.0 * 2.0 * FRAC_PI_2;
        line.push(vec2(1.0 + 1.5 * a.cos(), 2.0 + 1.5 * a.sin()));
    }
    line.push(vec2(0.0, 3.5));
    line
}

pub(super) const PATTERNS: [Pattern; 10] = [
    Pattern {
        name: "grand sweeper",
        cells: &[(0, 0), (1, 0), (2, 0), (2, 1), (2, 2)],
        exit: 1,
        extra: &[(0, 1), (1, 1), (0, 2), (1, 2)],
        line: grand_sweeper_line,
        weight: 2,
        style: Style::Plain,
    },
    Pattern {
        name: "esses",
        cells: &[(0, 0), (1, 0), (2, 0), (2, 1), (3, 1), (4, 1)],
        exit: 0,
        extra: &[(0, 1), (1, 1), (3, 0), (4, 0)],
        line: esses_line,
        weight: 2,
        style: Style::Plain,
    },
    Pattern {
        name: "horseshoe",
        cells: &[
            (0, 0),
            (1, 0),
            (2, 0),
            (2, 1),
            (2, 2),
            (2, 3),
            (1, 3),
            (0, 3),
        ],
        exit: 2,
        extra: &[(0, 1), (1, 1), (0, 2), (1, 2)],
        line: horseshoe_line,
        weight: 4,
        style: Style::Plain,
    },
    Pattern {
        name: "dogleg",
        cells: &[(0, 0), (1, 0), (1, 1), (2, 1)],
        exit: 0,
        extra: &[(0, 1), (2, 0)],
        line: dogleg_line,
        weight: 2,
        style: Style::Plain,
    },
    Pattern {
        name: "chamfer",
        cells: &[(0, 0), (1, 0), (1, 1)],
        exit: 1,
        extra: &[(0, 1)],
        line: chamfer_line,
        weight: 1,
        style: Style::Plain,
    },
    Pattern {
        name: "sweeper",
        cells: &[(0, 0), (1, 0), (1, 1)],
        exit: 1,
        extra: &[(0, 1)],
        line: sweeper_line,
        weight: 1,
        style: Style::Plain,
    },
    Pattern {
        name: "chicane",
        cells: &[(0, 0), (1, 0), (1, 1), (2, 1)],
        exit: 0,
        extra: &[(0, 1), (2, 0)],
        line: chicane_line,
        weight: 2,
        style: Style::Plain,
    },
    Pattern {
        name: "hairpin",
        cells: &[(0, 0), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2)],
        exit: 2,
        extra: &[(0, 1), (1, 1)],
        line: hairpin_line,
        weight: 3,
        style: Style::Plain,
    },
    Pattern {
        name: "chevron straight",
        cells: &[(0, 0), (1, 0), (2, 0)],
        exit: 0,
        extra: &[],
        line: straight3_line,
        weight: 1,
        style: Style::Chevrons,
    },
    Pattern {
        name: "long straight",
        cells: &[(0, 0), (1, 0), (2, 0), (3, 0)],
        exit: 0,
        extra: &[],
        line: straight4_line,
        weight: 1,
        style: Style::Plain,
    },
];

/// Mirror (flip top/bottom) then rotate clockwise by `rot` quarter turns.
pub(super) fn xform_vec(v: Vec2, mirror: bool, rot: usize) -> Vec2 {
    let mut v = if mirror { vec2(v.x, -v.y) } else { v };
    for _ in 0..rot {
        v = vec2(-v.y, v.x);
    }
    v
}

pub(super) fn xform_cell(c: (i32, i32), mirror: bool, rot: usize) -> (i32, i32) {
    let v = xform_vec(vec2(c.0 as f32, c.1 as f32), mirror, rot);
    (v.x.round() as i32, v.y.round() as i32)
}

pub(super) fn xform_dir(d: usize, mirror: bool, rot: usize) -> usize {
    let d = if mirror { [0, 3, 2, 1][d] } else { d };
    (d + rot) % 4
}

pub(super) fn in_bounds(c: (i32, i32)) -> bool {
    c.0 >= 0 && c.1 >= 0 && c.0 < COLS as i32 && c.1 < ROWS as i32
}

/// Does the loop, starting at index `i`, follow this pattern in the given orientation?
pub(super) fn matches(
    pat: &Pattern,
    mirror: bool,
    rot: usize,
    path: &[(i32, i32)],
    i: usize,
) -> bool {
    let n = path.len();
    let len = pat.cells.len();
    let c0 = path[i];
    let cells_ok = pat.cells.iter().enumerate().all(|(k, &c)| {
        let o = xform_cell(c, mirror, rot);
        path[(i + k) % n] == (c0.0 + o.0, c0.1 + o.1)
    });
    cells_ok
        && dir_of(path[(i + n - 1) % n], c0) == xform_dir(0, mirror, rot)
        && dir_of(path[(i + len - 1) % n], path[(i + len) % n]) == xform_dir(pat.exit, mirror, rot)
}

pub(super) enum Entry {
    Single(usize),
    Multi {
        pat: usize,
        mirror: bool,
        rot: usize,
        at: usize,
    },
}

/// Replace runs of simple pieces with bigger shapes wherever one fits and there is room.
/// Returns the sequence of shapes around the loop and a score (how fancy the result is).
/// Only the bend shapes named in `shapes` (the map theme's) are used, plus any straights.
pub(super) fn plan(path: &[(i32, i32)], shapes: &[&str], zigzag: bool) -> (Vec<Entry>, usize) {
    let n = path.len();
    let mut member = vec![false; n];
    let mut leader: Vec<Option<(usize, bool, usize)>> = vec![None; n];
    let mut taken: Vec<(i32, i32)> = vec![];
    let mut score = 0;
    let spec = spec::get();
    let first = rand::gen_range(0, n);
    // Where the loop crosses itself, the cell and its four neighbours stay plain straights (the
    // jump ramp goes there).
    let cross = crossing_cell(path);
    let locked: Vec<bool> = path
        .iter()
        .map(|&c| cross.is_some_and(|x| (c.0 - x.0).abs() + (c.1 - x.1).abs() <= 1))
        .collect();

    for off in 0..n {
        let i = (first + off) % n;
        let mut order: Vec<usize> = (0..PATTERNS.len())
            .filter(|&k| {
                let name = PATTERNS[k].name;
                // The map spec can ban a shape (count 0) or ask for one the theme lacks.
                match spec.count(k) {
                    Some(0) => false,
                    Some(_) => true,
                    None => {
                        name.contains("straight")
                            || (tuning::on(tuning::gen_rule_shapes()) && shapes.contains(&name))
                    }
                }
            })
            .collect();
        for k in (1..order.len()).rev() {
            order.swap(k, rand::gen_range(0, k + 1));
        }
        'patterns: for &pi in &order {
            let pat = &PATTERNS[pi];
            let len = pat.cells.len();
            if n < len + 2
                || (0..len).any(|k| member[(i + k) % n] || locked[(i + k) % n])
                || !tuning::chance(tuning::gen_shape_chance())
            {
                continue;
            }
            for mirror in [false, true] {
                for rot in 0..4 {
                    if !matches(pat, mirror, rot, path, i) {
                        continue;
                    }
                    let c0 = path[i];
                    let extra: Vec<(i32, i32)> = pat
                        .extra
                        .iter()
                        .map(|&c| {
                            let o = xform_cell(c, mirror, rot);
                            (c0.0 + o.0, c0.1 + o.1)
                        })
                        .collect();
                    if extra
                        .iter()
                        .any(|&c| !in_bounds(c) || path.contains(&c) || taken.contains(&c))
                    {
                        continue;
                    }
                    for k in 0..len {
                        member[(i + k) % n] = true;
                    }
                    leader[i] = Some((pi, mirror, rot));
                    taken.extend(extra);
                    // A zigzag climb is built from hairpins.
                    score += if zigzag && pat.name == "hairpin" {
                        pat.weight * tuning::count(tuning::gen_zigzag_bonus())
                    } else {
                        pat.weight
                    };
                    break 'patterns;
                }
            }
        }
    }

    let entries = (0..n)
        .filter_map(|i| match leader[i] {
            Some((pat, mirror, rot)) => Some(Entry::Multi {
                pat,
                mirror,
                rot,
                at: i,
            }),
            None if member[i] => None,
            None => Some(Entry::Single(i)),
        })
        .collect();
    (entries, score)
}

/// How a shape feels to drive, for judging the rhythm of a lap.
#[derive(Clone, Copy, PartialEq)]
enum Feel {
    Straight,
    /// Wide, flowing bend: sweepers, esses, doglegs.
    Fast,
    /// Plain one-cell corner.
    Medium,
    /// Hairpin, horseshoe or chicane: heavy braking.
    Tight,
}

fn feel(path: &[(i32, i32)], e: &Entry) -> (Feel, usize) {
    match *e {
        Entry::Single(i) if is_straight(path, i) => (Feel::Straight, 1),
        Entry::Single(_) => (Feel::Medium, 1),
        Entry::Multi { pat, .. } => {
            let p = &PATTERNS[pat];
            let f = match p.name {
                "chevron straight" | "long straight" => Feel::Straight,
                "hairpin" | "horseshoe" | "chicane" => Feel::Tight,
                _ => Feel::Fast,
            };
            (f, p.cells.len())
        }
    }
}

/// How good a lap is to drive, judged from the order of its shapes: a straight that leads into a
/// heavy braking zone is rewarded; long runs of hairpins or of plain corners, a lap hugging the
/// edge of the map and monotony are not. Roughly -6..12; see the `gen_flow_*` tunables.
pub(super) fn flow(path: &[(i32, i32)], entries: &[Entry]) -> f32 {
    let f: Vec<(Feel, usize)> = entries.iter().map(|e| feel(path, e)).collect();
    let n = f.len();
    let Some(start) = (0..n).find(|&i| f[i].0 != Feel::Straight) else {
        return 0.0;
    };
    if n < 4 {
        return 0.0;
    }
    let f: Vec<(Feel, usize)> = (0..n).map(|k| f[(start + k) % n]).collect();
    let (tight_limit, corner_limit) = (
        tuning::count(tuning::gen_flow_tight_run()),
        tuning::count(tuning::gen_flow_corner_run()),
    );
    let mut s = 0.0f32;
    // Straights: the run before each non-straight shape.
    let mut run = 0usize;
    for k in 0..n {
        if f[k].0 == Feel::Straight {
            run += f[k].1;
            continue;
        }
        if run > 0 {
            let r = run.min(4) as f32;
            s += match f[k].0 {
                Feel::Tight => 0.75 * r,
                _ => 0.25 * r.min(3.0),
            };
            if run > 5 {
                s -= 0.5 * (run - 5) as f32;
            }
        }
        run = 0;
    }
    // Runs of the same kind of bend.
    for (kind, limit, cost) in [(Feel::Tight, tight_limit, 2.0), (Feel::Medium, corner_limit, 1.5)] {
        let mut run = 0usize;
        for k in 0..=n {
            if k < n && f[k].0 == kind {
                run += 1;
                continue;
            }
            if run > limit {
                s -= cost * (run - limit) as f32;
            }
            run = 0;
        }
    }
    // Variety: different kinds of shape, and often changing between them.
    let kinds = [Feel::Straight, Feel::Fast, Feel::Medium, Feel::Tight]
        .iter()
        .filter(|&&k| f.iter().any(|x| x.0 == k))
        .count();
    s += 0.5 * kinds as f32;
    let changes = (0..n).filter(|&k| f[k].0 != f[(k + 1) % n].0).count();
    s += 3.0 * changes as f32 / n as f32;
    // A lap that only follows the edge of the map looks like a rectangle.
    let inner = path
        .iter()
        .filter(|c| c.0 >= 1 && c.1 >= 1 && c.0 < COLS as i32 - 1 && c.1 < ROWS as i32 - 1)
        .count();
    s += (4.0 * inner as f32 / path.len() as f32).min(2.0);
    s
}

/// Cells a planned shape needs besides the road's own: the inside of its bend (`Pattern::extra`).
fn extra_cells(path: &[(i32, i32)], entries: &[Entry]) -> Vec<(i32, i32)> {
    let mut out = vec![];
    for e in entries {
        if let Entry::Multi { pat, mirror, rot, at } = *e {
            let c0 = path[at];
            out.extend(PATTERNS[pat].extra.iter().map(|&c| {
                let o = xform_cell(c, mirror, rot);
                (c0.0 + o.0, c0.1 + o.1)
            }));
        }
    }
    out
}

/// How much open land a lap leaves, so circuits stop filling the whole map like a coiled worm.
/// Rewards one big open area (an infield for lakes and woods), and penalises thin slivers of land
/// squeezed between roads (an empty cell with road on three or four sides, which is what a run of
/// one-cell detours leaves) and a lap that touches all four edges of the map. The insides of big
/// shapes (a hairpin's middle) belong to their shape and count as neither. Roughly -8..5 with the
/// default `gen_open_*` tunables.
pub(super) fn openness(path: &[(i32, i32)], entries: &[Entry]) -> f32 {
    let (cols, rows) = (COLS as i32, ROWS as i32);
    let idx = |c: (i32, i32)| (c.1 * cols + c.0) as usize;
    let mut road = vec![false; COLS * ROWS];
    for &c in path {
        road[idx(c)] = true;
    }
    let mut used = road.clone();
    for c in extra_cells(path, entries) {
        if in_bounds(c) {
            used[idx(c)] = true;
        }
    }
    let cells: Vec<(i32, i32)> = (0..rows).flat_map(|y| (0..cols).map(move |x| (x, y))).collect();
    let road_sides = |c: (i32, i32)| {
        DIRS.iter()
            .filter(|d| {
                let n = (c.0 + d.0, c.1 + d.1);
                in_bounds(n) && road[idx(n)]
            })
            .count()
    };
    let slivers = cells.iter().filter(|&&c| !used[idx(c)] && road_sides(c) >= 3).count();
    // Largest patch of open land (cells joined edge to edge).
    let mut seen = used.clone();
    let mut largest = 0;
    for &start in &cells {
        if seen[idx(start)] {
            continue;
        }
        seen[idx(start)] = true;
        let (mut stack, mut size) = (vec![start], 0);
        while let Some(c) = stack.pop() {
            size += 1;
            for d in DIRS {
                let n = (c.0 + d.0, c.1 + d.1);
                if in_bounds(n) && !seen[idx(n)] {
                    seen[idx(n)] = true;
                    stack.push(n);
                }
            }
        }
        largest = largest.max(size);
    }
    let sides = [
        path.iter().any(|c| c.0 == 0),
        path.iter().any(|c| c.0 == cols - 1),
        path.iter().any(|c| c.1 == 0),
        path.iter().any(|c| c.1 == rows - 1),
    ]
    .iter()
    .filter(|&&b| b)
    .count();
    let region = tuning::gen_open_region().max(1.0);
    5.0 * (largest as f32).min(region) / region
        - tuning::gen_open_sliver_cost() * slivers as f32
        - if sides == 4 { tuning::gen_open_ring_cost() } else { 0.0 }
}

/// Turn one entry of the plan into a placed shape.
pub(super) fn build_part(path: &[(i32, i32)], e: &Entry) -> Part {
    let n = path.len();
    let half = PIECE as f32 / 2.0;
    let centre = |c: (i32, i32)| vec2(c.0 as f32 + 0.5, c.1 as f32 + 0.5) * PIECE as f32;
    match *e {
        Entry::Single(i) => {
            let (back, fwd) = (
                dir_of(path[i], path[(i + n - 1) % n]),
                dir_of(path[i], path[(i + 1) % n]),
            );
            let (c, vb, vf) = (centre(path[i]), dvec(back), dvec(fwd));
            if (back + 2) % 4 == fwd {
                Part::new(vec![path[i]], vec![c + vb * half, c, c + vf * half], true)
            } else {
                // Quarter circle around the cell corner the road turns about.
                let k = c + (vb + vf) * half;
                let (e0, e1) = (c + vb * half - k, c + vf * half - k);
                let a0 = e0.y.atan2(e0.x);
                let mut da = e1.y.atan2(e1.x) - a0;
                while da > std::f32::consts::PI {
                    da -= std::f32::consts::TAU;
                }
                while da < -std::f32::consts::PI {
                    da += std::f32::consts::TAU;
                }
                let line = (0..=16)
                    .map(|s| {
                        let a = a0 + da * s as f32 / 16.0;
                        k + vec2(a.cos(), a.sin()) * half
                    })
                    .collect();
                Part::new(vec![path[i]], line, false)
            }
        }
        Entry::Multi {
            pat,
            mirror,
            rot,
            at,
        } => {
            let pat = &PATTERNS[pat];
            let c0 = path[at];
            let place = |c: (i32, i32)| {
                let o = xform_cell(c, mirror, rot);
                (c0.0 + o.0, c0.1 + o.1)
            };
            let cells: Vec<(i32, i32)> = pat
                .cells
                .iter()
                .chain(pat.extra.iter())
                .map(|&c| place(c))
                .collect();
            let line = (pat.line)()
                .into_iter()
                .map(|p| {
                    (vec2(c0.0 as f32 + 0.5, c0.1 as f32 + 0.5)
                        + xform_vec(p - vec2(0.5, 0.5), mirror, rot))
                        * PIECE as f32
                })
                .collect();
            let mut part = Part::new(cells, line, false);
            part.style = pat.style;
            part.pit_side = if mirror { -1.0 } else { 1.0 };
            part
        }
    }
}

/// Is the loop going straight through this cell?
pub(super) fn is_straight(path: &[(i32, i32)], i: usize) -> bool {
    let n = path.len();
    (dir_of(path[i], path[(i + n - 1) % n]) + 2) % 4 == dir_of(path[i], path[(i + 1) % n])
}

/// Which way a path step goes, as a direction number.
pub(super) fn dir_of(from: (i32, i32), to: (i32, i32)) -> usize {
    DIRS.iter()
        .position(|&d| d == (to.0 - from.0, to.1 - from.1))
        .unwrap_or(0)
}

pub(super) fn dvec(d: usize) -> Vec2 {
    vec2(DIRS[d].0 as f32, DIRS[d].1 as f32)
}

/// Grid row nearest the camera, where the start line always goes.
pub(super) const BOTTOM: i32 = ROWS as i32 - 1;

/// The cell a loop passes through twice (where it crosses itself), if any.
pub(super) fn crossing_cell(path: &[(i32, i32)]) -> Option<(i32, i32)> {
    (0..path.len())
        .find(|&i| path[i + 1..].contains(&path[i]))
        .map(|i| path[i])
}

/// A figure-8: two rectangular lobes (north-west and south-east of the crossing, or mirrored)
/// that meet in one cell. The road runs east through the crossing on one pass and north on the
/// other, so the crossing has two straights at right angles. The south-east lobe reaches the
/// bottom row, where the start line goes.
fn figure_eight() -> Vec<(i32, i32)> {
    let (cols, rows) = (COLS as i32, ROWS as i32);
    let (cx, cy) = (rand::gen_range(2, cols - 2), rand::gen_range(2, rows - 2));
    let (x0, y0) = (rand::gen_range(0, cx - 1), rand::gen_range(0, cy - 1));
    let (x1, y2) = (rand::gen_range(cx + 2, cols), BOTTOM);
    let mut path = vec![(cx, cy)];
    path.extend((cx + 1..=x1).map(|x| (x, cy)));
    path.extend((cy + 1..=y2).map(|y| (x1, y)));
    path.extend((cx..x1).rev().map(|x| (x, y2)));
    path.extend((cy + 1..y2).rev().map(|y| (cx, y)));
    path.push((cx, cy)); // second visit: now heading north
    path.extend((y0..cy).rev().map(|y| (cx, y)));
    path.extend((x0..cx).rev().map(|x| (x, y0)));
    path.extend((y0 + 1..=cy).map(|y| (x0, y)));
    path.extend((x0 + 1..cx).map(|x| (x, cy)));
    if rand::gen_range(0, 2) == 0 {
        path.iter_mut().for_each(|c| c.0 = cols - 1 - c.0);
    }
    path
}

/// Random closed loop of grid cells: start from a rectangle (or a figure-8 that crosses itself),
/// then push random edges outwards or inwards into free cells to make it wander.
///
/// A wiggle that would hit the crossing or an occupied cell does nothing. With `exact` set (a
/// corner count was asked for) the loop keeps trying until that many wiggles have really moved
/// the road, within a bounded number of attempts; otherwise each attempt counts.
pub(super) fn random_loop(
    wiggles: std::ops::Range<i32>,
    figure8: bool,
    exact: bool,
) -> Vec<(i32, i32)> {
    let mut path: Vec<(i32, i32)> = vec![];
    if figure8 {
        path = figure_eight();
    } else {
        // The bare loop starts inside the map border by up to `gen_loop_inset` cells on the left,
        // right and top (the bottom row keeps the start line), so not every lap rings the map.
        let inset = tuning::count(tuning::gen_loop_inset()) as i32;
        let (x0, x1, y0, y1) = (
            rand::gen_range(0, inset + 1),
            COLS as i32 - 1 - rand::gen_range(0, inset + 1),
            rand::gen_range(0, inset + 1),
            ROWS as i32 - 1,
        );
        for x in x0..x1 {
            path.push((x, y0));
        }
        for y in y0..y1 {
            path.push((x1, y));
        }
        for x in (x0 + 1..=x1).rev() {
            path.push((x, y1));
        }
        for y in (y0 + 1..=y1).rev() {
            path.push((x0, y));
        }
    }
    // Nothing may bend the road at a crossing: leave the crossing cell and its neighbours alone.
    let keep: Vec<(i32, i32)> = crossing_cell(&path)
        .map(|x| {
            DIRS.iter()
                .map(|d| (x.0 + d.0, x.1 + d.1))
                .chain([x])
                .collect()
        })
        .unwrap_or_default();

    let target = rand::gen_range(wiggles.start, wiggles.end).max(0);
    let attempts = if exact { target * 30 } else { target };
    let mut done = 0;
    for _ in 0..attempts {
        if done >= target {
            break;
        }
        if !exact {
            done += 1;
        }
        let i = rand::gen_range(0, path.len());
        let (a, b) = (path[i], path[(i + 1) % path.len()]);
        if keep.contains(&a) || keep.contains(&b) {
            continue;
        }
        let d = dir_of(a, b);
        let side = if rand::gen_range(0, 2) == 0 { 1 } else { 3 };
        let (ox, oy) = DIRS[(d + side) % 4];
        let (c1, c2) = ((a.0 + ox, a.1 + oy), (b.0 + ox, b.1 + oy));
        let free = |c: (i32, i32)| {
            c.0 >= 0 && c.1 >= 0 && c.0 < COLS as i32 && c.1 < ROWS as i32 && !path.contains(&c)
        };
        if free(c1) && free(c2) {
            path.insert(i + 1, c1);
            path.insert(i + 2, c2);
            if exact {
                done += 1;
            }
        }
    }
    path
}

/// Names of the countable road elements: the library shapes, then the plain straight and corner.
/// Index of the plain one-cell straight and corner among the countable elements.
pub(super) const STRAIGHT: usize = PATTERNS.len();
pub(super) const CORNER: usize = PATTERNS.len() + 1;

pub(super) fn element_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = PATTERNS.iter().map(|p| p.name).collect();
    names.extend(["straight", "corner"]);
    names
}

/// How many of each element (see `element_names`) a planned circuit has.
pub(super) fn count_elements(path: &[(i32, i32)], entries: &[Entry]) -> Vec<usize> {
    let mut counts = vec![0; PATTERNS.len() + 2];
    for e in entries {
        match *e {
            Entry::Multi { pat, .. } => counts[pat] += 1,
            Entry::Single(i) if is_straight(path, i) => counts[STRAIGHT] += 1,
            Entry::Single(_) => counts[CORNER] += 1,
        }
    }
    counts
}
