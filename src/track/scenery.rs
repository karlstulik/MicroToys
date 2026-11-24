//! Everything that stands around the circuit: pit garages and a race-control tower, grandstands full
//! of spectators, advertising boards, a start gantry, parking lots, a city skyline, farms, wind
//! turbines, forests, rocks and mountains.
//!
//! It happens in two steps. `plan` decides what goes where (and levels the ground under the big
//! things) before the terrain is finished; `Scenery::emit` then builds the solid shapes on top of
//! the final terrain.

use super::{
    depth_z, ease, hash01, lighting, project3, spec, Builder, Part, Road, Style, BARRIER, GCOLS,
    GRID, GROWS, LAND_H, LAND_ORIGIN, LAND_VIEW_H, LAND_VIEW_W, LAND_W, UI_H, UI_W, STEP,
    WATER_H,
};
use crate::gfx::{rng as rand, Color};
use bevy::math::{vec2, vec3, Vec2, Vec3};
use std::f32::consts::TAU;

type Hgt = [Vec<f32>];

// ---------------------------------------------------------------- small helpers

fn c8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba(r, g, b, 255)
}

fn tint(c: Color, k: f32) -> Color {
    Color::new(
        (c.r * k).clamp(0.0, 1.0),
        (c.g * k).clamp(0.0, 1.0),
        (c.b * k).clamp(0.0, 1.0),
        1.0,
    )
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        1.0,
    )
}

fn pal(p: &[(u8, u8, u8)], k: usize) -> Color {
    let (r, g, b) = p[k % p.len()];
    c8(r, g, b)
}

fn rf(a: f32, b: f32) -> f32 {
    rand::gen_range(a, b)
}

fn ri(a: usize, b: usize) -> usize {
    rand::gen_range(a, b)
}

fn h2(a: usize, b: usize) -> f32 {
    hash01(a, b)
}

fn v3(p: Vec2, z: f32) -> Vec3 {
    vec3(p.x, p.y, z)
}

const BRIGHT: [(u8, u8, u8); 7] = [
    (214, 48, 48),
    (44, 108, 214),
    (240, 196, 40),
    (44, 168, 92),
    (236, 236, 238),
    (232, 120, 32),
    (150, 60, 180),
];
const CAR_COLS: [(u8, u8, u8); 8] = [
    (230, 230, 232),
    (30, 30, 34),
    (150, 152, 160),
    (200, 40, 40),
    (40, 80, 170),
    (230, 190, 50),
    (50, 130, 80),
    (120, 120, 126),
];
const SHIRTS: [(u8, u8, u8); 8] = [
    (210, 50, 50),
    (50, 100, 210),
    (240, 220, 70),
    (240, 240, 240),
    (60, 170, 90),
    (240, 130, 40),
    (30, 30, 40),
    (160, 70, 190),
];
const WALLS: [(u8, u8, u8); 6] = [
    (236, 232, 218),
    (226, 200, 150),
    (214, 150, 120),
    (200, 206, 214),
    (232, 226, 190),
    (190, 170, 150),
];
const ROOFS: [(u8, u8, u8); 4] = [(168, 62, 48), (122, 76, 56), (84, 90, 104), (150, 50, 40)];

/// Brightness of an upright wall facing the horizontal direction `n`: the left side catches the
/// light, the right side is in shade.
fn side_k(n: Vec2) -> f32 {
    (0.82 - 0.22 * n.x).clamp(0.5, 1.05)
}

/// Is a surface with this outward normal turned towards the camera?
fn facing(n: Vec3) -> bool {
    n.y * 0.85 + n.z * 0.5 > -0.02 * n.length()
}

/// A slanted polygon, lit by its own tilt. `inside` is any point inside the solid, used to work
/// out which way is out; faces turned away from the camera are skipped.
fn facet(out: &mut Builder, pts: &[Vec3], inside: Vec3, col: Color, jitter: f32) {
    let mut n = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
    if n.length_squared() < 1e-6 {
        return;
    }
    let cen = pts.iter().fold(Vec3::ZERO, |a, &p| a + p) / pts.len() as f32;
    if n.dot(cen - inside) < 0.0 {
        n = -n;
    }
    if !facing(n) {
        return;
    }
    out.poly(pts, tint(col, lighting(n) * jitter));
}

/// A rectangle on the ground: centre, two unit directions (`f` along, `s` across) and half sizes.
#[derive(Clone, Copy)]
struct Rect {
    c: Vec2,
    f: Vec2,
    s: Vec2,
    hw: f32,
    hd: f32,
}

impl Rect {
    fn new(c: Vec2, f: Vec2, s: Vec2, hw: f32, hd: f32) -> Self {
        Rect { c, f, s, hw, hd }
    }

    fn square(c: Vec2, r: f32) -> Self {
        Rect::new(c, vec2(1.0, 0.0), vec2(0.0, 1.0), r, r)
    }

    fn at(&self, a: f32, b: f32) -> Vec2 {
        self.c + self.f * a + self.s * b
    }

    fn corners(&self) -> [Vec2; 4] {
        [
            self.at(-self.hw, -self.hd),
            self.at(self.hw, -self.hd),
            self.at(self.hw, self.hd),
            self.at(-self.hw, self.hd),
        ]
    }

    fn radius(&self) -> f32 {
        self.hw.hypot(self.hd)
    }
}

fn overlaps(a: &Rect, b: &Rect, pad: f32) -> bool {
    if a.c.distance(b.c) > a.radius() + b.radius() + pad {
        return false;
    }
    for axis in [a.f, a.s, b.f, b.s] {
        let span = |r: &Rect| {
            let ps = r.corners().map(|p| p.dot(axis));
            (
                ps.iter().cloned().fold(f32::MAX, f32::min),
                ps.iter().cloned().fold(f32::MIN, f32::max),
            )
        };
        let ((amin, amax), (bmin, bmax)) = (span(a), span(b));
        if amax + pad < bmin || bmax + pad < amin {
            return false;
        }
    }
    true
}

/// Terrain height at a point (bilinear between the corner points).
fn gh(hgt: &Hgt, p: Vec2) -> f32 {
    let x = ((p.x - LAND_ORIGIN.x) / GRID).clamp(0.0, GCOLS as f32 - 0.001);
    let y = ((p.y - LAND_ORIGIN.y) / GRID).clamp(0.0, GROWS as f32 - 0.001);
    let (x0, y0) = (x as usize, y as usize);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let a = hgt[y0][x0] * (1.0 - fx) + hgt[y0][x0 + 1] * fx;
    let b = hgt[y0 + 1][x0] * (1.0 - fx) + hgt[y0 + 1][x0 + 1] * fx;
    a * (1.0 - fy) + b * fy
}

/// Lowest and highest ground under a rectangle.
fn extent(hgt: &Hgt, r: &Rect) -> (f32, f32) {
    let mut lo = gh(hgt, r.c);
    let mut hi = lo;
    for p in r.corners() {
        let z = gh(hgt, p);
        lo = lo.min(z);
        hi = hi.max(z);
    }
    (lo, hi)
}

/// Level the ground under `r` at height `z`, easing back to the old ground over `blend` pixels.
fn flatten(hgt: &mut [Vec<f32>], r: &Rect, z: f32, blend: f32) {
    let reach = r.radius() + blend;
    let (x0, x1) = (
        ((r.c.x - reach - LAND_ORIGIN.x) / GRID).floor().max(0.0) as usize,
        (((r.c.x + reach - LAND_ORIGIN.x) / GRID).ceil() as usize).min(GCOLS),
    );
    let (y0, y1) = (
        ((r.c.y - reach - LAND_ORIGIN.y) / GRID).floor().max(0.0) as usize,
        (((r.c.y + reach - LAND_ORIGIN.y) / GRID).ceil() as usize).min(GROWS),
    );
    for vy in y0..=y1 {
        for vx in x0..=x1 {
            let p = LAND_ORIGIN + vec2(vx as f32 * GRID, vy as f32 * GRID);
            let q = p - r.c;
            let (a, b) = (
                (q.dot(r.f).abs() - r.hw).max(0.0),
                (q.dot(r.s).abs() - r.hd).max(0.0),
            );
            let w = 1.0 - ease(a.hypot(b) / blend);
            if w > 0.0 {
                hgt[vy][vx] = hgt[vy][vx] * (1.0 - w) + z * w;
            }
        }
    }
}

// ---------------------------------------------------------------- solid shapes

fn wall(out: &mut Builder, a: Vec2, b: Vec2, z0: f32, z1: f32, col: Color) {
    out.poly(&[v3(a, z0), v3(b, z0), v3(b, z1), v3(a, z1)], col);
}

/// Outward normals of a rectangle's four walls, paired with their end points.
fn walls(r: &Rect) -> [(Vec2, Vec2, Vec2); 4] {
    let cs = r.corners();
    let mut out = [(Vec2::ZERO, Vec2::ZERO, Vec2::ZERO); 4];
    for i in 0..4 {
        let (a, b) = (cs[i], cs[(i + 1) % 4]);
        let e = b - a;
        let mut n = vec2(e.y, -e.x).normalize_or_zero();
        if n.dot((a + b) / 2.0 - r.c) < 0.0 {
            n = -n;
        }
        out[i] = (a, b, n);
    }
    out
}

/// An upright box. Walls turned away from the camera are left out.
fn cuboid(out: &mut Builder, r: &Rect, z0: f32, z1: f32, wallc: Color, roof: Color) {
    for (a, b, n) in walls(r) {
        if n.y > -0.05 {
            wall(out, a, b, z0, z1, tint(wallc, side_k(n)));
        }
    }
    let cs = r.corners();
    out.poly(
        &[v3(cs[0], z1), v3(cs[1], z1), v3(cs[2], z1), v3(cs[3], z1)],
        roof,
    );
}

