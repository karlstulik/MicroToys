//! Tiled 32x32 texture patterns, map themes and the painted land picture.

use super::*;

pub(super) const PAT: usize = 32;
pub(super) type Pixels = Vec<[u8; 4]>;

pub(super) fn rgb(c: (i32, i32, i32), jitter: i32) -> [u8; 4] {
    let j = if jitter > 0 {
        rand::gen_range(-jitter, jitter + 1)
    } else {
        0
    };
    let f = |v: i32| (v + j).clamp(0, 255) as u8;
    [f(c.0), f(c.1), f(c.2), 255]
}

pub(super) fn paint(f: impl Fn(usize, usize) -> [u8; 4]) -> Pixels {
    (0..PAT * PAT).map(|i| f(i % PAT, i / PAT)).collect()
}

pub(super) fn spots(count: usize) -> Vec<(i32, i32)> {
    (0..count)
        .map(|_| {
            (
                rand::gen_range(0, PAT as i32),
                rand::gen_range(0, PAT as i32),
            )
        })
        .collect()
}

pub(super) fn near_spot(sp: &[(i32, i32)], x: usize, y: usize, r: i32) -> bool {
    sp.iter()
        .any(|&(sx, sy)| (sx - x as i32).pow(2) + (sy - y as i32).pow(2) <= r * r)
}

