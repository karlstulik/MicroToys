use crate::gfx::{rng as rand, Color, GMesh};
use bevy::math::{vec2, vec3, Vec2, Vec3};

mod scenery;

// The map is a grid of square cells. Each road shape holds a bit of road plus its own barriers
// and covers one or more cells:
//   Straight  - 1 cell, road runs edge to edge
//   Corner    - 1 cell, road bends through a quarter circle
//   Sweeper   - 2x2 cells, wide 90 degree bend
//   Chicane   - 3x2 cells, smooth S-bend that shifts the road sideways
//   Hairpin   - 3x3 cells, wide 180 degree turn
// Shapes are rotated (and mirrored) so a chain of them forms a closed circuit.

/// Size of one piece in pixels, and the grid size (8 x 5 pieces fills a 1024 x 640 window).
pub const PIECE: usize = 128;
pub const COLS: usize = 8;
pub const ROWS: usize = 7;
pub const SCREEN_W: f32 = (COLS * PIECE) as f32;
pub const SCREEN_H: f32 = (ROWS * PIECE) as f32;

/// Angled view: world y is squashed with perspective (far = narrower), and anything with a
/// height is lifted up the screen.
pub const WALL_H: f32 = 16.0;
const VIEW_CY: f32 = 440.0; // screen y of the middle of the map (the window is 1024 x 880)
const VIEW_H: f32 = 500.0; // screen height of the whole map before zooming
const FAR_SCALE: f32 = 1.0; // width of the far edge relative to the near edge (1.0 = no perspective, so cars stay the same size)
/// The circuit fills this much of the window; land fills the rest.
const ZOOM: f32 = 0.85;

/// The land reaches this far beyond the circuit on each side, enough to cover the whole window.
/// Multiples of 32 so the map picture's tiled patterns stay aligned.
pub const MARGIN_X: usize = 640;
pub const MARGIN_TOP: usize = 640;
pub const MARGIN_BOTTOM: usize = 640;
/// Size of the land picture and the world position of its top-left corner.
pub const LAND_W: usize = SCREEN_W as usize + 2 * MARGIN_X;
pub const LAND_H: usize = SCREEN_H as usize + MARGIN_TOP + MARGIN_BOTTOM;
pub const LAND_ORIGIN: Vec2 = Vec2::new(-(MARGIN_X as f32), -(MARGIN_TOP as f32));

/// Size of the land on screen (in pixels, centred on the screen middle) that the view may show.
pub const LAND_VIEW_W: f32 = (SCREEN_W + 2.0 * MARGIN_X as f32) * ZOOM;
pub const LAND_VIEW_H: f32 = 2.0 * (VIEW_CY + VIEW_H * ZOOM * ((SCREEN_H + MARGIN_BOTTOM as f32) / SCREEN_H - 0.5) - SCREEN_H / 2.0) - 8.0;

/// How hard gravity pulls cars along slopes (px/s^2 per unit of slope).
pub const GRAVITY: f32 = 200.0;

/// World position -> (screen position, scale at that depth). Scale is 1.0 at the near edge.
pub fn project(p: Vec2) -> (Vec2, f32) {
    let t = p.y / SCREEN_H;
    let (a, b) = (FAR_SCALE, 1.0 - FAR_SCALE);
    // Beyond the far edge the view stops narrowing, so the land can fill the top of the window.
    let (scale, depth) = if t < 0.0 { (a, a * t / (a + b / 2.0)) } else { (a + b * t, (a * t + b * t * t / 2.0) / (a + b / 2.0)) };
    let scale = scale * ZOOM;
    (vec2(512.0 + (p.x - SCREEN_W / 2.0) * scale, VIEW_CY + VIEW_H * ZOOM * (depth - 0.5)), scale)
}

/// Screen position of a world point `h` units above the ground.
pub fn project3(p: Vec2, h: f32) -> Vec2 {
    let (s, scale) = project(p);
    vec2(s.x, s.y - h * scale)
}

/// Road half-width and barrier thickness inside a piece (pixels).
const ROAD_HALF: f32 = 50.0;
const BARRIER: f32 = 12.0;

/// Directions are numbered clockwise on screen: 0 = East, 1 = South, 2 = West, 3 = North.
const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Kinds of road surface. Each has several texture variants and its own handling.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surface {
    Dirt,
    Sand,
    Mud,
    Asphalt,
}

impl Surface {
    const ALL: [Surface; 4] = [Surface::Dirt, Surface::Sand, Surface::Mud, Surface::Asphalt];

    fn index(self) -> usize {
        Surface::ALL.iter().position(|&s| s == self).unwrap()
    }

    /// (top speed, acceleration, steering grip) multipliers
    pub fn handling(self) -> (f32, f32, f32) {
        match self {
            Surface::Dirt => (1.0, 1.0, 1.0),
            Surface::Sand => (0.65, 0.65, 0.8), // soft sand: slows the car without bogging it down
            Surface::Mud => (0.7, 0.75, 0.9),
            Surface::Asphalt => (1.3, 1.35, 1.2),
        }
    }
}

/// Extra decoration a shape paints on top of the plain road.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Plain,
    /// Painted arrows pointing the way round.
    Chevrons,
    /// Bump strips across the middle of the road.
    Rumble,
    /// A pit lane with garages running alongside the road.
    Pit,
}

/// One road shape placed on the map. It owns one or more grid cells (a straight or corner owns
/// one; bigger shapes own several) and carries the road's centre line through them.
struct Part {
    /// Every grid cell the shape paints, including empty ones inside a wide bend.
    cells: Vec<(i32, i32)>,
    /// Road centre line in world pixels, in driving order, with cumulative lengths.
    line: Vec<Vec2>,
    cum: Vec<f32>,
    /// A one-cell straight (the only kind the start line can go on).
    plain_straight: bool,
    surface: Surface,
    style: Style,
    /// Which side of the road (+1 or -1, as seen driving) the pit lane is on.
    pit_side: f32,
}

impl Part {
    fn new(cells: Vec<(i32, i32)>, line: Vec<Vec2>, plain_straight: bool) -> Self {
        let mut cum = vec![0.0];
        for w in line.windows(2) {
            cum.push(cum.last().unwrap() + w[0].distance(w[1]));
        }
        Part { cells, line, cum, plain_straight, surface: Surface::Dirt, style: Style::Plain, pit_side: 1.0 }
    }