/// Rows of little windows on the camera-facing walls of a building.
fn windows(out: &mut Builder, r: &Rect, z0: f32, z1: f32, seed: usize) {
    for (wi, (a, b, n)) in walls(r).into_iter().enumerate() {
        if n.y < 0.3 {
            continue;
        }
        let len = a.distance(b);
        let u = (b - a) / len.max(0.01);
        let cols = ((len - 4.0) / 7.0).floor().max(0.0) as usize;
        let mut row = 0;
        let mut z = z0 + 5.0;
        while z + 5.0 < z1 {
            for k in 0..cols {
                let lit = h2(seed.wrapping_add(wi * 7 + row * 31), k * 13 + 5) < 0.28;
                let col = if lit {
                    c8(255, 226, 140)
                } else {
                    c8(52, 72, 104)
                };
                let p = a + u * (3.0 + 7.0 * k as f32) + n * 0.4;
                out.poly(
                    &[
                        v3(p, z),
                        v3(p + u * 3.6, z),
                        v3(p + u * 3.6, z + 3.8),
                        v3(p, z + 3.8),
                    ],
                    tint(col, side_k(n)),
                );
            }
            row += 1;
            z += 7.0;
        }
    }
}

/// A house roof: two slopes and two gable ends, ridge running along `r.f`.
fn gable(out: &mut Builder, r: &Rect, z: f32, rise: f32, wallc: Color, roofc: Color) {
    let o = 1.5; // eaves overhang
    let p = |a: f32, b: f32, zz: f32| v3(r.at(a, b), zz);
    let inside = p(0.0, 0.0, z * 0.5);
    for sg in [-1.0f32, 1.0] {
        facet(
            out,
            &[
                p(-r.hw - o, sg * (r.hd + o), z),
                p(r.hw + o, sg * (r.hd + o), z),
                p(r.hw + o, 0.0, z + rise),
                p(-r.hw - o, 0.0, z + rise),
            ],
            inside,
            roofc,
            1.0,
        );
        facet(
            out,
            &[
                p(sg * r.hw, -r.hd, z),
                p(sg * r.hw, r.hd, z),
                p(sg * r.hw, 0.0, z + rise),
            ],
            inside,
            wallc,
            0.9,
        );
    }
}

fn cone(out: &mut Builder, c: Vec2, r: f32, z0: f32, z1: f32, n: usize, col: Color, seed: usize) {
    let apex = v3(c, z1);
    let inside = v3(c, (z0 + z1) / 2.0);
    for i in 0..n {
        let (a0, a1) = (TAU * i as f32 / n as f32, TAU * (i + 1) as f32 / n as f32);
        let p0 = v3(c + vec2(a0.cos(), a0.sin()) * r, z0);
        let p1 = v3(c + vec2(a1.cos(), a1.sin()) * r, z0);
        facet(out, &[p0, p1, apex], inside, col, 0.88 + 0.24 * h2(seed, i));
    }
}

/// A rounded lump (tree crown, bush, boulder): a wide middle ring, a narrower base and an apex.
fn blob(out: &mut Builder, c: Vec2, r: f32, z0: f32, z1: f32, n: usize, col: Color, seed: usize) {
    let zm = z0 + (z1 - z0) * 0.45;
    let ring = |rad: f32, z: f32, i: usize| {
        let a = TAU * i as f32 / n as f32;
        v3(
            c + vec2(a.cos(), a.sin()) * rad * (0.85 + 0.3 * h2(seed + i, (z * 7.0) as usize)),
            z,
        )
    };
    let inside = v3(c, zm);
    let apex = v3(c, z1);
    for i in 0..n {
        let j = (i + 1) % n;
        facet(
            out,
            &[
                ring(r * 0.6, z0, i),
                ring(r * 0.6, z0, j),
                ring(r, zm, j),
                ring(r, zm, i),
            ],
            inside,
            col,
            0.8 + 0.3 * h2(seed, i * 3),
        );
        facet(
            out,
            &[ring(r, zm, i), ring(r, zm, j), apex],
            inside,
            col,
            0.9 + 0.3 * h2(seed, i * 5 + 1),
        );
    }
}

fn prism(out: &mut Builder, c: Vec2, r: f32, z0: f32, z1: f32, n: usize, col: Color) {
    let inside = v3(c, (z0 + z1) / 2.0);
    for i in 0..n {
        let (a0, a1) = (TAU * i as f32 / n as f32, TAU * (i + 1) as f32 / n as f32);
        let (p0, p1) = (
            c + vec2(a0.cos(), a0.sin()) * r,
            c + vec2(a1.cos(), a1.sin()) * r,
        );
        facet(
            out,
            &[v3(p0, z0), v3(p1, z0), v3(p1, z1), v3(p0, z1)],
            inside,
            col,
            1.0,
        );
    }
    let top: Vec<Vec3> = (0..n)
        .map(|i| {
            v3(
                c + vec2(
                    (TAU * i as f32 / n as f32).cos(),
                    (TAU * i as f32 / n as f32).sin(),
                ) * r,
                z1,
            )
        })
        .collect();
    out.poly(&top, tint(col, 1.1));
}

// ---------------------------------------------------------------- what can stand where

enum Prop {
    /// A plain box building, optionally with windows.
    Block {
        r: Rect,
        h: f32,
        wall: Color,
        roof: Color,
        windows: bool,
    },
    /// A house, barn or marquee with a pitched roof.
    House {
        r: Rect,
        h: f32,
        rise: f32,
        wall: Color,
        roof: Color,
    },
    /// A pit garage; the door is on the side facing `-r.s`.
    Garage {
        r: Rect,
        team: Color,
    },
    /// Tiered seating that faces along `-r.s`, with a crowd, maybe under a canopy.
    Stand {
        r: Rect,
        tiers: usize,
        canopy: bool,
        seed: usize,
    },
    /// A low strip: pit wall or advertising board.
    Strip {
        r: Rect,
        h: f32,
        col: Color,
    },
    Lot {
        r: Rect,
        seed: usize,
    },
    Field {
        r: Rect,
        seed: usize,
    },
    Gantry {
        a: Vec2,
        b: Vec2,
    },
    Tree {
        c: Vec2,
        r: f32,
        h: f32,
        kind: u8,
        seed: usize,
    },
    /// A big rounded boulder standing proud of the ground: round, oval or lumpy and odd.
    Boulder {
        c: Vec2,
        /// Half sizes along and across its own direction `rot` (radians).
        rx: f32,
        ry: f32,
        h: f32,
        rot: f32,
        /// How lumpy the outline is (0 smooth .. 0.4 very knobbly).
        lump: f32,
        seed: usize,
    },
    Mountain {
        c: Vec2,
        r: f32,
        h: f32,
        seed: usize,
        mesa: bool,
    },
    Turbine {
        c: Vec2,
        h: f32,
        seed: usize,
    },
    Silo {
        c: Vec2,
        r: f32,
        h: f32,
    },
    Lamp {
        c: Vec2,
        h: f32,
    },
    /// A motorboat or sailing boat afloat, bow pointing along `r.f`.
    Boat {
        r: Rect,
        hull: Color,
        sail: bool,
    },
}

pub(super) struct Scenery {
    props: Vec<Prop>,
    ti: usize,
}

struct Planner<'a> {
    road: &'a Road,
    used: Vec<Rect>,
    props: Vec<Prop>,
    ti: usize,
}

/// World x range of the land, kept a little in from its edges.
const LX: (f32, f32) = (LAND_ORIGIN.x + 24.0, LAND_ORIGIN.x + LAND_W as f32 - 24.0);
/// World y range of the land, kept a little in from its edges.
const LY: (f32, f32) = (LAND_ORIGIN.y + 24.0, LAND_ORIGIN.y + LAND_H as f32 - 24.0);

/// Does a boulder of this reach (lumps included) stay wholly inside the land, so its mesh never
/// hangs over the edge where the ground ends?
fn on_land(p: Vec2, reach: f32) -> bool {
    p.x - reach >= LAND_ORIGIN.x
        && p.x + reach <= LAND_ORIGIN.x + LAND_W as f32
        && p.y - reach >= LAND_ORIGIN.y
        && p.y + reach <= LAND_ORIGIN.y + LAND_H as f32
}

/// Is a thing of this size on screen at all, in the widest view a window can show (the camera
/// never shows past the drawn land)?
fn visible(c: Vec2, z: f32, rad: f32, h: f32) -> bool {
    let s = project3(c, z);
    let (hw, hh) = (LAND_VIEW_W / 2.0, LAND_VIEW_H / 2.0);
    let (cx, cy) = (UI_W / 2.0, UI_H / 2.0);
    s.x > cx - hw - rad * 0.9 - 12.0
        && s.x < cx + hw + rad * 0.9 + 12.0
        && s.y - h * 0.85 < cy + hh + 10.0
        && s.y + rad * 0.5 > cy - hh - 20.0
}

/// Distance from the road's centre line to the outer edge of its barrier.
const OFF_ROAD: f32 = 76.0;

#[allow(dead_code)] // the building planners are switched off in `plan`
impl<'a> Planner<'a> {
    /// True when every part of the rectangle is at least `gap` from the road.
    fn clear(&self, r: &Rect, gap: f32) -> bool {
        let step = 30.0;
        let na = ((2.0 * r.hw / step).ceil() as i32).max(1);
        let nb = ((2.0 * r.hd / step).ceil() as i32).max(1);
        for i in 0..=na {
            for j in 0..=nb {
                let p = r.at(
                    -r.hw + 2.0 * r.hw * i as f32 / na as f32,
                    -r.hd + 2.0 * r.hd * j as f32 / nb as f32,
                );
                if self.road.nearest(p).0 < gap {
                    return false;
                }
            }
        }
        true
    }

    /// Would a tall thing here cover up a piece of road behind it (as seen from the camera)?
    fn hides_road(&self, r: &Rect, base: f32, h: f32) -> bool {
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let mut near = f32::MIN;
        for c in r.corners() {
            for z in [base, base + h] {
                let s = project3(c, z);
                lo = lo.min(s);
                hi = hi.max(s);
            }
            near = near.max(depth_z(c, base));
        }
        let m = vec2(30.0, 8.0);
        for i in (0..self.road.n()).step_by(2) {
            let (p, z) = (self.road.pos[i], self.road.h[i]);
            let s = project3(p, z);
            if s.x > lo.x - m.x
                && s.x < hi.x + m.x
                && s.y > lo.y - m.y
                && s.y < hi.y + m.y
                && depth_z(p, z) < near
            {
                return true;
            }
        }
        false
    }

