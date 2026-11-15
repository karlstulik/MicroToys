//! Building the road and terrain meshes, and small polygon helpers.

use super::*;

/// Depth of a world point for the depth buffer: points further down the map (towards the
/// camera) and higher up are nearer. The ratio matches the view's tilt, so every pixel ends up
/// showing whatever is truly in front.
pub fn depth_z(p: Vec2, h: f32) -> f32 {
    ((p.y + 1.1 * h) - SCREEN_H * 0.55) / (SCREEN_H * 1.1)
}

/// Add a world point to a mesh. The mesh is in screen space: x right, y up (so screen y is negated)
/// and z is the depth used by the depth buffer.
pub(super) fn vertex(m: &mut GMesh, v: Vec3, col: Color) -> u32 {
    let s = project3(vec2(v.x, v.y), v.z);
    m.push(
        [s.x, -s.y, depth_z(vec2(v.x, v.y), v.z)],
        [
            (v.x - LAND_ORIGIN.x) / LAND_W as f32,
            (v.y - LAND_ORIGIN.y) / LAND_H as f32,
        ],
        col,
    )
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

/// Road surface and barriers.
pub(super) fn build_road_meshes(
    road: &Road,
    th: &Theme,
    textured: &mut Builder,
    plain: &mut Builder,
    water: &mut Builder,
) {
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

    for i in 0..n {
        let j = (i + 1) % n;
        // Road top, reaching just under the barriers so no gap can show.
        let (hi, hj) = (road.hw[i], road.hw[j]);
        let top = [
            at(i, -hi - 2.0, 0.0),
            at(i, hi + 2.0, 0.0),
            at(j, hj + 2.0, 0.0),
            at(j, -hj - 2.0, 0.0),
        ];
        let normal = (top[3] - top[0]).cross(top[1] - top[0]);
        let lit = lighting(normal);
        textured.poly(&top, Color::new(lit, lit, lit, 1.0));

        // Striped tyre barriers, a stripe every 16px.
        let stripe = if (i / 2) % 2 == 0 {
            c(th.stripe_a.0, th.stripe_a.1, th.stripe_a.2)
        } else {
            c(th.stripe_b.0, th.stripe_b.1, th.stripe_b.2)
        };
        for side in [-1.0f32, 1.0] {
            let (ai, aj) = (side * hi, side * hj);
            let (bi, bj) = (side * (hi + BARRIER), side * (hj + BARRIER));
            let face_in = 0.55 + 0.45 * (-side * (road.nrm[i].y)).max(0.0);
            let face_out = 0.45 + 0.4 * (side * (road.nrm[i].y)).max(0.0);
            plain.poly(
                &[
                    at(i, ai, 0.0),
                    at(j, aj, 0.0),
                    at(j, aj, WALL_H),
                    at(i, ai, WALL_H),
                ],
                shade(stripe, face_in),
            );
            // The outer face reaches below the land so it always meets the ground.
            plain.poly(
                &[
                    at(i, bi, -8.0),
                    at(j, bj, -8.0),
                    at(j, bj, WALL_H),
                    at(i, bi, WALL_H),
                ],
                shade(stripe, face_out),
            );
            plain.poly(
                &[
                    at(i, ai, WALL_H),
                    at(i, bi, WALL_H),
                    at(j, bj, WALL_H),
                    at(j, aj, WALL_H),
                ],
                stripe,
            );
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
        water.poly(
            &ring,
            Color::new(
                th.water.0 + 0.05,
                th.water.1 + 0.05,
                th.water.2 + 0.05,
                0.78,
            ),
        );
    }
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
            for t in tris {
                let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
                let avg = (t[0].z + t[1].z + t[2].z) / 3.0;
                // Flat shading, with steep faces turning to bare earth and holes darkening.
                let lit = lighting(normal);
                let earth = ((1.0 - normal.z.abs()) * 2.2).clamp(0.0, 0.8);
                let dark = if avg < WATER_H { 0.8 } else { 1.0 };
                let k = lit * dark;
                textured.poly(
                    &t,
                    Color::new(
                        k * (1.0 - 0.1 * earth),
                        k * (1.0 - 0.3 * earth),
                        k * (1.0 - 0.5 * earth),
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