    /// (distance to the centre line, distance travelled along it up to the nearest point,
    /// signed sideways offset: positive on the right-hand side of the direction of travel)
    fn nearest(&self, p: Vec2) -> (f32, f32, f32) {
        let mut best = (f32::MAX, 0.0, 0.0);
        for (i, w) in self.line.windows(2).enumerate() {
            let ab = w[1] - w[0];
            let t = ((p - w[0]).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let d = p.distance(w[0] + ab * t);
            if d < best.0 {
                let cross = ab.x * (p - w[0]).y - ab.y * (p - w[0]).x;
                best = (d, self.cum[i] + t * ab.length(), if cross >= 0.0 { d } else { -d });
            }
        }
        best
    }
}

/// A randomly generated circuit built from rotated road shapes, smoothed into one flowing road
/// laid over rolling land.
pub struct Track {
    /// Land and road, draped with the map picture (see `map`).
    pub textured: GMesh,
    /// Barriers and anything else in plain colours.
    pub plain: GMesh,
    /// See-through water, drawn after everything else.
    pub water: GMesh,
    /// The top-down picture of the land (LAND_W x LAND_H, RGBA).
    pub map: Vec<[u8; 4]>,
    road: Road,
    /// Waypoints round the circuit (for the AI and lap counting), starting at the start line.
    pub points: Vec<Vec2>,
    pub half_width: f32,
}

// ---------------------------------------------------------------- texture patterns (32x32, tiled)

const PAT: usize = 32;
type Pixels = Vec<[u8; 4]>;

fn rgb(c: (i32, i32, i32), jitter: i32) -> [u8; 4] {
    let j = if jitter > 0 { rand::gen_range(-jitter, jitter + 1) } else { 0 };
    let f = |v: i32| (v + j).clamp(0, 255) as u8;
    [f(c.0), f(c.1), f(c.2), 255]
}

fn paint(f: impl Fn(usize, usize) -> [u8; 4]) -> Pixels {
    (0..PAT * PAT).map(|i| f(i % PAT, i / PAT)).collect()
}

fn spots(count: usize) -> Vec<(i32, i32)> {
    (0..count).map(|_| (rand::gen_range(0, PAT as i32), rand::gen_range(0, PAT as i32))).collect()
}

fn near_spot(sp: &[(i32, i32)], x: usize, y: usize, r: i32) -> bool {
    sp.iter().any(|&(sx, sy)| (sx - x as i32).pow(2) + (sy - y as i32).pow(2) <= r * r)
}

fn road_pattern(s: Surface, variant: usize) -> Pixels {
    match s {
        Surface::Dirt => {
            let sp = spots(6);
            paint(|x, y| match variant {
                1 if near_spot(&sp, x, y, 1) => rgb((190, 150, 100), 6), // pebbles
                2 if (x + y) % 11 < 2 => rgb((115, 78, 44), 6),         // ruts
                _ => rgb((150, 105, 60), 9),
            })
        }
        Surface::Sand => paint(|x, y| {
            let ripple = ((x as f32 * 0.35 + y as f32 * 0.5 + variant as f32 * 2.0).sin() * 10.0) as i32;
            if variant == 2 && (x * 7 + y * 13) % 29 == 0 {
                rgb((170, 140, 80), 4)
            } else {
                rgb((214 + ripple, 190 + ripple, 120 + ripple), 5)
            }
        }),
        Surface::Mud => {
            let sp = spots(3);
            paint(|x, y| {
                if variant > 0 && near_spot(&sp, x, y, 3 + variant as i32) {
                    rgb((55, 38, 28), 4) // puddle
                } else {
                    rgb((95, 66, 42), 8)
                }
            })
        }
        Surface::Asphalt => paint(|x, y| {
            let crack = variant == 1 && ((x as i32 - y as i32 * 2 + 20).rem_euclid(37) == 0 || x == y && y > 10);
            let patch = variant == 2 && x > 6 && x < 24 && y > 8 && y < 22;
            if crack {
                rgb((40, 40, 46), 3)
            } else if patch {
                rgb((70, 70, 78), 3)
            } else {
                rgb((84, 84, 92), 5)
            }
        }),
    }
}

/// A look for a whole map: ground colours, barrier stripes and water tint.
struct Theme {
    ground: (i32, i32, i32),
    tufts: (i32, i32, i32),
    flowers: (i32, i32, i32),
    rocks: (i32, i32, i32),
    soil: (i32, i32, i32),
    verge: [u8; 4],
    stripe_a: (u8, u8, u8),
    stripe_b: (u8, u8, u8),
    water: (f32, f32, f32),
    /// A proper racetrack: all asphalt, clean edges, no mud, sand or puddles.
    paved: bool,
}

const THEMES: [Theme; 5] = [
    // Meadow
    Theme { ground: (52, 110, 48), tufts: (80, 150, 60), flowers: (220, 220, 90), rocks: (120, 120, 120), soil: (122, 90, 56), verge: [50, 42, 34, 255], stripe_a: (205, 45, 45), stripe_b: (240, 240, 240), water: (0.2, 0.45, 0.7), paved: false },
    // Racetrack
    Theme { ground: (58, 128, 52), tufts: (74, 146, 60), flowers: (58, 128, 52), rocks: (58, 128, 52), soil: (58, 128, 52), verge: [96, 96, 100, 255], stripe_a: (215, 30, 30), stripe_b: (245, 245, 245), water: (0.2, 0.45, 0.7), paved: true },
    // Desert
    Theme { ground: (206, 170, 105), tufts: (180, 140, 80), flowers: (200, 110, 70), rocks: (140, 110, 90), soil: (160, 110, 70), verge: [70, 52, 36, 255], stripe_a: (230, 120, 30), stripe_b: (245, 235, 210), water: (0.15, 0.55, 0.6), paved: false },
    // Snow
    Theme { ground: (225, 232, 240), tufts: (190, 205, 222), flowers: (150, 190, 230), rocks: (130, 135, 150), soil: (120, 112, 104), verge: [60, 64, 74, 255], stripe_a: (40, 90, 200), stripe_b: (245, 245, 250), water: (0.35, 0.6, 0.85), paved: false },
    // Autumn
    Theme { ground: (118, 92, 40), tufts: (170, 100, 30), flowers: (200, 60, 30), rocks: (110, 100, 95), soil: (100, 66, 40), verge: [48, 36, 28, 255], stripe_a: (200, 90, 20), stripe_b: (235, 225, 200), water: (0.25, 0.4, 0.5), paved: false },
];

fn grass_pattern(variant: usize, th: &Theme) -> Pixels {
    let sp = spots(4);
    paint(|x, y| match variant {
        1 if (x * 5 + y * 3) % 17 == 0 => rgb(th.tufts, 5),
        2 if near_spot(&sp, x, y, 1) => rgb(th.flowers, 8),
        3 if near_spot(&sp, x, y, 3) => rgb(th.rocks, 10),
        _ => rgb(th.ground, 8),
    })
}

// ---------------------------------------------------------------- piece geometry

// ---------------------------------------------------------------- shape library
//
// A pattern says: "when the loop passes through these cells (entering heading East), it can be
// replaced by this road shape". Patterns are written for one orientation; the generator tries
// every rotation and mirror image. Coordinates are in cell units, origin at the top-left of the
// first cell, y pointing down. `extra` cells are empty cells the shape also needs (inside a bend).

struct Pattern {
    #[allow(dead_code)]
    name: &'static str,
    cells: &'static [(i32, i32)],
    /// Heading when leaving the last cell (0 = E, 1 = S, 2 = W, 3 = N).
    exit: usize,
    extra: &'static [(i32, i32)],
    line: fn() -> Vec<Vec2>,
    /// How much the generator likes this shape when comparing candidate maps.
    weight: usize,
    style: Style,
}

use std::f32::consts::FRAC_PI_2;

/// Wide sweeper: a 90 degree right turn with a radius of 1.5 cells, over a 2x2 block.
fn sweeper_line() -> Vec<Vec2> {
    (0..=18)
        .map(|k| {
            let a = -FRAC_PI_2 + k as f32 / 18.0 * FRAC_PI_2;
            vec2(1.5 * a.cos(), 2.0 + 1.5 * a.sin())
        })
        .collect()
}

/// Smooth chicane: shifts the road one cell sideways over three cells (two long opposite bends).
fn chicane_line() -> Vec<Vec2> {
    let r = 2.5f32;
    let first: Vec<Vec2> = (0..=10).map(|k| {
        let x = 1.5 * k as f32 / 10.0;
        vec2(x, 3.0 - (r * r - x * x).sqrt())
    }).collect();
    let mut line = first.clone();
    for p in first.iter().rev().skip(1) {
        line.push(vec2(3.0 - p.x, 2.0 - p.y));
    }
    line
}

/// Wide hairpin: a 180 degree turn of radius 1 cell that sends the road back two cells over.
fn hairpin_line() -> Vec<Vec2> {
    let mut line = vec![vec2(0.0, 0.5), vec2(1.0, 0.5)];
    for k in 1..=20 {
        let a = -FRAC_PI_2 + k as f32 / 20.0 * 2.0 * FRAC_PI_2;
        line.push(vec2(1.0 + a.cos(), 1.5 + a.sin()));
    }
    line.push(vec2(0.0, 2.5));
    line
}

/// Long straights: the road runs dead straight through several cells in a row.
fn straight3_line() -> Vec<Vec2> {
    vec![vec2(0.0, 0.5), vec2(1.5, 0.5), vec2(3.0, 0.5)]
}

fn straight4_line() -> Vec<Vec2> {
    vec![vec2(0.0, 0.5), vec2(2.0, 0.5), vec2(4.0, 0.5)]
}

const PATTERNS: [Pattern; 6] = [
    Pattern { name: "sweeper", cells: &[(0, 0), (1, 0), (1, 1)], exit: 1, extra: &[(0, 1)], line: sweeper_line, weight: 1, style: Style::Plain },
    Pattern { name: "chicane", cells: &[(0, 0), (1, 0), (1, 1), (2, 1)], exit: 0, extra: &[(0, 1), (2, 0)], line: chicane_line, weight: 2, style: Style::Plain },
    Pattern {
        name: "hairpin",
        cells: &[(0, 0), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2)],
        exit: 2,
        extra: &[(0, 1), (1, 1)],
        line: hairpin_line,
        weight: 3,
        style: Style::Plain,
    },
    Pattern { name: "chevron straight", cells: &[(0, 0), (1, 0), (2, 0)], exit: 0, extra: &[], line: straight3_line, weight: 1, style: Style::Chevrons },
    Pattern { name: "rumble straight", cells: &[(0, 0), (1, 0), (2, 0), (3, 0)], exit: 0, extra: &[], line: straight4_line, weight: 1, style: Style::Rumble },
    Pattern {
        name: "pit straight",
        cells: &[(0, 0), (1, 0), (2, 0), (3, 0)],
        exit: 0,
        extra: &[(0, 1), (1, 1), (2, 1), (3, 1)],
        line: straight4_line,
        weight: 2,
        style: Style::Pit,
    },
];