    /// Is the ground under `r` (and a little way round it) above the water?
    fn dry(&self, hgt: &Hgt, r: &Rect) -> bool {
        let wide = Rect::new(r.c, r.f, r.s, r.hw + 10.0, r.hd + 10.0);
        extent(hgt, &wide).0 > WATER_H + 1.0
    }

    /// Can something `h` tall go on `r`? It must be on screen, clear of everything already placed
    /// and of the road, and not hide any road.
    fn fits(&self, hgt: &Hgt, r: &Rect, h: f32, road_gap: f32, pad: f32) -> bool {
        let (lo, hi) = extent(hgt, r);
        // Big things get their ground levelled, small things must already sit on flat ground.
        if !visible(r.c, hi, r.radius(), h) || hi - lo > 8.0 + 0.2 * r.radius() {
            return false;
        }
        if self.used.iter().any(|u| overlaps(u, r, pad)) {
            return false;
        }
        // Road edge + kerb + barrier reach 76 from the centre line: nothing may stand on them.
        if !self.clear(r, road_gap.max(OFF_ROAD + 4.0)) {
            return false;
        }
        !(h > 12.0 && self.hides_road(r, hi, h))
    }

    fn place(&mut self, r: Rect, prop: Prop) {
        self.used.push(r);
        self.props.push(prop);
    }

    // ------------------------------------------------------------ the circuit itself

    /// Start gantry, pit complex and the stands beside the start straight.
    fn circuit(&mut self, hgt: &Hgt, parts: &[Part]) {
        let road = self.road;

        // The gantry over the start line.
        let l = &parts[0].line;
        let c = l[1];
        let i0 = road.nearest(c).1;
        let out = road.nrm[i0];
        let off = road.hw[i0] + BARRIER + 3.0;
        self.props.push(Prop::Gantry {
            a: c + out * off,
            b: c - out * off,
        });

        // Pit lane buildings, matching the pit lane painted on the ground.
        for part in parts.iter().filter(|p| p.style == Style::Pit) {
            let first = part.line[0];
            let d = (part.line.last().copied().unwrap_or(first) - first).normalize_or_zero();
            let len = part.length();
            let s = vec2(-d.y, d.x) * part.pit_side;
            let pt = |along: f32, across: f32| first + d * along + s * across;
            let teams = [
                BRIGHT[0], BRIGHT[1], BRIGHT[2], BRIGHT[3], BRIGHT[5], BRIGHT[6],
            ];
            let mut k = 1;
            while 56.0 * k as f32 + 46.0 < len - 20.0 {
                let a0 = 56.0 * k as f32;
                let r = Rect::new(pt(a0 + 23.0, 175.0), d, s, 23.0, 15.0);
                self.place(
                    r,
                    Prop::Garage {
                        r,
                        team: pal(&teams, k),
                    },
                );
                k += 1;
            }
            // The pit wall between the road and the lane, with timing stands on it.
            // (it stops short of both ends, where cars drive in and out of the lane)
            let wallr = Rect::new(
                pt(len / 2.0, 90.0),
                d,
                s,
                (len - 2.0 * super::road::PIT_FUNNEL) / 2.0,
                1.5,
            );
            self.place(
                wallr,
                Prop::Strip {
                    r: wallr,
                    h: 5.0,
                    col: c8(205, 205, 210),
                },
            );
            for k in 0..4 {
                let r = Rect::new(pt(len * (0.2 + 0.2 * k as f32), 90.0), d, s, 7.0, 3.0);
                self.props.push(Prop::Block {
                    r,
                    h: 11.0,
                    wall: c8(70, 74, 90),
                    roof: pal(&teams, k + 2),
                    windows: false,
                });
            }
            // Race control tower and hospitality marquees behind the garages.
            let tower = Rect::new(pt(len * 0.5, 240.0), d, s, 32.0, 17.0);
            if self.fits(hgt, &tower, 66.0, 40.0, 4.0) {
                self.place(
                    tower,
                    Prop::Block {
                        r: tower,
                        h: 66.0,
                        wall: c8(196, 204, 214),
                        roof: c8(90, 96, 108),
                        windows: true,
                    },
                );
            }
            for (k, a) in [0.14f32, 0.86].into_iter().enumerate() {
                let r = Rect::new(pt(len * a, 238.0), d, s, 30.0, 14.0);
                if self.fits(hgt, &r, 18.0, 40.0, 4.0) {
                    self.place(
                        r,
                        Prop::Block {
                            r,
                            h: 9.0,
                            wall: c8(244, 244, 246),
                            roof: c8(236, 236, 240),
                            windows: false,
                        },
                    );
                    self.props.push(Prop::House {
                        r,
                        h: 9.0,
                        rise: 7.0,
                        wall: c8(244, 244, 246),
                        roof: pal(&teams, k * 3),
                    });
                }
            }
            // Stand facing the pits from the other side of the road.
            let mi = road.nearest(pt(len * 0.5, 0.0)).1;
            let to_pits = if road.nrm[mi].dot(s) > 0.0 { 1.0 } else { -1.0 };
            self.stand(hgt, mi, -to_pits, 150.0, 6, true);
        }

        // Stands on both sides of the start line.
        for side in [-1.0f32, 1.0] {
            if !self.stand(hgt, i0, side, 112.0, 6, true) {
                self.stand(hgt, i0, side, 112.0, 5, false);
            }
        }
    }

    /// A grandstand beside the road at sample `i`, on `side` (+1/-1 along the road's normal).
    fn stand(
        &mut self,
        hgt: &Hgt,
        i: usize,
        side: f32,
        len: f32,
        tiers: usize,
        canopy: bool,
    ) -> bool {
        let road = self.road;
        let n = road.n();
        let half = (len / 2.0 / STEP).ceil() as usize;
        if road.nrm[(i + n - half) % n].dot(road.nrm[(i + half) % n]) < 0.997 {
            return false;
        }
        let hw_max = (0..=2 * half)
            .map(|k| road.hw[(i + n + k - half) % n])
            .fold(0.0, f32::max);
        let off0 = hw_max + BARRIER + 8.0;
        let depth = tiers as f32 * 5.5 + 4.0;
        let out = road.nrm[i] * side;
        let r = Rect::new(
            road.pos[i] + out * (off0 + depth / 2.0),
            vec2(-out.y, out.x),
            out,
            len / 2.0,
            depth / 2.0,
        );
        if !self.clear(&r, off0 - 6.0) {
            return false;
        }
        for canopy in if canopy {
            vec![true, false]
        } else {
            vec![false]
        } {
            let h = tiers as f32 * 4.0 + if canopy { 17.0 } else { 0.0 };
            if self.fits(hgt, &r, h, 0.0, 3.0) {
                self.place(
                    r,
                    Prop::Stand {
                        r,
                        tiers,
                        canopy,
                        seed: ri(0, 1000),
                    },
                );
                return true;
            }
        }
        false
    }

    /// Stands, advertising boards and marshal posts along the rest of the lap.
    fn trackside(&mut self, hgt: &Hgt) {
        let road = self.road;
        let n = road.n();
        for _ in 0..220 {
            let i = ri(0, n);
            self.stand(
                hgt,
                i,
                if ri(0, 2) == 0 { 1.0 } else { -1.0 },
                rf(60.0, 96.0),
                ri(3, 6),
                false,
            );
        }
        // Advertising boards along the straights, in runs with gaps between them.
        let mut i = 0;
        while i + 4 < n {
            let straight = road.nrm[i].dot(road.nrm[(i + 4) % n]) > 0.9995;
            if straight && (i / 4) % 4 != 3 {
                for side in [-1.0f32, 1.0] {
                    let out = road.nrm[i + 2] * side;
                    let c = (road.pos[i] + road.pos[i + 4]) / 2.0
                        + out * (road.hw[i + 2] + BARRIER + 3.5);
                    let r = Rect::new(c, vec2(-out.y, out.x), out, 15.0, 1.2);
                    // (never across another stretch of road, as at a crossing)
                    if self.fits(hgt, &r, 7.0, road.hw[i + 2] + BARRIER + 1.0, 0.5) {
                        self.place(
                            r,
                            Prop::Strip {
                                r,
                                h: 7.0,
                                col: pal(&BRIGHT, i / 4 + (side > 0.0) as usize * 3),
                            },
                        );
                    }
                }
            }
            i += 4;
        }
        // Marshal posts on the outside of bends.
        for _ in 0..14 {
            let i = ri(0, n);
            let out = road.nrm[i] * if ri(0, 2) == 0 { 1.0 } else { -1.0 };
            let c = road.pos[i] + out * (road.hw[i] + BARRIER + 12.0);
            let r = Rect::new(c, vec2(-out.y, out.x), out, 5.0, 4.0);
            if self.fits(hgt, &r, 12.0, 0.0, 6.0) && self.clear(&r, road.hw[i] + BARRIER + 5.0) {
                self.place(
                    r,
                    Prop::Block {
                        r,
                        h: 10.0,
                        wall: c8(240, 240, 240),
                        roof: c8(232, 120, 32),
                        windows: false,
                    },
                );
            }
        }
    }

