//! The shape of the land, and how it settles around the road.

use super::*;

/// The shape of the land: gentle rolling everywhere, with hills and hollows on top. The road is
/// laid onto this, so the road follows the ground and not the other way round.
pub(super) struct Land {
    pub(super) phases: (f32, f32, f32),
    /// All heights are multiplied by this; the road builder lowers it if the land is too tall for
    /// the road to stay on screen.
    pub(super) scale: f32,
    /// Height gained from the front edge of the map to the back.
    pub(super) tilt: f32,
    /// (centre, radius, height) of each smooth bump.
    pub(super) hills: Vec<(Vec2, f32, f32)>,
    pub(super) dips: Vec<(Vec2, f32, f32)>,
}

impl Land {
    /// `zigzag` makes the whole map a steeper climb towards the back.
    pub(super) fn new(zigzag: bool) -> Self {
        // `(ylo, yhi)` is the stretch of the map (as a fraction of its depth) the bumps may sit in.
        let bumps = |count: usize,
                     rlo: f32,
                     rhi: f32,
                     hlo: f32,
                     hhi: f32,
                     ylo: f32,
                     yhi: f32|
         -> Vec<(Vec2, f32, f32)> {
            (0..count)
                .map(|_| {
                    (
                        vec2(
                            rand::gen_range(0.0, SCREEN_W),
                            rand::gen_range(ylo, yhi) * SCREEN_H,
                        ),
                        rand::gen_range(rlo, rhi),
                        rand::gen_range(hlo, hhi),
                    )
                })
                .collect()
        };
        // The hills rise behind the back of the track and the dips sit towards the front, so the
        // back always holds most of the height and the road climbs towards it.
        Land {
            phases: (
                rand::gen_range(0.0, std::f32::consts::TAU),
                rand::gen_range(0.0, std::f32::consts::TAU),
                rand::gen_range(0.0, std::f32::consts::TAU),
            ),
            scale: 1.0,
            tilt: if zigzag { 520.0 } else { 320.0 },
            hills: {
                // A few ordinary hills, plus one huge mountain the whole track sits on the flank
                // of. Its peak lies far beyond the top of the window, so only the slope shows.
                let mut v = bumps(
                    rand::gen_range(8, 13),
                    100.0,
                    230.0,
                    60.0,
                    170.0,
                    -0.5,
                    0.05,
                );
                v.push((
                    vec2(rand::gen_range(0.3, 0.7) * SCREEN_W, -900.0),
                    1900.0,
                    320.0,
                ));
                v
            },
            dips: bumps(rand::gen_range(3, 6), 60.0, 130.0, 25.0, 55.0, 0.6, 1.0),
        }
    }

    /// Ground height at a point if there were no road.
    pub(super) fn natural(&self, p: Vec2) -> f32 {
        let (f1, f2, f3) = self.phases;
        // Sea level at the front edge, climbing steadily to the back; the rolling ground eases in
        // with height so the start stays flat.
        let back = (1.0 - p.y / SCREEN_H).clamp(0.0, 1.0);
        let broad = (30.0
            * ((p.x * 0.007 + f1).sin() * (p.y * 0.010 + f2).cos()
                + 0.4 * (p.x * 0.019 + p.y * 0.011 + f3).sin())
            + 8.0)
            * back.sqrt()
            + self.tilt * back;
        let bump = |&(c, r, h): &(Vec2, f32, f32)| {
            let d = p.distance(c) / r;
            if d < 1.0 {
                h * (1.0 - d * d) * (1.0 - d * d)
            } else {
                0.0
            }
        };
        let up = self.hills.iter().map(bump).sum::<f32>().min(340.0);
        let down = self.dips.iter().map(bump).sum::<f32>().min(60.0);
        (broad + up - down).max(-100.0) * self.scale
    }
}

pub(super) const GRID: f32 = 8.0; // spacing of the terrain's corner points (smaller = finer polygons)
pub(super) const GCOLS: usize = LAND_W / GRID as usize;
pub(super) const GROWS: usize = LAND_H / GRID as usize;
pub(super) const WATER_H: f32 = -8.0; // water surface height
/// The land sits at the road's height out to here (just past the barriers)...
pub(super) const ROAD_FLAT: f32 = ROAD_HALF * 1.55 + BARRIER + 8.0;
/// ...and eases back to its natural height over this much further.
pub(super) const ROAD_BLEND: f32 = 110.0;

pub(super) fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Height of the land at `p`: natural far from the road, settling smoothly onto the road (a touch
/// below its surface) as it gets close. Where two stretches of road are near each other the land
/// between them blends between their heights.
pub(super) fn land_height(p: Vec2, land: &Land, road: &Road, in_pit: bool) -> f32 {
    let reach = ROAD_FLAT + ROAD_BLEND + if in_pit { 160.0 } else { 0.0 };
    let mut cand = vec![];
    road.buckets.near(p, reach, &mut cand);
    let near: Vec<(f32, f32)> = cand
        .iter()
        .map(|&i| {
            let (d, t) = road.seg_dist(p, i);
            (d, road.ground_h(i, t))
        })
        .filter(|&(d, _)| d < reach)
        .collect();
    let natural = land.natural(p);
    let Some(dmin) = near.iter().map(|q| q.0).reduce(f32::min) else {
        return natural;
    };
    // Heights of nearby road, weighted towards the closest stretch.
    let (mut sum, mut wsum) = (0.0, 0.0);
    for &(d, h) in &near {
        let w = (-(d * d - dmin * dmin) / (28.0 * 28.0)).exp();
        sum += w * h;
        wsum += w;
    }
    let road_h = sum / wsum;
    let w = if in_pit {
        1.0
    } else {
        1.0 - ease((dmin - ROAD_FLAT) / ROAD_BLEND)
    };
    natural * (1.0 - w) + (road_h - 1.5) * w
}