/// Mirror (flip top/bottom) then rotate clockwise by `rot` quarter turns.
fn xform_vec(v: Vec2, mirror: bool, rot: usize) -> Vec2 {
    let mut v = if mirror { vec2(v.x, -v.y) } else { v };
    for _ in 0..rot {
        v = vec2(-v.y, v.x);
    }
    v
}

fn xform_cell(c: (i32, i32), mirror: bool, rot: usize) -> (i32, i32) {
    let v = xform_vec(vec2(c.0 as f32, c.1 as f32), mirror, rot);
    (v.x.round() as i32, v.y.round() as i32)
}

fn xform_dir(d: usize, mirror: bool, rot: usize) -> usize {
    let d = if mirror { [0, 3, 2, 1][d] } else { d };
    (d + rot) % 4
}

fn in_bounds(c: (i32, i32)) -> bool {
    c.0 >= 0 && c.1 >= 0 && c.0 < COLS as i32 && c.1 < ROWS as i32
}

/// Does the loop, starting at index `i`, follow this pattern in the given orientation?
fn matches(pat: &Pattern, mirror: bool, rot: usize, path: &[(i32, i32)], i: usize) -> bool {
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

enum Entry {
    Single(usize),
    Multi { pat: usize, mirror: bool, rot: usize, at: usize },
}

/// Replace runs of simple pieces with bigger shapes wherever one fits and there is room.
/// Returns the sequence of shapes around the loop and a score (how fancy the result is).
fn plan(path: &[(i32, i32)]) -> (Vec<Entry>, usize) {
    let n = path.len();
    let mut member = vec![false; n];
    let mut leader: Vec<Option<(usize, bool, usize)>> = vec![None; n];
    let mut taken: Vec<(i32, i32)> = vec![];
    let mut score = 0;
    let first = rand::gen_range(0, n);

    for off in 0..n {
        let i = (first + off) % n;
        let mut order: Vec<usize> = (0..PATTERNS.len()).collect();
        for k in (1..order.len()).rev() {
            order.swap(k, rand::gen_range(0, k + 1));
        }
        'patterns: for &pi in &order {
            let pat = &PATTERNS[pi];
            let len = pat.cells.len();
            if n < len + 2 || (0..len).any(|k| member[(i + k) % n]) || rand::gen_range(0, 10) >= 8 {
                continue;
            }
            for mirror in [false, true] {
                for rot in 0..4 {
                    if !matches(pat, mirror, rot, path, i) {
                        continue;
                    }
                    let c0 = path[i];
                    let extra: Vec<(i32, i32)> = pat.extra.iter().map(|&c| { let o = xform_cell(c, mirror, rot); (c0.0 + o.0, c0.1 + o.1) }).collect();
                    if extra.iter().any(|&c| !in_bounds(c) || path.contains(&c) || taken.contains(&c)) {
                        continue;
                    }
                    for k in 0..len {
                        member[(i + k) % n] = true;
                    }
                    leader[i] = Some((pi, mirror, rot));
                    taken.extend(extra);
                    score += pat.weight;
                    break 'patterns;
                }
            }
        }
    }

    let entries = (0..n)
        .filter_map(|i| match leader[i] {
            Some((pat, mirror, rot)) => Some(Entry::Multi { pat, mirror, rot, at: i }),
            None if member[i] => None,
            None => Some(Entry::Single(i)),
        })
        .collect();
    (entries, score)
}

/// Turn one entry of the plan into a placed shape.
fn build_part(path: &[(i32, i32)], e: &Entry) -> Part {
    let n = path.len();
    let half = PIECE as f32 / 2.0;
    let centre = |c: (i32, i32)| vec2(c.0 as f32 + 0.5, c.1 as f32 + 0.5) * PIECE as f32;
    match *e {
        Entry::Single(i) => {
            let (back, fwd) = (dir_of(path[i], path[(i + n - 1) % n]), dir_of(path[i], path[(i + 1) % n]));
            let (c, vb, vf) = (centre(path[i]), dvec(back), dvec(fwd));
            if (back + 2) % 4 == fwd {
                Part::new(vec![path[i]], vec![c + vb * half, c, c + vf * half], true)
            } else {
                // Quarter circle around the cell corner the road turns about.
                let k = c + (vb + vf) * half;
                let (e0, e1) = (c + vb * half - k, c + vf * half - k);
                let a0 = e0.y.atan2(e0.x);
                let mut da = e1.y.atan2(e1.x) - a0;
                while da > std::f32::consts::PI { da -= std::f32::consts::TAU; }
                while da < -std::f32::consts::PI { da += std::f32::consts::TAU; }
                let line = (0..=16).map(|s| { let a = a0 + da * s as f32 / 16.0; k + vec2(a.cos(), a.sin()) * half }).collect();
                Part::new(vec![path[i]], line, false)
            }
        }
        Entry::Multi { pat, mirror, rot, at } => {
            let pat = &PATTERNS[pat];
            let c0 = path[at];
            let place = |c: (i32, i32)| { let o = xform_cell(c, mirror, rot); (c0.0 + o.0, c0.1 + o.1) };
            let cells: Vec<(i32, i32)> = pat.cells.iter().chain(pat.extra.iter()).map(|&c| place(c)).collect();
            let line = (pat.line)()
                .into_iter()
                .map(|p| (vec2(c0.0 as f32 + 0.5, c0.1 as f32 + 0.5) + xform_vec(p - vec2(0.5, 0.5), mirror, rot)) * PIECE as f32)
                .collect();
            let mut part = Part::new(cells, line, false);
            part.style = pat.style;
            part.pit_side = if mirror { -1.0 } else { 1.0 };
            part
        }
    }
}

/// Is the loop going straight through this cell?
fn is_straight(path: &[(i32, i32)], i: usize) -> bool {
    let n = path.len();
    (dir_of(path[i], path[(i + n - 1) % n]) + 2) % 4 == dir_of(path[i], path[(i + 1) % n])
}

/// Which way a path step goes, as a direction number.
fn dir_of(from: (i32, i32), to: (i32, i32)) -> usize {
    DIRS.iter().position(|&d| d == (to.0 - from.0, to.1 - from.1)).unwrap()
}

fn dvec(d: usize) -> Vec2 {
    vec2(DIRS[d].0 as f32, DIRS[d].1 as f32)
}

/// Grid row nearest the camera, where the start line always goes.
const BOTTOM: i32 = ROWS as i32 - 1;