    /// Hospitality marquees, sheds and floodlight towers dotted round the circuit.
    fn extras(&mut self, hgt: &Hgt) {
        let road = self.road;
        let n = road.n();
        let (mut tents, mut sheds, mut lights) = (0, 0, 0);
        for _ in 0..600 {
            let i = ri(0, n);
            let out = road.nrm[i] * if ri(0, 2) == 0 { 1.0 } else { -1.0 };
            let near = road.hw[i] + BARRIER;
            let f = vec2(-out.y, out.x);
            let kind = ri(0, 3);
            if kind == 2 {
                if lights >= 12 {
                    continue;
                }
                let c = road.pos[i] + out * (near + 14.0);
                let r = Rect::square(c, 3.0);
                if self.fits(hgt, &r, 44.0, 0.0, 12.0) && self.clear(&r, near + 8.0) {
                    self.place(r, Prop::Lamp { c, h: 42.0 });
                    lights += 1;
                }
                continue;
            }
            let (hw, hd) = (rf(12.0, 24.0), rf(8.0, 13.0));
            let c = road.pos[i] + out * (near + rf(24.0, 56.0) + hd);
            let r = Rect::new(c, f, out, hw, hd);
            if (kind == 0 && tents >= 16) || (kind == 1 && sheds >= 10) {
                continue;
            }
            if !self.clear(&r, near + 18.0) || !self.fits(hgt, &r, 20.0, 0.0, 5.0) {
                continue;
            }
            if kind == 0 {
                self.place(
                    r,
                    Prop::Block {
                        r,
                        h: 8.0,
                        wall: c8(244, 244, 246),
                        roof: c8(236, 236, 240),
                        windows: false,
                    },
                );
                self.props.push(Prop::House {
                    r,
                    h: 8.0,
                    rise: 6.0,
                    wall: c8(244, 244, 246),
                    roof: pal(&BRIGHT, ri(0, 7)),
                });
                tents += 1;
            } else {
                let wall = pal(&WALLS, ri(0, 6));
                self.place(
                    r,
                    Prop::Block {
                        r,
                        h: 11.0,
                        wall,
                        roof: tint(wall, 0.9),
                        windows: false,
                    },
                );
                self.props.push(Prop::House {
                    r,
                    h: 11.0,
                    rise: 5.0,
                    wall,
                    roof: pal(&ROOFS, ri(0, 4)),
                });
                sheds += 1;
            }
        }
    }

    // ------------------------------------------------------------ the world around

    fn random_rect(&self, hw: f32, hd: f32, x: (f32, f32), y: (f32, f32)) -> Rect {
        let rot = ri(0, 2) == 0;
        let (f, s) = if rot {
            (vec2(0.0, 1.0), vec2(1.0, 0.0))
        } else {
            (vec2(1.0, 0.0), vec2(0.0, 1.0))
        };
        Rect::new(vec2(rf(x.0, x.1), rf(y.0, y.1)), f, s, hw, hd)
    }