pub(super) fn road_pattern(s: Surface, variant: usize) -> Pixels {
    match s {
        Surface::Dirt => {
            let sp = spots(6);
            paint(|x, y| match variant {
                1 if near_spot(&sp, x, y, 1) => rgb((190, 150, 100), 6), // pebbles
                2 if (x + y) % 11 < 2 => rgb((115, 78, 44), 6),          // ruts
                _ => rgb((150, 105, 60), 9),
            })
        }
        Surface::Sand => paint(|x, y| {
            let ripple =
                ((x as f32 * 0.35 + y as f32 * 0.5 + variant as f32 * 2.0).sin() * 10.0) as i32;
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
        Surface::Snow => {
            let sp = spots(5);
            paint(|x, y| match variant {
                1 if near_spot(&sp, x, y, 2) => rgb((196, 212, 232), 4), // icy patches
                2 if (x * 3 + y * 5) % 17 == 0 => rgb((170, 184, 205), 4), // tyre scuffs
                _ => rgb((232, 238, 246), 5),
            })
        }
        Surface::SnowDirt => {
            let sp = spots(7);
            paint(|x, y| match variant {
                1 if near_spot(&sp, x, y, 1) => rgb((150, 105, 60), 6), // dirt poking through
                2 if (x + y) % 11 < 2 => rgb((170, 150, 135), 6),       // slushy ruts
                _ if near_spot(&sp, x, y, 3) => rgb((196, 178, 160), 6), // thin snow over dirt
                _ => rgb((224, 228, 236), 5),
            })
        }
        Surface::Slush => {
            let sp = spots(3);
            paint(|x, y| {
                if variant > 0 && near_spot(&sp, x, y, 3 + variant as i32) {
                    rgb((120, 108, 98), 4) // dirty meltwater
                } else {
                    rgb((176, 170, 166), 8)
                }
            })
        }
        Surface::Ice => paint(|x, y| {
            let crack = variant == 1 && ((x as i32 - y as i32 * 2 + 20).rem_euclid(37) == 0);
            let glaze = variant == 2 && x > 6 && x < 24 && y > 8 && y < 22;
            if crack {
                rgb((225, 238, 250), 3)
            } else if glaze {
                rgb((150, 185, 215), 3)
            } else {
                rgb((172, 200, 224), 5)
            }
        }),
        Surface::Asphalt => paint(|x, y| {
            let crack = variant == 1
                && ((x as i32 - y as i32 * 2 + 20).rem_euclid(37) == 0 || x == y && y > 10);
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
pub(super) struct Theme {
    pub(super) ground: (i32, i32, i32),
    pub(super) tufts: (i32, i32, i32),
    pub(super) flowers: (i32, i32, i32),
    pub(super) rocks: (i32, i32, i32),
    pub(super) soil: (i32, i32, i32),
    pub(super) verge: [u8; 4],
    pub(super) stripe_a: (u8, u8, u8),
    pub(super) stripe_b: (u8, u8, u8),
    pub(super) water: (f32, f32, f32),
    /// A proper racetrack: all asphalt, clean edges, no mud, sand or puddles.
    pub(super) paved: bool,
    /// The only bend shapes (by pattern name) this map's circuits use, so each theme has its own
    /// character. Straights are always allowed.
    pub(super) shapes: &'static [&'static str],
    /// The road surfaces this map's circuits use (the first is the starting one), so each theme
    /// has its own feel. The start line is always asphalt.
    /// A snowy map: every road surface is covered in snow or ice.
    pub(super) snowy: bool,
    pub(super) surfaces: &'static [Surface],
}

pub(super) const THEMES: [Theme; 5] = [
    // Meadow
    Theme {
        ground: (52, 110, 48),
        tufts: (80, 150, 60),
        flowers: (220, 220, 90),
        rocks: (120, 120, 120),
        soil: (122, 90, 56),
        verge: [50, 42, 34, 255],
        stripe_a: (205, 45, 45),
        stripe_b: (240, 240, 240),
        water: (0.2, 0.45, 0.7),
        paved: false,
        shapes: &["sweeper", "chicane", "esses", "grand sweeper"],
        surfaces: &[Surface::Dirt, Surface::Mud],
        snowy: false,
    },
    // Racetrack
    Theme {
        ground: (58, 128, 52),
        tufts: (74, 146, 60),
        flowers: (58, 128, 52),
        rocks: (58, 128, 52),
        soil: (58, 128, 52),
        verge: [96, 96, 100, 255],
        stripe_a: (215, 30, 30),
        stripe_b: (245, 245, 245),
        water: (0.2, 0.45, 0.7),
        paved: true,
        shapes: &["sweeper", "hairpin", "grand sweeper", "horseshoe"],
        surfaces: &[Surface::Asphalt],
        snowy: false,
    },
    // Desert
    Theme {
        ground: (206, 170, 105),
        tufts: (180, 140, 80),
        flowers: (200, 110, 70),
        rocks: (140, 110, 90),
        soil: (160, 110, 70),
        verge: [70, 52, 36, 255],
        stripe_a: (230, 120, 30),
        stripe_b: (245, 235, 210),
        water: (0.15, 0.55, 0.6),
        paved: false,
        shapes: &["dogleg", "sweeper", "esses", "horseshoe"],
        surfaces: &[Surface::Sand, Surface::Dirt],
        snowy: false,
    },
    // Snow
    Theme {
        ground: (225, 232, 240),
        tufts: (190, 205, 222),
        flowers: (150, 190, 230),
        rocks: (130, 135, 150),
        soil: (120, 112, 104),
        verge: [60, 64, 74, 255],
        stripe_a: (40, 90, 200),
        stripe_b: (245, 245, 250),
        water: (0.35, 0.6, 0.85),
        paved: false,
        shapes: &["chamfer", "hairpin", "grand sweeper", "esses"],
        surfaces: &[Surface::Sand, Surface::Dirt],
        snowy: true,
    },
    // Autumn
    Theme {
        ground: (118, 92, 40),
        tufts: (170, 100, 30),
        flowers: (200, 60, 30),
        rocks: (110, 100, 95),
        soil: (100, 66, 40),
        verge: [48, 36, 28, 255],
        stripe_a: (200, 90, 20),
        stripe_b: (235, 225, 200),
        water: (0.25, 0.4, 0.5),
        paved: false,
        shapes: &["chicane", "dogleg", "horseshoe", "grand sweeper"],
        surfaces: &[Surface::Dirt, Surface::Asphalt],
        snowy: false,
    },
];

pub(super) fn grass_pattern(variant: usize, th: &Theme) -> Pixels {
    let sp = spots(4);
    paint(|x, y| match variant {
        1 if (x * 5 + y * 3) % 17 == 0 => rgb(th.tufts, 5),
        2 if near_spot(&sp, x, y, 1) => rgb(th.flowers, 8),
        3 if near_spot(&sp, x, y, 3) => rgb(th.rocks, 10),
        _ => rgb(th.ground, 8),
    })
}

/// Small repeatable per-pixel noise in 0..1.
/// How fluid a surface is, 0 (hard) to 1 (liquid mud): sets how far it blends into its neighbours.
fn fluidity(s: Surface) -> f32 {
    match s {
        Surface::Mud => 1.0,
        Surface::Slush => 0.9,
        Surface::Snow => 0.6,
        Surface::Sand => 0.55,
        Surface::SnowDirt => 0.4,
        Surface::Dirt => 0.25,
        Surface::Ice => 0.2,
        Surface::Asphalt => 0.0,
    }
}

/// Length (pixels) of the blend between two neighbouring surfaces: short for hard ones, long
/// when either is fluid.
fn blend_len(a: Surface, b: Surface) -> f32 {
    40.0 + 100.0 * fluidity(a).max(fluidity(b))
}

pub(super) fn hash01(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

pub(super) fn scale_px(c: [u8; 4], k: f32) -> [u8; 4] {
    [
        (c[0] as f32 * k).min(255.0) as u8,
        (c[1] as f32 * k).min(255.0) as u8,
        (c[2] as f32 * k).min(255.0) as u8,
        255,
    ]
}

pub(super) fn mix_px(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), 255]
}

/// Paint the top-down picture of the whole map once: grass, the road surface with its markings,
/// a worn dirt shoulder fading out from the barriers, and pit lanes. The land and the road are
/// both draped with this one image.
pub(super) fn paint_map(
    parts: &[Part],
    road: &Road,
    th: &Theme,
    owner: &[Vec<Option<usize>>],
) -> Vec<[u8; 4]> {
    let (w, hgt) = (LAND_W, LAND_H);
    let off = -LAND_ORIGIN; // image pixel = world position + off
    let road_pats: Vec<Vec<Pixels>> = Surface::ALL
        .iter()
        .map(|&s| (0..3).map(|v| road_pattern(s, v)).collect())
        .collect();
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
        let (lo, hi) = (
            a.min(b) - Vec2::splat(REACH) + off,
            a.max(b) + Vec2::splat(REACH) + off,
        );
        let (x0, x1) = (lo.x.max(0.0) as usize, (hi.x.ceil() as usize).min(w));
        let (y0, y1) = (lo.y.max(0.0) as usize, (hi.y.ceil() as usize).min(hgt));
        for gy in y0..y1 {
            for gx in x0..x1 {
                let (d, t) = road.seg_dist(vec2(gx as f32 + 0.5, gy as f32 + 0.5) - off, i);
                let slot = &mut best[gy * w + gx];
                let cur = *slot;
                let cj = cur.1 as usize;
                // Where a bridge deck crosses the road below, the one image serves both, so the
                // deck wins and the road underneath does not print its markings onto it.
                // (Only where one of the two really is the deck: elsewhere, such as round a
                // climbing hairpin, both legs can cover a pixel at different heights, and the
                // nearest must win or kerbs and lines get painted across the road.)
                let take = if road.bridge
                    && cur.0 < f32::MAX
                    && (road.span[i] > 0.0 || road.span[cj] > 0.0)
                    && d < road.hw_at(i, t) + 2.0
                    && cur.0 < road.hw_at(cj, cur.2) + 2.0
                    && (road.h[i] - road.h[cj]).abs() > 14.0
                {
                    road.h[i] > road.h[cj]
                } else {
                    d < cur.0
                };
                if take && d < REACH {
                    *slot = (d, i as u32, t);
                }
            }
        }
    }

    // How sharply the road bends at each sample (smoothed; the sign says which side is the
    // inside of the bend, matching the sign of `signed` below). Used to place kerbs.
    let bend: Vec<f32> = {
        let raw: Vec<f32> = (0..n)
            .map(|i| road.nrm[i].perp_dot(road.nrm[(i + 1) % n]))
            .collect();
        (0..n)
            .map(|i| (0..7).map(|k| raw[(i + n + k - 3) % n]).sum::<f32>() / 7.0)
            .collect()
    };
    let stripe_a = [th.stripe_a.0, th.stripe_a.1, th.stripe_a.2, 255];
    let stripe_b = [th.stripe_b.0, th.stripe_b.1, th.stripe_b.2, 255];
    // The verge under the barriers matches the barriers' own (sometimes narrowed) width.
    let bw = barrier_widths(road);
    let verge_w = |p: Vec2, seg: usize, t: f32| {
        let i2 = (seg + 1) % n;
        let q = road.pos[seg] + (road.pos[i2] - road.pos[seg]) * t;
        let s = usize::from((p - q).dot(road.lerp_nrm(seg, t)) > 0.0);
        bw[s][seg] + (bw[s][i2] - bw[s][seg]) * t
    };

    let mut data = vec![[0u8, 0, 0, 255]; w * hgt];
    let soil = |gx: usize, gy: usize| {
        rgb(th.soil, 0).map(|v| v.saturating_sub((hash01(gx, gy) * 18.0) as u8))
    };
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
                let len = part.length();
                let i2 = (seg + 1) % n;
                let q = road.pos[seg] + (road.pos[i2] - road.pos[seg]) * t;
                // Signed lateral distance. Using the true distance to the segment (rather than the
                // projection onto an interpolated normal) keeps edges, kerbs and lines clean on the
                // inside of tight bends, where the nearest point sits on a vertex (t clamped) and
                // the projection would shrink and warp the stripes.
                let signed = d.copysign((p - q).dot(road.lerp_nrm(seg, t)));

                // Surfaces change with a ragged edge instead of a straight cut.
                let noise = hash01(gx / 2, gy / 2);
                // Neighbouring surfaces fade smoothly into each other across the seam; the looser
                // (more fluid) the two are, the longer and more ragged the fade.
                let mut surface = part.surface;
                let prev = parts[(pi + parts.len() - 1) % parts.len()].surface;
                let next = parts[(pi + 1) % parts.len()].surface;
                let variant = if th.paved { 0 } else { v % 3 };
                let pat = |s: Surface| road_pats[s.index()][variant][py * PAT + px];
                let mut c = pat(surface);
                // The seam that matters here: (surface before it, surface after it, signed
                // distance past the seam). Both sides of a seam evaluate the same function of
                // position, so there is no step where one part ends and the next begins.
                let reach = |a: Surface, b: Surface| blend_len(a, b) * 1.5;
                let seam = if prev != surface && along < reach(prev, surface) {
                    Some((prev, surface, along))
                } else if next != surface && len - along < reach(next, surface) {
                    Some((surface, next, along - len))
                } else {
                    None
                };
                if let Some((before, after, x)) = seam {
                    let l = blend_len(before, after);
                    let fluid = fluidity(before).max(fluidity(after));
                    // The seam wanders about, more so the more fluid the surfaces are, and its
                    // edge is slightly frayed.
                    let wander = (value_noise(p / (14.0 + 20.0 * fluid), 9) - 0.5) * (0.6 + 0.8 * fluid);
                    let x = x + l * (wander + (noise - 0.5) * 0.12);
                    let s = ease((0.5 + 0.5 * x / l).clamp(0.0, 1.0));
                    c = mix_px(pat(before), pat(after), s);
                    // (what the surface does to cars and what is drawn on it follows the stronger one)
                    surface = if s < 0.5 { before } else { after };
                }

                if pi == 0 && (along - PIECE as f32 / 2.0).abs() < 12.0 {
                    // Start line: a chequered strip across the middle of the start straight.
                    c = if (gx / 8 + gy / 8) % 2 == 0 {
                        [245, 245, 245, 255]
                    } else {
                        [20, 20, 20, 255]
                    };
                } else {
                    match part.style {
                        Style::Chevrons
                            if signed.abs() < 24.0
                                && along > 20.0
                                && along < len - 20.0
                                && (along + signed.abs() * 0.9).rem_euclid(56.0) < 7.0 =>
                        {
                            c = [235, 235, 205, 255]
                        }
                        _ => {
                            // (Wheel tracks are laid by `Fx`, not baked into the road.)
                            if !surface.is_paved()
                                && !is_rutted(surface)
                                && ((signed.abs() - 16.0).abs() < 4.0)
                                && noise < 0.7
                            {
                                c = scale_px(c, 0.88);
                            }
                        }
                    }
                    let dist = (seg as f32 + t) * STEP; // distance round the lap
                    // Kerbs and lines sit on the normal road edge; where the road opens out into a
                    // run-off strip beyond it, that strip lies behind them.
                    let from_edge = hwl.min(ROAD_HALF) - signed.abs();
                    if surface.is_paved() {
                        // Kerbs: red-and-white blocks on the inside of tight bends, on tarmac only
                        // (never on ice).
                        let b = bend[seg] * (1.0 - t) + bend[i2] * t;
                        let kerb = surface == Surface::Asphalt
                            && b.abs() > 0.035
                            && b * signed > 0.0
                            && (0.0..8.0).contains(&from_edge);
                        if from_edge < 0.0 {
                            c = scale_px(c, 0.9); // run-off strip: a shade duller
                        }
                        if kerb {
                            let k = if (dist / 12.0) as i32 % 2 == 0 {
                                stripe_a
                            } else {
                                stripe_b
                            };
                            // Raised kerb edges catch the light; the inner lip is shadowed.
                            c = scale_px(k, if from_edge > 6.5 { 0.75 } else { 1.0 });
                        } else if (from_edge - 10.0).abs() < 1.1 {
                            // Painted edge line, a little worn.
                            if noise > 0.12 {
                                c = mix_px(c, [225, 225, 215, 255], 0.85);
                            }
                        } else if th.paved && signed.abs() < 1.2 && dist.rem_euclid(40.0) < 20.0 {
                            // Dashed centre line on proper racetracks.
                            c = mix_px(c, [225, 225, 215, 255], 0.75);
                        } else if b.abs() > 0.035 && (signed * b.signum() - hwl * 0.35).abs() < 7.0
                        {
                            // A darker, rubbered-in racing line through the apex of bends.
                            c = scale_px(c, 0.88 + 0.06 * noise);
                        }
                    } else if hwl - signed.abs() < 6.0 && hash01(gx, gy) < 0.25 {
                        // Loose surfaces: stones kicked out to the edges.
                        c = scale_px(c, 0.7 + 0.5 * hash01(gy, gx));
                    }
                    // Fine grain and broad blotches so the surface does not look tiled.
                    let blotch = 0.93 + 0.1 * value_noise(p / 44.0, 3);
                    c = scale_px(c, blotch * (0.96 + 0.06 * hash01(gx, gy)));
                    // Darker edges where the road meets the barriers.
                    let edge = ((signed.abs() - (hwl - 8.0)) / 8.0).clamp(0.0, 1.0);
                    c = scale_px(c, 1.0 - 0.25 * edge);
                    // Thick mud patches: dark, lumpy and glossy in places.
                    let mudy = road.mud_at(p);
                    if mudy > 0.0 {
                        let lump = hash01(gx / 3, gy / 3);
                        let dark = if lump < 0.15 {
                            [70, 48, 32, 255]
                        } else {
                            rgb((118, 84, 54), 6)
                        };
                        // Shallow or hard mud is a paler, sun-baked crust cracked into plates.
                        let firm = road.mud_firm_at(p);
                        let crust = if (gx % 7 == 0 || gy % 6 == 0) && hash01(gx / 2, gy / 2) < 0.7
                        {
                            rgb((104, 76, 52), 5) // cracks
                        } else {
                            rgb((158, 122, 86), 7)
                        };
                        let dark = mix_px(dark, crust, firm);
                        c = mix_px(c, dark, (0.92 - 0.2 * firm) * mudy);
                    }
                    // Wet, dark road under and around puddles.
                    let wet = road.wetness(p);
                    if wet > 0.0 {
                        let ragged = 0.75 + 0.25 * hash01(gx / 3, gy / 3);
                        c = mix_px(
                            scale_px(c, 1.0 - 0.45 * wet * ragged),
                            [30, 42, 60, 255],
                            0.18 * wet,
                        );
                    }
                }
                c
            } else if d < hwl + BARRIER && d < hwl + verge_w(p, seg, t) + 1.0 {
                th.verge
            } else {
                // Pit lane (with garages) beside a pit straight.
                let (tx, ty) = (
                    (p.x / PIECE as f32).floor() as i32,
                    (p.y / PIECE as f32).floor() as i32,
                );
                let cell = if tx >= 0 && ty >= 0 && (tx as usize) < COLS && (ty as usize) < ROWS {
                    owner[ty as usize][tx as usize]
                } else {
                    None
                };
                let pit = cell
                    .map(|si| &parts[si])
                    .filter(|part| part.style == Style::Pit)
                    .and_then(|part| {
                        let (_, along, signed) = part.nearest(p);
                        let len = part.length();
                        if along <= 20.0 || along >= len - 20.0 {
                            return None;
                        }
                        let s2 = signed * part.pit_side;
                        if (s2 - 128.0).abs() < 30.0 {
                            Some(if (s2 - 128.0).abs() > 26.0 {
                                [235, 235, 235, 255]
                            } else {
                                rgb((74, 74, 82), 4)
                            })
                        } else if s2 > 160.0 && s2 < 190.0 && (along as i32 % 56) < 46 {
                            Some(if s2 > 182.0 {
                                [110, 110, 125, 255]
                            } else {
                                rgb((170, 170, 182), 5)
                            })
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