/// Random closed loop of grid cells: start from a rectangle, then push random edges outwards
/// or inwards into free cells to make it wander.
fn random_loop(wiggles: std::ops::Range<i32>) -> Vec<(i32, i32)> {
    let mut path: Vec<(i32, i32)> = vec![];
    let (x0, x1, y0, y1) = (0, COLS as i32 - 1, 0, ROWS as i32 - 1);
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

    for _ in 0..rand::gen_range(wiggles.start, wiggles.end) {
        let i = rand::gen_range(0, path.len());
        let (a, b) = (path[i], path[(i + 1) % path.len()]);
        let d = dir_of(a, b);
        let side = if rand::gen_range(0, 2) == 0 { 1 } else { 3 };
        let (ox, oy) = DIRS[(d + side) % 4];
        let (c1, c2) = ((a.0 + ox, a.1 + oy), (b.0 + ox, b.1 + oy));
        let free = |c: (i32, i32)| c.0 >= 0 && c.1 >= 0 && c.0 < COLS as i32 && c.1 < ROWS as i32 && !path.contains(&c);
        if free(c1) && free(c2) {
            path.insert(i + 1, c1);
            path.insert(i + 2, c2);
        }
    }
    path
}

/// The shape of the land: gentle rolling everywhere, with hills and hollows on top. The road is
/// laid onto this, so the road follows the ground and not the other way round.
struct Land {
    phases: (f32, f32, f32),
    /// All heights are multiplied by this; the road builder lowers it if the land is too tall for
    /// the road to stay on screen.
    scale: f32,
    /// (centre, radius, height) of each smooth bump.
    hills: Vec<(Vec2, f32, f32)>,
    dips: Vec<(Vec2, f32, f32)>,
}

impl Land {
    fn new() -> Self {
        // `(ylo, yhi)` is the stretch of the map (as a fraction of its depth) the bumps may sit in.
        let bumps = |count: usize, rlo: f32, rhi: f32, hlo: f32, hhi: f32, ylo: f32, yhi: f32| -> Vec<(Vec2, f32, f32)> {
            (0..count).map(|_| (vec2(rand::gen_range(0.0, SCREEN_W), rand::gen_range(ylo, yhi) * SCREEN_H), rand::gen_range(rlo, rhi), rand::gen_range(hlo, hhi))).collect()
        };
        // The hills rise behind the back of the track and the dips sit towards the front, so the
        // back always holds most of the height and the road climbs towards it.
        Land {
            phases: (rand::gen_range(0.0, std::f32::consts::TAU), rand::gen_range(0.0, std::f32::consts::TAU), rand::gen_range(0.0, std::f32::consts::TAU)),
            scale: 1.0,
            hills: {
                // A few ordinary hills, plus one huge mountain the whole track sits on the flank
                // of. Its peak lies far beyond the top of the window, so only the slope shows.
                let mut v = bumps(rand::gen_range(8, 13), 100.0, 230.0, 60.0, 170.0, -0.5, 0.05);
                v.push((vec2(rand::gen_range(0.3, 0.7) * SCREEN_W, -900.0), 1900.0, 320.0));
                v
            },
            dips: bumps(rand::gen_range(3, 6), 60.0, 130.0, 25.0, 55.0, 0.6, 1.0),
        }
    }

    /// Ground height at a point if there were no road.
    fn natural(&self, p: Vec2) -> f32 {
        let (f1, f2, f3) = self.phases;
        let broad = 30.0 * ((p.x * 0.007 + f1).sin() * (p.y * 0.010 + f2).cos() + 0.4 * (p.x * 0.019 + p.y * 0.011 + f3).sin()) + 8.0
            + 130.0 * (1.0 - p.y / SCREEN_H); // the whole map tilts: high at the back, low at the front
        let bump = |&(c, r, h): &(Vec2, f32, f32)| {
            let d = p.distance(c) / r;
            if d < 1.0 { h * (1.0 - d * d) * (1.0 - d * d) } else { 0.0 }
        };
        let up = self.hills.iter().map(bump).sum::<f32>().min(340.0);
        let down = self.dips.iter().map(bump).sum::<f32>().min(60.0);
        (broad + up - down).max(-100.0) * self.scale
    }
}

// ---------------------------------------------------------------- the road as one smooth ribbon

/// Tallest mound added to the road's height.
const MOUND_H_MAX: f32 = 48.0;

/// A puddle lying on the road: an ellipse (`rx` along the road, `ry` across it) at height `z`.
struct Puddle {
    c: Vec2,
    dir: Vec2,
    rx: f32,
    ry: f32,
    z: f32,
}
/// Spacing of the road's sample points (pixels).
const STEP: f32 = 8.0;
/// Size of the spatial-index buckets used for "what road is near here?" questions.
const BUCKET: f32 = 64.0;

/// Spatial index over the road's segments (sample i to sample i+1).
struct Buckets {
    cols: i32,
    rows: i32,
    cells: Vec<Vec<usize>>,
}