    fn parking(&mut self, hgt: &mut [Vec<f32>], count: usize) {
        let mut placed = 0;
        for _ in 0..800 {
            if placed >= count {
                break;
            }
            let mut r = self.random_rect(rf(70.0, 120.0), 46.0, LX, LY);
            r.hw = (r.hw / 16.0).floor() * 16.0;
            let (lo, hi) = extent(hgt, &r);
            if hi - lo > 26.0 || !self.dry(hgt, &r) || !self.fits(hgt, &r, 8.0, 112.0, 14.0) {
                continue;
            }
            flatten(hgt, &r, ((lo + hi) / 2.0).max(WATER_H + 4.0), 22.0);
            self.place(
                r,
                Prop::Lot {
                    r,
                    seed: ri(0, 1000),
                },
            );
            for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                self.props.push(Prop::Lamp {
                    c: r.at(a * (r.hw + 3.0), b * (r.hd - 1.0)),
                    h: 24.0,
                });
            }
            placed += 1;
        }
    }

    fn city(&mut self, hgt: &mut [Vec<f32>], count: usize) {
        let mut placed = 0;
        for _ in 0..600 {
            if placed >= count {
                return;
            }
            let mut r = Rect::new(
                vec2(rf(LX.0 + 150.0, LX.1 - 150.0), rf(-130.0, 90.0)),
                vec2(1.0, 0.0),
                vec2(0.0, 1.0),
                rf(150.0, 210.0),
                rf(80.0, 110.0),
            );
            if ri(0, 2) == 0 {
                r.c.y = rf(-120.0, 80.0);
            }
            if !self.dry(hgt, &r)
                || !self.fits(hgt, &r, 150.0, 135.0, 10.0)
                || project3(r.c, gh(hgt, r.c)).y < 45.0
            {
                continue;
            }
            let z = gh(hgt, r.c).max(WATER_H + 4.0);
            flatten(hgt, &r, z, 36.0);
            self.used.push(r);
            let mut x = -r.hw + 22.0;
            while x < r.hw - 20.0 {
                let mut y = -r.hd + 20.0;
                while y < r.hd - 18.0 {
                    let (bw, bd) = (rf(13.0, 22.0), rf(12.0, 19.0));
                    let dist = (vec2(x / r.hw, y / r.hd)).length();
                    let h =
                        (rf(26.0, 52.0) + 120.0 * (1.0 - dist).max(0.0) * rf(0.3, 1.0)).max(24.0);
                    let b = Rect::new(r.at(x, y), r.f, r.s, bw, bd);
                    let tone = ri(0, 6);
                    let wall = [
                        c8(176, 184, 196),
                        c8(150, 164, 184),
                        c8(204, 196, 182),
                        c8(120, 134, 156),
                        c8(188, 170, 150),
                        c8(160, 176, 170),
                    ][tone];
                    self.props.push(Prop::Block {
                        r: b,
                        h,
                        wall,
                        roof: tint(wall, 0.72),
                        windows: true,
                    });
                    y += rf(38.0, 48.0);
                }
                x += rf(40.0, 52.0);
            }
            placed += 1;
        }
    }

    fn village(&mut self, hgt: &mut [Vec<f32>], count: usize) {
        let mut placed = 0;
        for _ in 0..1200 {
            if placed >= count {
                break;
            }
            let r = self.random_rect(rf(80.0, 105.0), rf(55.0, 70.0), LX, LY);
            let (lo, hi) = extent(hgt, &r);
            if hi - lo > 30.0 || !self.dry(hgt, &r) || !self.fits(hgt, &r, 24.0, 112.0, 8.0) {
                continue;
            }
            flatten(hgt, &r, ((lo + hi) / 2.0).max(WATER_H + 4.0), 26.0);
            // Crop fields along one edge, houses and a barn along the other.
            let fr = Rect::new(r.at(-r.hw * 0.45, 0.0), r.f, r.s, r.hw * 0.5, r.hd * 0.9);
            self.props.push(Prop::Field {
                r: fr,
                seed: ri(0, 1000),
            });
            let hr = Rect::new(r.at(r.hw * 0.52, 0.0), r.f, r.s, r.hw * 0.46, r.hd);
            let mut houses: Vec<Rect> = vec![];
            for k in 0..5 {
                let barn = k == 2;
                let (bw, bd) = if barn {
                    (16.0, 12.0)
                } else {
                    (rf(10.0, 14.0), rf(8.0, 11.0))
                };
                let c = hr.at(
                    rf(-hr.hw + 16.0, hr.hw - 16.0),
                    -hr.hd + 14.0 + k as f32 * (hr.hd * 2.0 - 28.0) / 4.0,
                );
                let b = if ri(0, 2) == 0 {
                    Rect::new(c, hr.f, hr.s, bw, bd)
                } else {
                    Rect::new(c, hr.s, -hr.f, bw, bd)
                };
                if houses.iter().any(|u| overlaps(u, &b, 3.0)) {
                    continue;
                }
                houses.push(b);
                let wall = if barn {
                    c8(176, 52, 44)
                } else {
                    pal(&WALLS, ri(0, 6))
                };
                let (hh, rise) = if barn {
                    (14.0, 10.0)
                } else {
                    (9.0 + rf(0.0, 3.0), 7.0 + rf(0.0, 3.0))
                };
                self.props.push(Prop::Block {
                    r: b,
                    h: hh,
                    wall,
                    roof: tint(wall, 0.9),
                    windows: false,
                });
                self.props.push(Prop::House {
                    r: b,
                    h: hh,
                    rise,
                    wall,
                    roof: if barn {
                        c8(96, 70, 60)
                    } else {
                        pal(&ROOFS, ri(0, 4))
                    },
                });
            }
            self.props.push(Prop::Silo {
                c: hr.at(hr.hw - 8.0, hr.hd - 10.0),
                r: 6.0,
                h: 30.0,
            });
            self.used.push(r);
            placed += 1;
        }
    }

    fn turbines(&mut self, hgt: &Hgt, count: usize) {
        let mut placed = 0;
        for _ in 0..600 {
            if placed >= count {
                break;
            }
            let c = vec2(rf(LX.0, LX.1), rf(-200.0, 200.0));
            let r = Rect::square(c, 9.0);
            if self.fits(hgt, &r, 95.0, 110.0, 40.0) {
                self.place(
                    r,
                    Prop::Turbine {
                        c,
                        h: rf(62.0, 80.0),
                        seed: ri(0, 1000),
                    },
                );
                placed += 1;
            }
        }
    }

    fn mountains(&mut self, hgt: &Hgt) {
        let mesa = self.ti == 2;
        for _ in 0..220 {
            let (r, h) = (rf(90.0, 200.0), rf(90.0, 230.0));
            let c = vec2(rf(LX.0 - 60.0, LX.1 + 60.0), rf(-170.0, -10.0));
            let rect = Rect::square(c, r * 0.6);
            let (_, hi) = extent(hgt, &rect);
            if !visible(c, hi, r, h) || self.road.nearest(c).0 < r * 0.6 + 120.0 {
                continue;
            }
            if self.used.iter().any(|u| overlaps(u, &rect, -r * 0.25)) {
                continue;
            }
            if self.hides_road(&rect, hi, h) {
                continue;
            }
            self.place(
                rect,
                Prop::Mountain {
                    c,
                    r,
                    h,
                    seed: ri(0, 1000),
                    mesa,
                },
            );
        }
    }

    /// Motorboats and sailing boats out on open water.
    fn boats(&mut self, hgt: &Hgt, count: usize) {
        let mut placed = 0;
        for _ in 0..1500 {
            if placed >= count {
                break;
            }
            let c = vec2(rf(LX.0, LX.1), rf(LY.0, LY.1));
            let a = rf(0.0, TAU);
            let f = vec2(a.cos(), a.sin());
            let len = rf(9.0, 17.0);
            let r = Rect::new(c, f, vec2(-f.y, f.x), len, len * 0.38);
            // Afloat in water deep enough that no part of it touches the bottom.
            let wide = Rect::new(c, r.f, r.s, r.hw + 8.0, r.hd + 8.0);
            if extent(hgt, &wide).1 > WATER_H - 3.0 || !visible(c, WATER_H, len, 12.0) {
                continue;
            }
            if self.used.iter().any(|u| overlaps(u, &r, 18.0)) || !self.clear(&r, 70.0) {
                continue;
            }
            self.place(
                r,
                Prop::Boat {
                    r,
                    hull: pal(&BRIGHT, ri(0, BRIGHT.len())),
                    sail: ri(0, 3) == 0,
                },
            );
            placed += 1;
        }
    }

    /// A few big boulders standing well above the ground: round, oval, or odd and lumpy.
    fn boulders(&mut self, hgt: &Hgt) {
        // Tries to stand one boulder of half-length `rx` at `p`.
        let put = |s: &mut Self, p: Vec2, rx: f32, pad: f32| -> bool {
            let rx = rx * crate::tuning::boulder_size();
            let (ry, lump) = match ri(0, 3) {
                0 => (rx * rf(0.9, 1.0), 0.04),   // round
                1 => (rx * rf(0.45, 0.65), 0.06), // oval
                _ => (rx * rf(0.55, 0.9), 0.3),   // odd and knobbly
            };
            let h = rx * rf(0.8, 1.3);
            let rect = Rect::square(p, rx);
            if !on_land(p, rx * 1.35) || gh(hgt, p) < WATER_H + 3.0 || !s.fits(hgt, &rect, h, 80.0 + rx, pad) {
                return false;
            }
            s.place(
                rect,
                Prop::Boulder {
                    c: p,
                    rx,
                    ry,
                    h,
                    rot: rf(0.0, TAU),
                    lump,
                    seed: ri(0, 100000),
                },
            );
            true
        };
        let sp = spec::get();
        // (how many, tries) for a kind of boulder: the usual, or what was asked for with enough tries.
        let lim = |f: usize, usual: usize, tries: usize| match sp.feature(f) {
            Some(c) => (c, tries.max(c.saturating_mul(tries / usual.max(1)))),
            None => (usual, tries),
        };
        let anywhere = || vec2(rf(LX.0, LX.1), rf(LY.0, LY.1));
        // Mountain-like boulders: vast, tall and knobbly, placed first so they get the room.
        let mut peaks = 0;
        // Mountain-sized boulders came out broken (stretched, torn meshes), so none are placed.
        let _ = lim(spec::PEAKS, crate::tuning::count(crate::tuning::gen_peaks()), 60);
        let (peak_cap, peak_tries) = (0, 0);
        for _ in 0..peak_tries {
            if peaks >= peak_cap {
                break;
            }
            let p = anywhere();
            let rx = rf(90.0, 140.0) * crate::tuning::boulder_size();
            let h = rx * rf(1.2, 1.8);
            let rect = Rect::square(p, rx);
            if !on_land(p, rx * 1.35) || gh(hgt, p) < WATER_H + 3.0 || !self.fits(hgt, &rect, h, 80.0 + rx, 4.0) {
                continue;
            }
            self.place(
                rect,
                Prop::Boulder {
                    c: p,
                    rx,
                    ry: rx * rf(0.6, 0.9),
                    h,
                    rot: rf(0.0, TAU),
                    lump: rf(0.2, 0.32),
                    seed: ri(0, 100000),
                },
            );
            peaks += 1;
        }
        // Clumps of massive boulders: a heap of giants packed round a middle one.
        let mut clumps = 0;
        let (clump_cap, clump_tries) = lim(spec::CLUMPS, crate::tuning::count(crate::tuning::gen_clumps()), 40);
        for _ in 0..clump_tries {
            if clumps >= clump_cap {
                break;
            }
            let mid = anywhere();
            if !put(self, mid, rf(40.0, 62.0), 2.0) {
                continue;
            }
            clumps += 1;
            for _ in 0..24 {
                let a = rf(0.0, TAU);
                let p = mid + vec2(a.cos(), a.sin()) * rf(60.0, 150.0);
                put(self, p, rf(24.0, 52.0), 2.0);
            }
        }
        // Patches: a few even bigger boulders, each ringed by many smaller individual boulders
        // standing almost touching.
        let mut patches = 0;
        let (ring_cap, ring_tries) = lim(spec::RINGS, crate::tuning::count(crate::tuning::gen_rings()), 40);
        for _ in 0..ring_tries {
            if patches >= ring_cap {
                break;
            }
            let mid = anywhere();
            let big = rf(70.0, 95.0);
            if !put(self, mid, big, 1.0) {
                continue;
            }
            patches += 1;
            for _ in 0..60 {
                let a = rf(0.0, TAU);
                let rx = rf(10.0, 30.0);
                let p = mid + vec2(a.cos(), a.sin()) * rf(big * 0.8, big * 2.4);
                put(self, p, rx, 0.5);
            }
        }
        // Plenty of single boulders besides.
        let mut singles = 0;
        let (single_cap, single_tries) = lim(spec::SINGLES, crate::tuning::count(crate::tuning::gen_singles()), 200);
        for _ in 0..single_tries {
            if singles >= single_cap {
                break;
            }
            singles += put(self, anywhere(), rf(14.0, 34.0), 2.0) as usize;
        }
        for (f, n) in [
            (spec::PEAKS, peaks),
            (spec::CLUMPS, clumps),
            (spec::RINGS, patches),
            (spec::SINGLES, singles),
        ] {
            spec::note_feature(f, n);
        }
    }

    /// Loose rocks across the open land, from pebbles to huge boulders: the bigger, the rarer.
    fn rocks(&mut self, hgt: &Hgt) {
        // Normally up to 170 tries; asking for a number caps the rocks and gives enough tries.
        let cap = spec::get().feature(spec::ROCKS);
        let usual = crate::tuning::count(crate::tuning::gen_rock_tries());
        let tries = cap.map_or(usual, |c| usual.max(c.saturating_mul(3)));
        let mut placed = 0;
        for _ in 0..tries {
            if cap.is_some_and(|c| placed >= c) {
                break;
            }
            let p = vec2(rf(LX.0, LX.1), rf(LY.0, LY.1));
            let r = (3.0 + 42.0 * rf(0.0, 1.0).powi(8)) * crate::tuning::rock_size();
            // Boulders are squat; the huge ones stand a little taller.
            let height = r * rf(0.6, 0.85);
            let rect = Rect::square(p, r);
            if gh(hgt, p) < WATER_H + 3.0 {
                continue;
            }
            if self.fits(hgt, &rect, height, 60.0 + r, 1.5) {
                self.place(
                    rect,
                    Prop::Tree {
                        c: p,
                        r,
                        h: height,
                        kind: 4,
                        seed: ri(0, 100000),
                    },
                );
                placed += 1;
            }
        }
        spec::note_feature(spec::ROCKS, placed);
    }

    /// Random round patches of grass tufts and of bushes, each patch dense in the middle and
    /// thinning out towards its edge. Patch count, place, size and type all vary per map.
    fn patches(&mut self, hgt: &Hgt) {
        let drawn_patches = crate::tuning::draw(
            crate::tuning::gen_patches_min(),
            crate::tuning::gen_patches_max(),
        );
        let n_patches = spec::get().feature(spec::PATCHES).unwrap_or(drawn_patches);
        spec::note_feature(spec::PATCHES, n_patches);
        for _ in 0..n_patches {
            let bushes = rf(0.0, 1.0) < 0.4;
            let centre = vec2(rf(LX.0, LX.1), rf(LY.0, LY.1));
            let radius = (if bushes {
                rf(40.0, 85.0)
            } else {
                rf(60.0, 130.0)
            }) * crate::tuning::patch_size();
            let tries = (radius * radius / if bushes { 150.0 } else { 55.0 }) as usize;
            for _ in 0..tries {
                // Uniform over the disc, then pulled in so the middle is the thickest.
                let a = rf(0.0, TAU);
                let d = radius * rf(0.0, 1.0).sqrt() * rf(0.5, 1.0);
                let p = centre + vec2(a.cos(), a.sin()) * d;
                let (kind, r, h) = if bushes {
                    (3, rf(4.5, 8.0), rf(6.0, 9.5))
                } else {
                    (5, rf(3.0, 4.5), rf(4.0, 7.0))
                };
                let rect = Rect::square(p, r);
                if gh(hgt, p) < WATER_H + 3.0 {
                    continue;
                }
                if self.fits(hgt, &rect, h, 44.0, 0.5) {
                    self.place(
                        rect,
                        Prop::Tree {
                            c: p,
                            r,
                            h,
                            kind,
                            seed: ri(0, 100000),
                        },
                    );
                }
            }
        }
    }

    /// Forests, single trees, bushes, cacti and boulders, thickest in clumps.
    fn scatter(&mut self, hgt: &Hgt) {
        let ph = (rf(0.0, TAU), rf(0.0, TAU));
        let ti = self.ti;
        // Woods are random round patches; between them only a few lone trees stand.
        let sp = spec::get();
        let drawn_woods = crate::tuning::draw(
            crate::tuning::gen_woods_min(),
            crate::tuning::gen_woods_max(),
        );
        let n_woods = sp.feature(spec::WOODS).unwrap_or(drawn_woods);
        spec::note_feature(spec::WOODS, n_woods);
        // Chance that a spot outside a wood holds a lone tree.
        let lone = sp
            .feature(spec::LONE_TREES)
            .map_or(crate::tuning::gen_lone_trees() / 100.0, |p| p as f32 / 100.0);
        spec::note_feature(spec::LONE_TREES, (lone * 100.0).round() as usize);
        let woods: Vec<(Vec2, f32)> = (0..n_woods)
            .map(|_| {
                (
                    vec2(rf(LX.0, LX.1), rf(LY.0, LY.1)),
                    rf(70.0, 160.0) * crate::tuning::wood_size(),
                )
            })
            .collect();
        let mut y = LY.0;
        while y < LY.1 {
            let mut x = LX.0;
            while x < LX.1 {
                let p = vec2(x + rf(-8.0, 8.0), y + rf(-8.0, 8.0));
                x += 15.0;
                // A wobbly edge, so a wood is not a perfect disc.
                let wobble = 0.15
                    * ((p.x * 0.031 + p.y * 0.027 + ph.0).sin()
                        + (p.x * 0.017 - p.y * 0.023 + ph.1).cos());
                let forest = woods
                    .iter()
                    .any(|(c, rad)| (p - *c).length() / rad + wobble < 1.0);
                let chance = match (ti, forest) {
                    (2, true) => 0.5,
                    (2, false) => lone,
                    (_, true) => 0.95,
                    (_, false) => lone,
                };
                if rf(0.0, 1.0) > chance {
                    continue;
                }
                let seed = ri(0, 100000);
                let roll = rf(0.0, 1.0);
                // (kind, radius, height): 0 round tree, 1 pine, 2 cactus, 3 bush, 4 boulder
                let (kind, r, h) = match ti {
                    2 => {
                        if roll < 0.5 {
                            (2, 3.0, rf(14.0, 26.0))
                        } else if roll < 0.8 {
                            (4, rf(5.0, 10.0), 0.0)
                        } else {
                            (3, rf(5.0, 8.0), rf(6.0, 9.0))
                        }
                    }
                    3 => {
                        if roll < 0.78 {
                            (1, rf(8.0, 12.0), rf(28.0, 46.0))
                        } else if roll < 0.9 {
                            (4, rf(5.0, 10.0), 0.0)
                        } else {
                            (3, rf(5.0, 8.0), rf(6.0, 9.0))
                        }
                    }
                    4 => {
                        if roll < 0.65 {
                            (0, rf(9.0, 14.0), rf(24.0, 36.0))
                        } else if roll < 0.9 {
                            (1, rf(8.0, 12.0), rf(28.0, 42.0))
                        } else {
                            (3, rf(5.0, 8.0), rf(6.0, 9.0))
                        }
                    }
                    _ => {
                        if roll < 0.55 {
                            (0, rf(9.0, 14.0), rf(24.0, 36.0))
                        } else if roll < 0.85 {
                            (1, rf(8.0, 12.0), rf(28.0, 44.0))
                        } else if roll < 0.95 {
                            (3, rf(5.0, 8.0), rf(6.0, 9.0))
                        } else {
                            (4, rf(5.0, 9.0), 0.0)
                        }
                    }
                };
                // Trees (not boulders) are scaled by the tuner's tree size.
                let (r, h) = if kind == 4 {
                    (r, h)
                } else {
                    (
                        r * crate::tuning::tree_size(),
                        h * crate::tuning::tree_size(),
                    )
                };
                let height = if kind == 4 { r * 0.7 } else { h };
                let rect = Rect::square(p, r);
                if gh(hgt, p) < WATER_H + 3.0 {
                    continue;
                }
                // Road edge + barrier is 76: leave room beyond it so crowns and cacti never sit
                // on the kerb (tall ones are drawn shifted up the screen, over the barrier).
                let clearance = 76.0 + 8.0 + height * 0.3;
                if self.fits(hgt, &rect, height, clearance, 1.5) {
                    self.place(
                        rect,
                        Prop::Tree {
                            c: p,
                            r,
                            h: height,
                            kind,
                            seed,
                        },
                    );
                }
            }
            y += 15.0;
        }
    }
}

/// Decide what goes where, levelling the ground under the big things as it goes.
pub(super) fn plan(ti: usize, road: &Road, parts: &[Part], hgt: &mut [Vec<f32>]) -> Scenery {
    let mut pl = Planner {
        road,
        used: vec![],
        props: vec![],
        ti,
    };
    // Buildings (pit garages, stands, city blocks, car parks, villages) are switched off for now.
    let _ = parts;
    pl.scatter(hgt);
    pl.rocks(hgt);
    pl.boulders(hgt);
    pl.patches(hgt);
    Scenery {
        props: pl.props,
        ti,
    }
}

// ---------------------------------------------------------------- building the shapes

impl Scenery {
    pub(super) fn emit(&self, hgt: &Hgt, out: &mut Builder) {
        for p in &self.props {
            match p {
                Prop::Block {
                    r,
                    h,
                    wall,
                    roof,
                    windows: w,
                } => {
                    let (lo, hi) = extent(hgt, r);
                    cuboid(out, r, lo - 2.0, hi + h, *wall, *roof);
                    if *w {
                        windows(
                            out,
                            r,
                            hi,
                            hi + h,
                            (r.c.x as i32 as usize)
                                .wrapping_mul(31)
                                .wrapping_add(r.c.y as i32 as usize),
                        );
                    }
                }
                Prop::House {
                    r,
                    h,
                    rise,
                    wall,
                    roof,
                } => {
                    let (_, hi) = extent(hgt, r);
                    gable(out, r, hi + h, *rise, *wall, *roof);
                }
                Prop::Garage { r, team } => garage(out, hgt, r, *team),
                Prop::Stand {
                    r,
                    tiers,
                    canopy,
                    seed,
                } => stand(out, hgt, r, *tiers, *canopy, *seed),
                Prop::Strip { r, h, col } => {
                    let (lo, hi) = extent(hgt, r);
                    cuboid(out, r, lo - 1.0, hi + h, *col, tint(*col, 1.08));
                }
                Prop::Lot { r, seed } => lot(out, hgt, r, *seed),
                Prop::Field { r, seed } => field(out, hgt, r, *seed),
                Prop::Gantry { a, b } => gantry(out, hgt, *a, *b),
                Prop::Tree {
                    c,
                    r,
                    h,
                    kind,
                    seed,
                } => tree(out, hgt, self.ti, *c, *r, *h, *kind, *seed),
                Prop::Boulder {
                    c,
                    rx,
                    ry,
                    h,
                    rot,
                    lump,
                    seed,
                } => boulder(out, hgt, self.ti, *c, (*rx, *ry), *h, (*rot, *lump), *seed),
                Prop::Mountain {
                    c,
                    r,
                    h,
                    seed,
                    mesa,
                } => mountain(out, hgt, self.ti, *c, *r, *h, *seed, *mesa),
                Prop::Turbine { c, h, seed } => turbine(out, hgt, *c, *h, *seed),
                Prop::Silo { c, r, h } => {
                    let z = gh(hgt, *c);
                    prism(out, *c, *r, z - 2.0, z + h, 8, c8(206, 208, 214));
                    cone(
                        out,
                        *c,
                        *r + 0.6,
                        z + h,
                        z + h + 6.0,
                        8,
                        c8(150, 154, 164),
                        3,
                    );
                }
                Prop::Boat { r, hull, sail } => boat(out, r, *hull, *sail),
                Prop::Lamp { c, h } => {
                    let z = gh(hgt, *c);
                    cuboid(
                        out,
                        &Rect::square(*c, 0.7),
                        z - 1.0,
                        z + h,
                        c8(90, 92, 100),
                        c8(110, 112, 120),
                    );
                    let hw = 3.0 + (*h - 24.0).max(0.0) * 0.45;
                    cuboid(
                        out,
                        &Rect::new(*c, vec2(1.0, 0.0), vec2(0.0, 1.0), hw, 1.4),
                        z + h,
                        z + h + 2.0 + (hw - 3.0) * 0.3,
                        c8(120, 122, 130),
                        c8(255, 244, 190),
                    );
                }
            }
        }
    }
}

fn garage(out: &mut Builder, hgt: &Hgt, r: &Rect, team: Color) {
    let (lo, hi) = extent(hgt, r);
    let h = 14.0;
    cuboid(
        out,
        r,
        lo - 2.0,
        hi + h,
        c8(228, 228, 234),
        c8(156, 158, 168),
    );
    // Team colour stripe round the roof edge and a couple of roof units.
    let rim = Rect::new(r.c, r.f, r.s, r.hw, r.hd);
    for (a, b, n) in walls(&rim) {
        if n.y > -0.05 {
            wall(out, a, b, hi + h - 3.0, hi + h, tint(team, side_k(n)));
        }
    }
    let stripe = [
        r.at(-r.hw, -r.hd),
        r.at(r.hw, -r.hd),
        r.at(r.hw, -r.hd + 5.0),
        r.at(-r.hw, -r.hd + 5.0),
    ]
    .map(|q| v3(q, hi + h + 0.15));
    out.poly(&stripe, team);
    cuboid(
        out,
        &Rect::new(r.at(-8.0, 4.0), r.f, r.s, 4.0, 3.0),
        hi + h,
        hi + h + 2.5,
        c8(190, 192, 200),
        c8(210, 212, 218),
    );
    cuboid(
        out,
        &Rect::new(r.at(9.0, 4.0), r.f, r.s, 5.0, 3.5),
        hi + h,
        hi + h + 2.0,
        c8(190, 192, 200),
        c8(210, 212, 218),
    );
    // The roll-up door on the side facing the track (if the camera can see it).
    let n = -r.s;
    if n.y > 0.05 {
        let (a, b) = (
            r.at(-r.hw + 4.0, -r.hd - 0.35),
            r.at(r.hw - 4.0, -r.hd - 0.35),
        );
        wall(out, a, b, hi, hi + 9.5, c8(48, 52, 64));
        wall(out, a, b, hi + 9.5, hi + 11.5, tint(team, 0.95));
    }
}