impl Buckets {
    fn new(pos: &[Vec2]) -> Self {
        // One spare ring of buckets round the map so slightly-outside points still work.
        let cols = (SCREEN_W / BUCKET).ceil() as i32 + 2;
        let rows = (SCREEN_H / BUCKET).ceil() as i32 + 2;
        let mut b = Buckets { cols, rows, cells: vec![vec![]; (cols * rows) as usize] };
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

    fn cell(&self, p: Vec2) -> (i32, i32) {
        (
            (((p.x + BUCKET) / BUCKET).floor() as i32).clamp(0, self.cols - 1),
            (((p.y + BUCKET) / BUCKET).floor() as i32).clamp(0, self.rows - 1),
        )
    }

    /// Every segment that might come within `r` of `p`.
    fn near(&self, p: Vec2, r: f32, out: &mut Vec<usize>) {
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
struct Road {
    pos: Vec<Vec2>,
    nrm: Vec<Vec2>,
    h: Vec<f32>,
    /// Which shape each sample came from, and how far along that shape it is.
    part: Vec<usize>,
    local: Vec<f32>,
    surface: Vec<Surface>,
    buckets: Buckets,
    /// Half-width of the road surface at each sample (it pinches and opens out along the lap).
    hw: Vec<f32>,
    puddles: Vec<Puddle>,
    /// Patches of thick mud on dirt stretches (slow the cars down).
    mud: Vec<Puddle>,
    /// Where the road is raised into a mound (0 = flat); used to keep those stretches plain.
    mound: Vec<f32>,
}

impl Road {
    fn n(&self) -> usize {
        self.pos.len()
    }

    fn hw_at(&self, i: usize, t: f32) -> f32 {
        self.hw[i] + (self.hw[(i + 1) % self.n()] - self.hw[i]) * t
    }

    /// Squared distance from `u`'s centre in units of its radii (< 1 is inside the water).
    fn puddle_d2(u: &Puddle, p: Vec2) -> f32 {
        let q = p - u.c;
        let (a, b) = (q.dot(u.dir) / u.rx, q.dot(vec2(-u.dir.y, u.dir.x)) / u.ry);
        a * a + b * b
    }

    /// Water surface height if `p` is in a puddle.
    fn puddle_at(&self, p: Vec2) -> Option<f32> {
        self.puddles.iter().find(|u| Self::puddle_d2(u, p) < 1.0).map(|u| u.z)
    }

    /// True if `p` is in a patch of mud.
    fn in_mud(&self, p: Vec2) -> bool {
        self.mud.iter().any(|u| Self::puddle_d2(u, p) < 1.0)
    }

    /// How muddy the road is at `p`: 1 in a patch, fading out over its ragged rim.
    fn mud_at(&self, p: Vec2) -> f32 {
        self.mud.iter().map(|u| ((1.5 - Self::puddle_d2(u, p)) / 0.5).clamp(0.0, 1.0)).fold(0.0, f32::max)
    }

    /// How wet the road is at `p`: 1 in a puddle, fading to 0 at twice its size.
    fn wetness(&self, p: Vec2) -> f32 {
        self.puddles.iter().map(|u| ((4.0 - Self::puddle_d2(u, p)) / 3.0).clamp(0.0, 1.0)).fold(0.0, f32::max)
    }

    /// Closest point on segment `i`: (distance, t along the segment).
    fn seg_dist(&self, p: Vec2, i: usize) -> (f32, f32) {
        let (a, b) = (self.pos[i], self.pos[(i + 1) % self.n()]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
        (p.distance(a + ab * t), t)
    }

    /// Nearest point on the centre line: (distance, segment, t). Searches the buckets round `p`
    /// first and only falls back to the whole loop when nothing is close.
    fn nearest(&self, p: Vec2) -> (f32, usize, f32) {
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
    fn nearest_from(&self, p: Vec2, hint: usize, span: usize) -> (f32, usize, f32) {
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

    fn lerp_h(&self, i: usize, t: f32) -> f32 {
        self.h[i] + (self.h[(i + 1) % self.n()] - self.h[i]) * t
    }

    fn lerp_nrm(&self, i: usize, t: f32) -> Vec2 {
        (self.nrm[i] * (1.0 - t) + self.nrm[(i + 1) % self.n()] * t).normalize_or_zero()
    }

    /// Which shape a point on segment `i` belongs to, and how far along that shape it is.
    fn part_at(&self, i: usize, t: f32) -> (usize, f32) {
        let j = (i + 1) % self.n();
        if self.part[i] == self.part[j] {
            (self.part[i], self.local[i] + (self.local[j] - self.local[i]) * t)
        } else if t < 0.5 {
            (self.part[i], self.local[i] + STEP * t)
        } else {
            (self.part[j], (self.local[j] - STEP * (1.0 - t)).max(0.0))
        }
    }
}

/// Join all the shapes' centre lines, resample evenly, smooth out the joins between shapes and lay
/// the result on the land.
fn build_road(parts: &[Part], land: &mut Land) -> Road {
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
    if dense.len() > 2 && dense[0].0.distance(dense.last().unwrap().0) < 0.5 {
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
    let start = (0..n).filter(|&k| part[k] == 0).min_by(|&a, &b| (local[a] - 64.0).abs().partial_cmp(&(local[b] - 64.0).abs()).unwrap()).unwrap_or(0);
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
        let rough = if parts[part[i]].surface == Surface::Asphalt { 0.0 } else { 1.6 };
        h[i] += bump[i] / peak * rough;
    }

    //    b) Width: the road pinches in and opens out again along the lap.
    let lap_len = n as f32 * STEP;
    let (c1, c2) = ((lap_len / 520.0).round().max(2.0), (lap_len / 260.0).round().max(3.0));
    let (p1, p2) = (rand::gen_range(0.0, std::f32::consts::TAU), rand::gen_range(0.0, std::f32::consts::TAU));
    //       A few stretches open out much wider than normal (up to 1.55x ROAD_HALF).
    let wide: Vec<(usize, f32, f32)> = (0..rand::gen_range(3, 6))
        .map(|_| (rand::gen_range(0, n), rand::gen_range(18.0f32, 40.0), rand::gen_range(0.4f32, 0.65)))
        .collect();
    let hw: Vec<f32> = (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            let base = (0.82 + 0.14 * (c1 * a + p1).sin() + 0.08 * (c2 * a + p2).sin()).clamp(0.6, 1.0);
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
            part[k] != 0 && part[kb] != 0 && loose(k) && loose(kb) && dir(k).dot(d0) > 0.998 && dir(kb).dot(d0) > 0.998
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
            let drop = if s <= 0 { 1.0 } else { (1.0 - s as f32 / LIP as f32).max(0.0) };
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
            let w = if k.abs() <= 4 { 1.0 } else { 1.0 - (k.abs() - 4) as f32 / 5.0 };
            h[idx] += (zc - h[idx]) * w;
        }
        puddles.push(Puddle { c: pos[i] + nrm[i] * off, dir: tangent, rx: rand::gen_range(24.0, 34.0), ry, z: zc + 0.9 });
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
        if starts.iter().any(|&s| gap(i, s) < 28) || centres.iter().any(|&c| gap(i, c) < 24) || mud.iter().any(|m| m.c.distance(pos[i]) < 90.0) {
            continue;
        }
        let ry = (hw[i] * rand::gen_range(0.6f32, 0.95)).max(16.0);
        let off = rand::gen_range(-0.3f32, 0.3) * hw[i];
        let tangent = vec2(nrm[i].y, -nrm[i].x);
        mud.push(Puddle { c: pos[i] + nrm[i] * off, dir: tangent, rx: rand::gen_range(32.0, 56.0), ry, z: h[i] });
    }

    let surface = part.iter().map(|&p| parts[p].surface).collect();
    Road { pos, nrm, h, part, local, surface, buckets, hw, puddles, mud, mound }
}

// ---------------------------------------------------------------- land shaped around the road

const GRID: f32 = 8.0; // spacing of the terrain's corner points (smaller = finer polygons)
const GCOLS: usize = LAND_W / GRID as usize;
const GROWS: usize = LAND_H / GRID as usize;
const WATER_H: f32 = -8.0; // water surface height
/// The land sits at the road's height out to here (just past the barriers)...
const ROAD_FLAT: f32 = ROAD_HALF * 1.55 + BARRIER + 8.0;
/// ...and eases back to its natural height over this much further.
const ROAD_BLEND: f32 = 110.0;

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Height of the land at `p`: natural far from the road, settling smoothly onto the road (a touch
/// below its surface) as it gets close. Where two stretches of road are near each other the land
/// between them blends between their heights.
fn land_height(p: Vec2, land: &Land, road: &Road, in_pit: bool) -> f32 {
    let reach = ROAD_FLAT + ROAD_BLEND + if in_pit { 160.0 } else { 0.0 };
    let mut cand = vec![];
    road.buckets.near(p, reach, &mut cand);
    let near: Vec<(f32, f32)> = cand
        .iter()
        .map(|&i| {
            let (d, t) = road.seg_dist(p, i);
            (d, road.lerp_h(i, t))
        })
        .filter(|&(d, _)| d < reach)
        .collect();
    let natural = land.natural(p);
    let Some(dmin) = near.iter().map(|q| q.0).reduce(f32::min) else { return natural };
    // Heights of nearby road, weighted towards the closest stretch.
    let (mut sum, mut wsum) = (0.0, 0.0);
    for &(d, h) in &near {
        let w = (-(d * d - dmin * dmin) / (28.0 * 28.0)).exp();
        sum += w * h;
        wsum += w;
    }
    let road_h = sum / wsum;
    let w = if in_pit { 1.0 } else { 1.0 - ease((dmin - ROAD_FLAT) / ROAD_BLEND) };
    natural * (1.0 - w) + (road_h - 1.5) * w
}

// ---------------------------------------------------------------- mesh building

/// Depth of a world point for the depth buffer: points further down the map (towards the
/// camera) and higher up are nearer. The ratio matches the view's tilt, so every pixel ends up
/// showing whatever is truly in front.
pub fn depth_z(p: Vec2, h: f32) -> f32 {
    ((p.y + 1.1 * h) - SCREEN_H * 0.55) / (SCREEN_H * 1.1)
}

/// Add a world point to a mesh. The mesh is in screen space: x right, y up (so screen y is negated)
/// and z is the depth used by the depth buffer.
fn vertex(m: &mut GMesh, v: Vec3, col: Color) -> u32 {
    let s = project3(vec2(v.x, v.y), v.z);
    m.push([s.x, -s.y, depth_z(vec2(v.x, v.y), v.z)], [(v.x - LAND_ORIGIN.x) / LAND_W as f32, (v.y - LAND_ORIGIN.y) / LAND_H as f32], col)
}

/// Collects polygons into one big mesh so the whole track draws in a handful of calls.
struct Builder {
    mesh: GMesh,
}

impl Builder {
    fn new() -> Self {
        Builder { mesh: GMesh::default() }
    }

    /// A flat polygon (3 or 4 corners, in order round the edge), all one colour.
    fn poly(&mut self, v: &[Vec3], col: Color) {
        draw_poly(&mut self.mesh, v, col);
    }
}

const LIGHT: Vec3 = Vec3::new(-0.37, -0.46, 0.80);

/// Brightness of a surface facing `normal` (1.0 for flat ground), shared by land and road so the
/// two match where they meet.
fn lighting(normal: Vec3) -> f32 {
    let n = if normal.z < 0.0 { -normal } else { normal };
    ((0.55 + 0.6 * n.normalize().dot(LIGHT.normalize()).max(0.0)) / 1.0).min(1.08)
}

/// Road surface and barriers.
fn build_road_meshes(road: &Road, th: &Theme, textured: &mut Builder, plain: &mut Builder, water: &mut Builder) {
    let n = road.n();
    let at = |i: usize, off: f32, dh: f32| {
        let p = road.pos[i] + road.nrm[i] * off;
        vec3(p.x, p.y, road.h[i] + dh)
    };
    let c = |r: u8, g: u8, b: u8| Color::from_rgba(r, g, b, 255);
    let shade = |col: Color, k: f32| Color::new((col.r * k).min(1.0), (col.g * k).min(1.0), (col.b * k).min(1.0), 1.0);

    for i in 0..n {
        let j = (i + 1) % n;
        // Road top, reaching just under the barriers so no gap can show.
        let (hi, hj) = (road.hw[i], road.hw[j]);
        let top = [at(i, -hi - 2.0, 0.0), at(i, hi + 2.0, 0.0), at(j, hj + 2.0, 0.0), at(j, -hj - 2.0, 0.0)];
        let normal = (top[3] - top[0]).cross(top[1] - top[0]);
        let lit = lighting(normal);
        textured.poly(&top, Color::new(lit, lit, lit, 1.0));

        // Striped tyre barriers, a stripe every 16px.
        let stripe = if (i / 2) % 2 == 0 { c(th.stripe_a.0, th.stripe_a.1, th.stripe_a.2) } else { c(th.stripe_b.0, th.stripe_b.1, th.stripe_b.2) };
        for side in [-1.0f32, 1.0] {
            let (ai, aj) = (side * hi, side * hj);
            let (bi, bj) = (side * (hi + BARRIER), side * (hj + BARRIER));
            let face_in = 0.55 + 0.45 * (-side * (road.nrm[i].y)).max(0.0);
            let face_out = 0.45 + 0.4 * (side * (road.nrm[i].y)).max(0.0);
            plain.poly(&[at(i, ai, 0.0), at(j, aj, 0.0), at(j, aj, WALL_H), at(i, ai, WALL_H)], shade(stripe, face_in));
            // The outer face reaches below the land so it always meets the ground.
            plain.poly(&[at(i, bi, -8.0), at(j, bj, -8.0), at(j, bj, WALL_H), at(i, bi, WALL_H)], shade(stripe, face_out));
            plain.poly(&[at(i, ai, WALL_H), at(i, bi, WALL_H), at(j, bj, WALL_H), at(j, aj, WALL_H)], stripe);
        }
    }

    // Puddles: a wobbly pool lying flat on the road.
    for (k, u) in road.puddles.iter().enumerate() {
        let side = vec2(-u.dir.y, u.dir.x);
        let ring: Vec<Vec3> = (0..14)
            .map(|v| {
                let a = v as f32 * std::f32::consts::TAU / 14.0;
                let wob = 0.88 + 0.24 * hash01(k * 31 + v, 7);
                let p = u.c + u.dir * (a.cos() * u.rx * wob) + side * (a.sin() * u.ry * wob);
                vec3(p.x, p.y, u.z)
            })
            .collect();
        water.poly(&ring, Color::new(th.water.0 + 0.05, th.water.1 + 0.05, th.water.2 + 0.05, 0.78));
    }
}

/// Low-poly terrain: the land is a mesh of triangles whose corners sit at different heights, so it
/// rolls into hills and sinks into holes. Each triangle is lit flat, which gives the faceted look.
/// Holes that dip below the water line fill with water. Near the road the land settles onto the
/// road's own height, so the road lies in the ground rather than floating over it.
fn build_terrain(land: &Land, road: &Road, parts: &[Part], ti: usize, th: &Theme, pit: &[Vec<bool>], textured: &mut Builder, plain: &mut Builder, water: &mut Builder) {
    let in_pit_cell = |p: Vec2| {
        let (cx, cy) = ((p.x / PIECE as f32).floor(), (p.y / PIECE as f32).floor());
        cx >= 0.0 && cy >= 0.0 && (cx as usize) < COLS && (cy as usize) < ROWS && pit[cy as usize][cx as usize]
    };

    let mut hgt = vec![vec![0.0f32; GCOLS + 1]; GROWS + 1];
    for vy in 0..=GROWS {
        for vx in 0..=GCOLS {
            let p = LAND_ORIGIN + vec2(vx as f32 * GRID, vy as f32 * GRID);
            hgt[vy][vx] = land_height(p, land, road, in_pit_cell(p));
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

    for cy in 0..GROWS {
        for cx in 0..GCOLS {
            let (x0, y0) = (LAND_ORIGIN.x + cx as f32 * GRID, LAND_ORIGIN.y + cy as f32 * GRID);
            let (x1, y1) = (x0 + GRID, y0 + GRID);
            let a = vec3(x0, y0, hgt[cy][cx]);
            let b = vec3(x1, y0, hgt[cy][cx + 1]);
            let c = vec3(x1, y1, hgt[cy + 1][cx + 1]);
            let d = vec3(x0, y1, hgt[cy + 1][cx]);
            // Alternate the diagonal so the facets do not all lean the same way.
            let tris = if (cx + cy) % 2 == 0 { [[a, b, c], [a, c, d]] } else { [[a, b, d], [b, c, d]] };
            for t in tris {
                let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
                let avg = (t[0].z + t[1].z + t[2].z) / 3.0;
                // Flat shading, with steep faces turning to bare earth and holes darkening.
                let lit = lighting(normal);
                let earth = ((1.0 - normal.z.abs()) * 2.2).clamp(0.0, 0.8);
                let dark = if avg < WATER_H { 0.8 } else { 1.0 };
                let k = lit * dark;
                textured.poly(&t, Color::new(k * (1.0 - 0.1 * earth), k * (1.0 - 0.3 * earth), k * (1.0 - 0.5 * earth), 1.0));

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
                    water.poly(&poly[..poly.len().min(4)], Color::new(th.water.0, th.water.1, th.water.2, 0.72));
                }
            }
        }
    }
}

/// Small repeatable per-pixel noise in 0..1.
fn hash01(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn scale_px(c: [u8; 4], k: f32) -> [u8; 4] {
    [(c[0] as f32 * k).min(255.0) as u8, (c[1] as f32 * k).min(255.0) as u8, (c[2] as f32 * k).min(255.0) as u8, 255]
}

fn mix_px(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), 255]
}

/// Paint the top-down picture of the whole map once: grass, the road surface with its markings,
/// a worn dirt shoulder fading out from the barriers, and pit lanes. The land and the road are
/// both draped with this one image.
fn paint_map(parts: &[Part], road: &Road, th: &Theme, owner: &[Vec<Option<usize>>]) -> Vec<[u8; 4]> {
    let (w, hgt) = (LAND_W, LAND_H);
    let off = -LAND_ORIGIN; // image pixel = world position + off
    let road_pats: Vec<Vec<Pixels>> = Surface::ALL.iter().map(|&s| (0..3).map(|v| road_pattern(s, v)).collect()).collect();
    let grass: Vec<Pixels> = (0..4).map(|v| grass_pattern(v, th)).collect();
    let blocks = (w / PAT + 1) * (hgt / PAT + 1);
    let variant: Vec<usize> = (0..blocks).map(|_| rand::gen_range(0, 100)).collect();
    let var_at = |gx: usize, gy: usize| variant[(gy / PAT) * (w / PAT + 1) + gx / PAT];

    // Nearest road segment for every pixel within reach of the road.
    const REACH: f32 = ROAD_HALF + BARRIER + 40.0;
    let mut best = vec![(f32::MAX, 0u32, 0.0f32); w * hgt];
    let n = road.n();
    for i in 0..n {
        let (a, b) = (road.pos[i], road.pos[(i + 1) % n]);
        let (lo, hi) = (a.min(b) - Vec2::splat(REACH) + off, a.max(b) + Vec2::splat(REACH) + off);
        let (x0, x1) = (lo.x.max(0.0) as usize, (hi.x.ceil() as usize).min(w));
        let (y0, y1) = (lo.y.max(0.0) as usize, (hi.y.ceil() as usize).min(hgt));
        for gy in y0..y1 {
            for gx in x0..x1 {
                let (d, t) = road.seg_dist(vec2(gx as f32 + 0.5, gy as f32 + 0.5) - off, i);
                let slot = &mut best[gy * w + gx];
                if d < slot.0 && d < REACH {
                    *slot = (d, i as u32, t);
                }
            }
        }
    }

    let mut data = vec![[0u8, 0, 0, 255]; w * hgt];
    let soil = |gx: usize, gy: usize| rgb(th.soil, 0).map(|v| v.saturating_sub((hash01(gx, gy) * 18.0) as u8));
    for gy in 0..hgt {
        for gx in 0..w {
            let (px, py) = (gx % PAT, gy % PAT);
            let v = var_at(gx, gy);
            let grass_px = grass[if v < 85 { 0 } else { 1 + v % 3 }][py * PAT + px];
            let (d, seg, t) = best[gy * w + gx];
            let seg = seg as usize;
            let p = vec2(gx as f32 + 0.5, gy as f32 + 0.5) - off; // world position

            let hwl = road.hw_at(seg, t);
            let px_col = if d < hwl + 2.0 {
                let (pi, along) = road.part_at(seg, t);
                let part = &parts[pi];
                let len = *part.cum.last().unwrap();
                let i2 = (seg + 1) % n;
                let q = road.pos[seg] + (road.pos[i2] - road.pos[seg]) * t;
                let signed = (p - q).dot(road.lerp_nrm(seg, t));

                // Surfaces change with a ragged edge instead of a straight cut.
                let noise = hash01(gx / 2, gy / 2);
                let mut surface = part.surface;
                let prev = parts[(pi + parts.len() - 1) % parts.len()].surface;
                let next = parts[(pi + 1) % parts.len()].surface;
                if along < 32.0 && prev != surface && noise < 0.5 * (1.0 - along / 32.0) {
                    surface = prev;
                } else if len - along < 32.0 && next != surface && noise < 0.5 * (1.0 - (len - along) / 32.0) {
                    surface = next;
                }
                // Mounds are plain, smooth earth: no ruts, stripes or wheel tracks.
                let on_mound = road.mound[seg] > 0.0 || road.mound[i2] > 0.0;
                let mut c = road_pats[surface.index()][if on_mound || th.paved { 0 } else { v % 3 }][py * PAT + px];

                if pi == 0 && (along - PIECE as f32 / 2.0).abs() < 12.0 {
                    // Start line: a chequered strip across the middle of the start straight.
                    c = if (gx / 8 + gy / 8) % 2 == 0 { [245, 245, 245, 255] } else { [20, 20, 20, 255] };
                } else {
                    match part.style {
                        Style::Chevrons if signed.abs() < 24.0 && along > 20.0 && along < len - 20.0 && (along + signed.abs() * 0.9).rem_euclid(56.0) < 7.0 => c = [235, 235, 205, 255],
                        Style::Rumble if along > len * 0.3 && along < len * 0.7 && (along / 6.0) as i32 % 2 == 0 => c = scale_px(c, 0.55),
                        _ => {
                            // Worn wheel tracks along loose surfaces.
                            if !on_mound && surface != Surface::Asphalt && ((signed.abs() - 16.0).abs() < 4.0) && noise < 0.7 {
                                c = scale_px(c, 0.88);
                            }
                        }
                    }
                    // Darker edges where the road meets the barriers.
                    let edge = ((signed.abs() - (hwl - 8.0)) / 8.0).clamp(0.0, 1.0);
                    c = scale_px(c, 1.0 - 0.25 * edge);
                    // Thick mud patches: dark, lumpy and glossy in places.
                    let mudy = road.mud_at(p);
                    if mudy > 0.0 {
                        let lump = hash01(gx / 3, gy / 3);
                        let dark = if lump < 0.15 { [44, 30, 20, 255] } else { rgb((78, 54, 34), 6) };
                        c = mix_px(c, dark, 0.92 * mudy);
                    }
                    // Wet, dark road under and around puddles.
                    let wet = road.wetness(p);
                    if wet > 0.0 {
                        let ragged = 0.75 + 0.25 * hash01(gx / 3, gy / 3);
                        c = mix_px(scale_px(c, 1.0 - 0.45 * wet * ragged), [30, 42, 60, 255], 0.18 * wet);
                    }
                }
                c
            } else if d < hwl + BARRIER {
                th.verge
            } else {
                // Pit lane (with garages) beside a pit straight.
                let (tx, ty) = ((p.x / PIECE as f32).floor() as i32, (p.y / PIECE as f32).floor() as i32);
                let cell = if tx >= 0 && ty >= 0 && (tx as usize) < COLS && (ty as usize) < ROWS { owner[ty as usize][tx as usize] } else { None };
                let pit = cell.map(|si| &parts[si]).filter(|part| part.style == Style::Pit).and_then(|part| {
                    let (_, along, signed) = part.nearest(p);
                    let len = *part.cum.last().unwrap();
                    if along <= 20.0 || along >= len - 20.0 {
                        return None;
                    }
                    let s2 = signed * part.pit_side;
                    if (s2 - 128.0).abs() < 30.0 {
                        Some(if (s2 - 128.0).abs() > 26.0 { [235, 235, 235, 255] } else { rgb((74, 74, 82), 4) })
                    } else if s2 > 160.0 && s2 < 190.0 && (along as i32 % 56) < 46 {
                        Some(if s2 > 182.0 { [110, 110, 125, 255] } else { rgb((170, 170, 182), 5) })
                    } else {
                        None
                    }
                });
                match pit {
                    Some(c) => c,
                    None if d < REACH => {
                        // A worn shoulder of bare earth that frays out into the grass.
                        let t = ((d - hwl - BARRIER) / (REACH - hwl - BARRIER)).clamp(0.0, 1.0);
                        let wear = 1.0 - ease(t);
                        if !th.paved && hash01(gx / 2, gy / 2) < wear * 0.95 {
                            mix_px(grass_px, soil(gx, gy), 0.35 + 0.6 * wear)
                        } else {
                            grass_px
                        }
                    }
                    None => grass_px,
                }
            };
            data[gy * w + gx] = px_col;
        }
    }
    data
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

impl Track {
    /// Build a fresh random circuit.
    pub fn generate() -> Self {
        let ti = rand::gen_range(0, THEMES.len());
        let th = &THEMES[ti];
        // A racetrack has few, long bends; other maps wander more.
        let wiggles = if th.paved { 6..16 } else { 40..80 };
        // Try a number of random loops and keep the one that ended up with the most interesting
        // big shapes.
        let mut best: Option<(Vec<(i32, i32)>, Vec<Entry>, usize)> = None;
        for _ in 0..30 {
            let path = random_loop(wiggles.clone());
            let (entries, score) = plan(&path);
            let has_start = entries.iter().any(|e| matches!(e, Entry::Single(i) if is_straight(&path, *i) && path[*i].1 == BOTTOM));
            if has_start && best.as_ref().is_none_or(|b| score > b.2) {
                best = Some((path, entries, score));
            }
        }
        let (path, entries, _) = best.unwrap_or_else(|| {
            // Fallback: a plain loop of single pieces with a straight along the bottom row.
            let path = loop {
                let path = random_loop(wiggles.clone());
                if (0..path.len()).any(|i| is_straight(&path, i) && path[i].1 == BOTTOM) {
                    break path;
                }
            };
            let entries = (0..path.len()).map(Entry::Single).collect();
            (path, entries, 0)
        });
        let mut parts: Vec<Part> = entries.iter().map(|e| build_part(&path, e)).collect();

        // The start line goes on a random plain straight along the bottom row of the map (nearest
        // the camera); rotate the loop so it comes first.
        let straights: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].plain_straight && parts[i].cells.iter().all(|c| c.1 == BOTTOM)).collect();
        let start = straights[rand::gen_range(0, straights.len())];
        parts.rotate_left(start);

        // Surface sections: a few runs of the same surface around the loop.
        let m = parts.len();
        let sections = rand::gen_range(3usize, 6);
        let mut cur = Surface::Dirt;
        let cuts: Vec<usize> = (0..sections).map(|s| s * m / sections + rand::gen_range(0, m / sections / 2 + 1)).collect();
        for (i, part) in parts.iter_mut().enumerate() {
            if cuts.contains(&i) {
                let choices: Vec<Surface> = Surface::ALL.iter().copied().filter(|&s| s != cur).collect();
                cur = choices[rand::gen_range(0, choices.len())];
            }
            part.surface = cur;
        }
        // Sand is brutal, so keep its sections small: one shape at most, then back to what came before.
        for i in 1..m {
            if parts[i].surface == Surface::Sand && parts[i - 1].surface == Surface::Sand {
                let mut j = i;
                while j > 0 && parts[j].surface == Surface::Sand {
                    j -= 1;
                }
                let back = parts[j].surface;
                parts[i].surface = back;
            }
        }
        if th.paved {
            parts.iter_mut().for_each(|p| p.surface = Surface::Asphalt);
        }
        parts[0].surface = Surface::Asphalt; // the start piece is always paved
        parts[m - 1].surface = Surface::Asphalt;

        // Which shape owns each grid cell, and which cells hold a pit lane.
        let mut owner: Vec<Vec<Option<usize>>> = vec![vec![None; COLS]; ROWS];
        let mut pit_cells = vec![vec![false; COLS]; ROWS];
        for (si, part) in parts.iter().enumerate() {
            for &(cx, cy) in &part.cells {
                owner[cy as usize][cx as usize] = Some(si);
                pit_cells[cy as usize][cx as usize] |= part.style == Style::Pit;
            }
        }

        // One smooth road laid on the land.
        let mut land = Land::new();
        let road = build_road(&parts, &mut land);

        // Waypoints for the AI and lap counting: every 40px along the road from the start line.
        let every = (40.0 / STEP) as usize;
        let points: Vec<Vec2> = (0..road.n() / every).map(|k| road.pos[k * every]).collect();

        let map = paint_map(&parts, &road, th, &owner);

        let (mut textured, mut plain, mut water) = (Builder::new(), Builder::new(), Builder::new());
        build_terrain(&land, &road, &parts, ti, th, &pit_cells, &mut textured, &mut plain, &mut water);
        build_road_meshes(&road, th, &mut textured, &mut plain, &mut water);
        Track { textured: textured.mesh, plain: plain.mesh, water: water.mesh, map, road, points, half_width: 42.0 }
    }

    /// Closest point on the road's centre line: (distance, point, segment, t).
    fn nearest(&self, p: Vec2) -> (f32, Vec2, usize, f32) {
        let (d, i, t) = self.road.nearest(p);
        let n = self.road.n();
        let q = self.road.pos[i] + (self.road.pos[(i + 1) % n] - self.road.pos[i]) * t;
        (d, q, i, t)
    }

    pub fn surface_at(&self, p: Vec2) -> Surface {
        let (_, _, i, t) = self.nearest(p);
        self.road.surface[if t < 0.5 { i } else { (i + 1) % self.road.n() }]
    }

    /// Which road segment `p` is on, following on from `seg` (the segment it was on last time, or
    /// None to search the whole map). Following the road from where a car was, instead of taking
    /// whichever bit of road is closest, stops cars jumping across to another part of the circuit
    /// that runs alongside (straight through the barriers between them).
    pub fn follow(&self, p: Vec2, seg: Option<usize>) -> usize {
        match seg {
            Some(s) => self.road.nearest_from(p, s, 16).1,
            None => self.road.nearest(p).1,
        }
    }

    /// Closest point on segment `seg` and its neighbours: (distance, point, segment, t).
    fn nearest_on(&self, p: Vec2, seg: usize) -> (f32, Vec2, usize, f32) {
        let (d, i, t) = self.road.nearest_from(p, seg, 2);
        let n = self.road.n();
        let q = self.road.pos[i] + (self.road.pos[(i + 1) % n] - self.road.pos[i]) * t;
        (d, q, i, t)
    }

    /// Height of the road under `p`, on the stretch of road at segment `seg` (from `follow`).
    pub fn height_on(&self, p: Vec2, seg: usize) -> f32 {
        let (_, _, i, t) = self.nearest_on(p, seg);
        self.road.lerp_h(i, t)
    }

    /// Keep `p` within `wall` pixels of the centre line (the barriers) of the road at segment
    /// `seg` (from `follow`). Returns the corrected position and, if the car hit the wall, the
    /// road's direction there.
    pub fn constrain(&self, p: Vec2, wall: f32, seg: usize) -> (Vec2, Option<Vec2>) {
        let (d, q, i, t) = self.nearest_on(p, seg);
        let wall = wall * self.road.hw_at(i, t) / ROAD_HALF; // the lane narrows with the road
        if d > wall {
            let nrm = self.road.lerp_nrm(i, t);
            (q + (p - q) / d * wall, Some(vec2(nrm.y, -nrm.x)))
        } else {
            (p, None)
        }
    }

    pub fn on_track(&self, p: Vec2) -> bool {
        let (d, _, i, t) = self.nearest(p);
        d <= self.half_width * self.road.hw_at(i, t) / ROAD_HALF
    }

    /// True if `p` is in a patch of mud on the road.
    pub fn in_mud(&self, p: Vec2) -> bool {
        self.road.in_mud(p)
    }

    /// True if `p` is in a puddle on the road.
    pub fn in_puddle(&self, p: Vec2) -> bool {
        self.road.puddle_at(p).is_some()
    }

    /// Height of the water surface if `p` is in a puddle.
    pub fn puddle_z(&self, p: Vec2) -> Option<f32> {
        self.road.puddle_at(p)
    }

    /// 0..1: how wet the road is at `p` (1 in a puddle, fading out around it).
    pub fn wetness(&self, p: Vec2) -> f32 {
        self.road.wetness(p)
    }

    /// Height of the road under `p`, smoothly interpolated along the road.
    pub fn height_at(&self, p: Vec2) -> f32 {
        let (_, _, i, t) = self.nearest(p);
        self.road.lerp_h(i, t)
    }

    /// Uphill slope in the direction `dir` at `p` (positive = climbing, as height per pixel).
    pub fn slope_at(&self, p: Vec2, dir: Vec2) -> f32 {
        (self.height_at(p + dir * 8.0) - self.height_at(p - dir * 8.0)) / 16.0
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    /// On every map the road never drops while heading towards the back, stays on screen, and
    /// starts on the bottom row.
    #[test]
    fn road_stays_visible() {
        for seed in 1..=40u64 {
            rand::srand(seed);
            let t = Track::generate();
            let r = &t.road;
            let n = r.n();
            for i in 0..n {
                let j = (i + 1) % n;
                let d = r.pos[j] - r.pos[i];
                let back = -d.y / d.length();
                if back > 0.2 {
                    // (the road is deliberately bumpy, by up to about 3 between neighbours)
                    assert!(r.h[j] >= r.h[i] - 3.5, "seed {seed}: road dips going back at {:?} ({} -> {})", r.pos[i], r.h[i], r.h[j]);
                }
                let top = project3(r.pos[i], r.h[i] + WALL_H).y;
                assert!(top > 0.0, "seed {seed}: road off the top of the screen at {:?}", r.pos[i]);
            }
            assert!(r.pos[0].y > (BOTTOM as f32) * PIECE as f32, "seed {seed}: start not on the bottom row");
        }
    }
}