fn stand(out: &mut Builder, hgt: &Hgt, r: &Rect, tiers: usize, canopy: bool, seed: usize) {
    let (lo, hi) = extent(hgt, r);
    let th = 4.0;
    let dt = 2.0 * r.hd / tiers as f32;
    let concrete = c8(176, 176, 184);
    let seats = [
        pal(&BRIGHT, seed),
        pal(&BRIGHT, seed + 3),
        c8(236, 236, 240),
    ];
    let p = |a: f32, b: f32, z: f32| v3(r.at(a, b), z);
    let tn = -r.s; // faces the track
    let top = hi + tiers as f32 * th;
    for t in 0..tiers {
        let (b0, z1) = (-r.hd + t as f32 * dt, hi + (t + 1) as f32 * th);
        let z0 = if t == 0 { lo - 2.0 } else { hi + t as f32 * th };
        if tn.y > -0.05 {
            out.poly(
                &[
                    p(-r.hw, b0, z0),
                    p(r.hw, b0, z0),
                    p(r.hw, b0, z1),
                    p(-r.hw, b0, z1),
                ],
                tint(concrete, side_k(tn)),
            );
        }
        // Seats in colour blocks, and the people sitting on them.
        let mut a = -r.hw;
        let mut blk = 0;
        while a < r.hw - 0.5 {
            let a1 = (a + 14.0).min(r.hw);
            out.poly(
                &[
                    p(a, b0, z1),
                    p(a1, b0, z1),
                    p(a1, b0 + dt, z1),
                    p(a, b0 + dt, z1),
                ],
                tint(seats[(blk + t) % 3], 0.95),
            );
            blk += 1;
            a = a1;
        }
        let mut a = -r.hw + 3.0;
        let mut k = 0;
        while a < r.hw - 2.0 {
            if h2(seed * 13 + t, k) > 0.16 {
                let shirt = pal(&SHIRTS, (h2(seed + k, t * 7) * 8.0) as usize);
                let head = if h2(k, seed + t) < 0.5 {
                    c8(236, 200, 160)
                } else {
                    c8(120, 80, 50)
                };
                let q = Rect::new(r.at(a, b0 + dt * 0.55), r.f, r.s, 1.3, 1.2);
                cuboid(out, &q, z1, z1 + 3.0, shirt, head);
            }
            a += 4.0;
            k += 1;
        }
    }
    // Back and end walls.
    let back = r.s;
    if back.y > -0.05 {
        out.poly(
            &[
                p(-r.hw, r.hd, lo - 2.0),
                p(r.hw, r.hd, lo - 2.0),
                p(r.hw, r.hd, top),
                p(-r.hw, r.hd, top),
            ],
            tint(concrete, side_k(back) * 0.9),
        );
    }
    for e in [-1.0f32, 1.0] {
        let n = r.f * e;
        if n.y > -0.05 {
            for t in 0..tiers {
                let b0 = -r.hd + t as f32 * dt;
                let z1 = hi + (t + 1) as f32 * th;
                out.poly(
                    &[
                        p(e * r.hw, b0, lo - 2.0),
                        p(e * r.hw, r.hd, lo - 2.0),
                        p(e * r.hw, r.hd, z1),
                        p(e * r.hw, b0, z1),
                    ],
                    tint(concrete, side_k(n) * 0.9),
                );
            }
        }
    }
    if canopy {
        let z = top + 13.0;
        for a in [-r.hw + 2.0, 0.0, r.hw - 2.0] {
            cuboid(
                out,
                &Rect::new(r.at(a, r.hd - 1.5), r.f, r.s, 0.9, 0.9),
                lo,
                z,
                c8(210, 210, 216),
                c8(220, 220, 226),
            );
        }
        let roof = Rect::new(
            r.at(0.0, r.hd * 0.35),
            r.f,
            r.s,
            r.hw + 3.0,
            r.hd * 0.75 + 2.0,
        );
        cuboid(
            out,
            &roof,
            z,
            z + 1.8,
            pal(&BRIGHT, seed + 1),
            tint(pal(&BRIGHT, seed + 1), 1.08),
        );
    }
}

fn lot(out: &mut Builder, hgt: &Hgt, r: &Rect, seed: usize) {
    let (_, hi) = extent(hgt, r);
    let z = hi + 0.6;
    let p = |a: f32, b: f32, z: f32| v3(r.at(a, b), z);
    out.poly(
        &[
            p(-r.hw, -r.hd, z),
            p(r.hw, -r.hd, z),
            p(r.hw, r.hd, z),
            p(-r.hw, r.hd, z),
        ],
        c8(76, 78, 86),
    );
    // Stall lines and parked cars on both sides of a middle aisle.
    let stalls = ((2.0 * r.hw - 8.0) / 16.0).floor() as usize;
    for side in [-1.0f32, 1.0] {
        for j in 0..=stalls {
            let a = -r.hw + 4.0 + 16.0 * j as f32;
            out.poly(
                &[
                    p(a - 0.4, side * 12.0, z + 0.1),
                    p(a + 0.4, side * 12.0, z + 0.1),
                    p(a + 0.4, side * 40.0, z + 0.1),
                    p(a - 0.4, side * 40.0, z + 0.1),
                ],
                c8(226, 226, 230),
            );
            if j < stalls && h2(seed + j, (side * 3.0 + 5.0) as usize) < 0.68 {
                let body = pal(
                    &CAR_COLS,
                    (h2(j, seed + (side + 2.0) as usize) * 8.0) as usize,
                );
                let c = r.at(a + 8.0, side * 26.0);
                let car = Rect::new(c, r.s, r.f, 11.0, 5.6);
                cuboid(out, &car, z, z + 4.2, body, tint(body, 1.08));
                let cab = Rect::new(c, r.s, r.f, 5.5, 4.8);
                cuboid(
                    out,
                    &cab,
                    z + 4.2,
                    z + 7.2,
                    c8(58, 70, 92),
                    tint(body, 0.96),
                );
            }
        }
    }
}

fn field(out: &mut Builder, hgt: &Hgt, r: &Rect, seed: usize) {
    let (_, hi) = extent(hgt, r);
    let z = hi + 0.5;
    let p = |a: f32, b: f32| v3(r.at(a, b), z);
    let cols = [
        (196, 170, 70),
        (112, 150, 62),
        (150, 112, 62),
        (88, 128, 60),
    ];
    let base = pal(&cols, seed);
    let n = (r.hd * 2.0 / 7.0).floor() as usize;
    for k in 0..n {
        let (b0, b1) = (-r.hd + 7.0 * k as f32, -r.hd + 7.0 * k as f32 + 5.0);
        out.poly(
            &[p(-r.hw, b0), p(r.hw, b0), p(r.hw, b1), p(-r.hw, b1)],
            tint(base, if k % 2 == 0 { 1.0 } else { 0.84 }),
        );
    }
}

fn gantry(out: &mut Builder, hgt: &Hgt, a: Vec2, b: Vec2) {
    let (za, zb) = (gh(hgt, a), gh(hgt, b));
    for (c, z) in [(a, za), (b, zb)] {
        cuboid(
            out,
            &Rect::square(c, 2.4),
            z - 2.0,
            z + 48.0,
            c8(60, 62, 72),
            c8(80, 82, 92),
        );
    }
    let z = za.max(zb);
    let d = (b - a).normalize_or_zero();
    let len = a.distance(b);
    let s = vec2(-d.y, d.x);
    let n = (len / 8.0).ceil() as usize;
    // A chequered banner two rows deep, and a red light bar above it.
    for row in 0..2 {
        for k in 0..n {
            let chk = (k + row) % 2 == 0;
            let c = a + d * (4.0 + 8.0 * k as f32).min(len);
            let seg = Rect::new(c, d, s, 4.0, 2.0);
            let (z0, z1) = (z + 38.0 + row as f32 * 4.0, z + 42.0 + row as f32 * 4.0);
            cuboid(
                out,
                &seg,
                z0,
                z1,
                if chk {
                    c8(244, 244, 246)
                } else {
                    c8(22, 22, 26)
                },
                if chk {
                    c8(244, 244, 246)
                } else {
                    c8(22, 22, 26)
                },
            );
        }
    }
    cuboid(
        out,
        &Rect::new((a + b) / 2.0, d, s, len / 2.0 + 2.0, 2.4),
        z + 46.0,
        z + 49.0,
        c8(210, 40, 40),
        c8(230, 70, 60),
    );
}

/// A big rounded boulder: a lumpy ellipsoid (`radii` along and across `rot`) resting on the
/// ground with its lower part sunk in. `shape` is (`rot`, `lump`).
fn boulder(
    out: &mut Builder,
    hgt: &Hgt,
    ti: usize,
    c: Vec2,
    radii: (f32, f32),
    h: f32,
    shape: (f32, f32),
    seed: usize,
) {
    let (rx, ry) = radii;
    let (rot, lump) = shape;
    let col = match ti {
        2 => c8(176, 128, 96),
        3 => c8(150, 156, 168),
        _ => c8(124, 122, 118),
    };
    let col = tint(col, 0.85 + 0.3 * h2(seed, 5));
    let gz = gh(hgt, c);
    let zc = gz + h * 0.3;
    const RINGS: usize = 5;
    const SEGS: usize = 12;
    let (sr, cr) = rot.sin_cos();
    let point = |k: usize, i: usize| {
        let phi = -0.5 + (std::f32::consts::FRAC_PI_2 + 0.5) * k as f32 / RINGS as f32;
        if k == RINGS {
            return v3(c, zc + h * 0.7 * (1.0 + lump * (h2(seed, 99) - 0.5)));
        }
        let a = TAU * i as f32 / SEGS as f32;
        let bump = 1.0 + lump * 2.0 * (h2(seed + i, k * 7) - 0.5);
        let (u, v) = (
            a.cos() * rx * phi.cos() * bump,
            a.sin() * ry * phi.cos() * bump,
        );
        v3(
            c + vec2(u * cr - v * sr, u * sr + v * cr),
            zc + h * 0.7 * phi.sin() * bump,
        )
    };
    let inside = v3(c, zc);
    for k in 0..RINGS {
        for i in 0..SEGS {
            let j = (i + 1) % SEGS;
            let jit = 0.82 + 0.28 * h2(seed + i, k * 3 + 1);
            if k + 1 == RINGS {
                facet(
                    out,
                    &[point(k, i), point(k, j), point(RINGS, 0)],
                    inside,
                    col,
                    jit,
                );
            } else {
                facet(
                    out,
                    &[point(k, i), point(k, j), point(k + 1, j), point(k + 1, i)],
                    inside,
                    col,
                    jit,
                );
            }
        }
    }
}

fn tree(out: &mut Builder, hgt: &Hgt, ti: usize, c: Vec2, r: f32, h: f32, kind: u8, seed: usize) {
    let z = gh(hgt, c) - 1.0;
    let trunk = c8(96, 66, 42);
    let round = [(46, 120, 50), (60, 140, 56), (38, 104, 46), (78, 150, 60)];
    let autumn = [(206, 100, 30), (184, 62, 30), (214, 170, 44), (150, 90, 30)];
    let pine = [(28, 92, 52), (36, 108, 60), (24, 80, 50)];
    match kind {
        0 => {
            let col = if ti == 4 {
                pal(&autumn, seed)
            } else {
                pal(&round, seed)
            };
            cuboid(
                out,
                &Rect::square(c, 1.7),
                z,
                z + h * 0.45,
                trunk,
                tint(trunk, 1.1),
            );
            blob(out, c, r, z + h * 0.3, z + h, 7, col, seed);
        }
        1 => {
            let col = pal(&pine, seed);
            let snow = c8(240, 244, 250);
            cuboid(
                out,
                &Rect::square(c, 1.5),
                z,
                z + h * 0.25,
                trunk,
                tint(trunk, 1.1),
            );
            let k = if ti == 3 { 0.45 } else { 0.0 };
            cone(
                out,
                c,
                r,
                z + h * 0.18,
                z + h * 0.58,
                7,
                mix(col, snow, k * 0.7),
                seed,
            );
            cone(
                out,
                c,
                r * 0.75,
                z + h * 0.40,
                z + h * 0.80,
                7,
                mix(col, snow, k),
                seed + 1,
            );
            cone(
                out,
                c,
                r * 0.5,
                z + h * 0.62,
                z + h,
                7,
                mix(col, snow, k * 1.3),
                seed + 2,
            );
        }
        2 => {
            let g = c8(70, 132, 74);
            cuboid(out, &Rect::square(c, 1.8), z, z + h, g, tint(g, 1.12));
            for sg in [-1.0f32, 1.0] {
                let arm = c + vec2(sg * 4.2, 0.0);
                cuboid(
                    out,
                    &Rect::new(
                        c + vec2(sg * 2.6, 0.0),
                        vec2(1.0, 0.0),
                        vec2(0.0, 1.0),
                        1.6,
                        1.1,
                    ),
                    z + h * 0.35,
                    z + h * 0.35 + 2.2,
                    g,
                    tint(g, 1.1),
                );
                cuboid(
                    out,
                    &Rect::square(arm, 1.1),
                    z + h * 0.35,
                    z + h * (0.62 + 0.1 * sg),
                    g,
                    tint(g, 1.12),
                );
            }
        }
        3 => {
            let col = match ti {
                2 => c8(150, 132, 74),
                3 => c8(120, 150, 130),
                4 => pal(&autumn, seed + 2),
                _ => pal(&round, seed + 1),
            };
            blob(out, c, r, z, z + h, 6, col, seed);
        }
        5 => {
            // A tuft of grass: a few thin blades leaning out from a common root.
            let blades = match ti {
                2 => [(168, 150, 84), (150, 132, 70), (184, 164, 96)],
                3 => [(176, 190, 180), (160, 176, 168), (196, 206, 200)],
                4 => [(150, 140, 50), (176, 130, 40), (128, 130, 52)],
                _ => [(70, 150, 56), (92, 168, 64), (54, 128, 50)],
            };
            for i in 0..4 {
                let a = TAU * (i as f32 + 0.6 * h2(seed, i)) / 4.0;
                let o = c + vec2(a.cos(), a.sin()) * r * 0.55;
                let bh = h * (0.7 + 0.5 * h2(seed + 3, i));
                cone(
                    out,
                    o,
                    r * 0.5,
                    z,
                    z + bh,
                    4,
                    pal(&blades, seed + i),
                    seed + i,
                );
            }
        }
        _ => {
            let col = match ti {
                2 => c8(176, 128, 96),
                3 => c8(150, 156, 168),
                _ => c8(124, 122, 118),
            };
            // Bigger rocks get more facets, and each has its own tone.
            let col = tint(col, 0.85 + 0.3 * h2(seed, 5));
            blob(
                out,
                c,
                r,
                z,
                z + h,
                (6 + (r / 6.0) as usize).min(12),
                col,
                seed,
            );
        }
    }
}

fn mountain(
    out: &mut Builder,
    hgt: &Hgt,
    ti: usize,
    c: Vec2,
    r: f32,
    h: f32,
    seed: usize,
    mesa: bool,
) {
    let z0 = gh(hgt, c) - 6.0;
    let n = 9;
    let (low, high, snow) = match ti {
        2 => (c8(176, 108, 70), c8(208, 142, 92), false),
        3 => (c8(150, 164, 184), c8(236, 240, 248), true),
        4 => (c8(108, 82, 48), c8(132, 120, 108), h > 150.0),
        _ => (c8(70, 110, 66), c8(128, 124, 120), h > 150.0),
    };
    let pt = |rad: f32, z: f32, i: usize, lvl: usize| {
        let a = TAU * (i as f32 + 0.35 * h2(seed + lvl, i)) / n as f32;
        v3(
            c + vec2(a.cos(), a.sin()) * rad * (0.85 + 0.3 * h2(seed * 3 + lvl, i + 11)),
            z,
        )
    };
    let inside = v3(c, z0 + h * 0.25);
    let apex = v3(c + vec2(rf(-0.1, 0.1), rf(-0.1, 0.1)) * r * 0.0, z0 + h);
    let (rm, zm) = if mesa {
        (r * 0.72, z0 + h * 0.8)
    } else {
        (r * 0.5, z0 + h * 0.55)
    };
    for i in 0..n {
        let j = (i + 1) % n;
        let band = if mesa {
            mix(low, high, 0.5 * (i % 2) as f32 + 0.25)
        } else {
            mix(low, high, 0.35)
        };
        facet(
            out,
            &[
                pt(r, z0, i, 0),
                pt(r, z0, j, 0),
                pt(rm, zm, j, 1),
                pt(rm, zm, i, 1),
            ],
            inside,
            band,
            0.85 + 0.3 * h2(seed, i),
        );
        if mesa {
            facet(
                out,
                &[
                    pt(rm, zm, i, 1),
                    pt(rm, zm, j, 1),
                    pt(rm * 0.8, z0 + h, j, 2),
                    pt(rm * 0.8, z0 + h, i, 2),
                ],
                inside,
                mix(high, c8(226, 170, 120), 0.4),
                0.9 + 0.2 * h2(seed + 5, i),
            );
        } else {
            let cap = if snow { c8(244, 246, 252) } else { high };
            let upper = if snow && h > 120.0 {
                cap
            } else {
                mix(low, high, 0.8)
            };
            facet(
                out,
                &[pt(rm, zm, i, 1), pt(rm, zm, j, 1), apex],
                inside,
                upper,
                0.9 + 0.25 * h2(seed + 9, i),
            );
        }
    }
    if mesa {
        let top: Vec<Vec3> = (0..n).map(|i| pt(rm * 0.8, z0 + h, i, 2)).collect();
        out.poly(&top, c8(222, 164, 112));
    }
}

/// A small boat floating at the water line: a pointed hull, a deck and either a cabin or a mast
/// and sail.
fn boat(out: &mut Builder, r: &Rect, hull: Color, sail: bool) {
    let z = WATER_H;
    let (top, bot) = (z + 3.0, z - 2.0);
    // Outline going round the hull: bow, then the starboard side, stern, and the port side.
    let ring = |k: f32| -> [Vec2; 5] {
        [
            r.at(r.hw * k, 0.0),
            r.at(r.hw * 0.35 * k, r.hd * k),
            r.at(-r.hw * k, r.hd * 0.8 * k),
            r.at(-r.hw * k, -r.hd * 0.8 * k),
            r.at(r.hw * 0.35 * k, -r.hd * k),
        ]
    };
    let (up, down) = (ring(1.0), ring(0.7));
    let inside = v3(r.c, z);
    for i in 0..5 {
        let j = (i + 1) % 5;
        facet(
            out,
            &[
                v3(down[i], bot),
                v3(down[j], bot),
                v3(up[j], top),
                v3(up[i], top),
            ],
            inside,
            hull,
            1.0,
        );
    }
    let deck: Vec<Vec3> = up.iter().map(|&p| v3(p, top)).collect();
    out.poly(&deck, c8(214, 190, 150));
    if sail {
        let mast = r.at(r.hw * 0.1, 0.0);
        let mh = r.hw * 1.9;
        cuboid(
            out,
            &Rect::square(mast, 0.5),
            top,
            top + mh,
            c8(90, 80, 70),
            c8(90, 80, 70),
        );
        // A flat sheet, so it is drawn whichever way it faces, shaded by which side is lit.
        out.poly(
            &[
                v3(mast, top + 2.0),
                v3(mast, top + mh),
                v3(r.at(-r.hw * 0.85, 0.0), top + 2.0),
            ],
            tint(c8(246, 244, 236), side_k(r.s * r.s.y.signum())),
        );
    } else {
        let cab = Rect::new(r.at(-r.hw * 0.25, 0.0), r.f, r.s, r.hw * 0.32, r.hd * 0.6);
        cuboid(
            out,
            &cab,
            top,
            top + 4.5,
            c8(240, 240, 242),
            c8(60, 80, 110),
        );
    }
}

fn turbine(out: &mut Builder, hgt: &Hgt, c: Vec2, h: f32, seed: usize) {
    let z = gh(hgt, c) - 1.5;
    let white = c8(238, 240, 244);
    cuboid(
        out,
        &Rect::square(c, 1.7),
        z,
        z + h,
        white,
        tint(white, 1.04),
    );
    cuboid(
        out,
        &Rect::new(c, vec2(1.0, 0.0), vec2(0.0, 1.0), 2.2, 4.5),
        z + h,
        z + h + 3.5,
        white,
        tint(white, 1.04),
    );
    let hub = vec3(c.x, c.y + 5.0, z + h + 1.8);
    let len = h * 0.46;
    let a0 = TAU * h2(seed, 3);
    for k in 0..3 {
        let a = a0 + TAU * k as f32 / 3.0;
        let (d, pr) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
        let at = |along: f32, side: f32| {
            vec3(
                hub.x + d.x * along + pr.x * side,
                hub.y,
                hub.z + d.y * along + pr.y * side,
            )
        };
        out.poly(
            &[at(1.5, 1.3), at(len, 0.3), at(len, -0.1), at(1.5, -0.9)],
            tint(white, 0.97),
        );
    }
    cuboid(
        out,
        &Rect::square(vec2(hub.x, hub.y), 1.6),
        hub.z - 1.6,
        hub.z + 1.6,
        c8(170, 174, 182),
        c8(190, 194, 200),
    );
}
