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
    /// (centre, radius, shape phase) of each lake: the land is carved down below the water line.
    pub(super) lakes: Vec<(Vec2, f32, f32)>,
}

impl Land {
    /// `zigzag` makes the whole map a steeper climb towards the back.
    pub(super) fn new(zigzag: bool) -> Self {
        let spec = spec::get();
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
                let drawn = crate::tuning::draw(
                    crate::tuning::gen_hills_min(),
                    crate::tuning::gen_hills_max(),
                );
                let n = spec.feature(spec::HILLS).unwrap_or(drawn);
                spec::note_feature(spec::HILLS, n);
                let (hs, hh) = (crate::tuning::hill_size(), crate::tuning::hill_height());
                let mut v = bumps(n, 100.0 * hs, 230.0 * hs, 60.0 * hh, 170.0 * hh, -0.5, 0.05);
                v.push((
                    vec2(rand::gen_range(0.3, 0.7) * SCREEN_W, -900.0),
                    1900.0,
                    320.0,
                ));
                v
            },
            dips: {
                let drawn = crate::tuning::draw(
                    crate::tuning::gen_dips_min(),
                    crate::tuning::gen_dips_max(),
                );
                let n = spec.feature(spec::DIPS).unwrap_or(drawn);
                spec::note_feature(spec::DIPS, n);
                let d = crate::tuning::dip_depth();
                bumps(n, 60.0, 130.0, 25.0 * d, 55.0 * d, 0.6, 1.0)
            },
            lakes: vec![],
        }
    }

    /// Carve lakes to suit the climate of theme `ti` (0 meadow, 1 racetrack, 2 desert, 3 snow,
    /// 4 autumn): several in the green, wet themes, a pond at most on the racetrack and a rare
    /// small oasis in the desert. Call this after the road is laid, so the road's own heights
    /// are not disturbed; lakes are kept clear of the road itself.
    pub(super) fn add_lakes(&mut self, ti: usize, road: &Road) {
        let (count, rlo, rhi) = match ti {
            0 | 4 => (
                crate::tuning::draw(
                    crate::tuning::gen_lakes_green_min(),
                    crate::tuning::gen_lakes_green_max(),
                ),
                70.0,
                160.0,
            ),
            1 => (crate::tuning::draw(0.0, crate::tuning::gen_lakes_dry_max()), 50.0, 90.0),
            2 => (crate::tuning::draw(0.0, crate::tuning::gen_lakes_dry_max()), 40.0, 75.0),
            _ => (
                crate::tuning::draw(
                    crate::tuning::gen_lakes_snow_min(),
                    crate::tuning::gen_lakes_snow_max(),
                ),
                70.0,
                140.0,
            ),
        };
        let count = spec::get().feature(spec::LAKES).unwrap_or(count);
        let (rlo, rhi) = (
            rlo * crate::tuning::lake_size(),
            rhi * crate::tuning::lake_size(),
        );
        for _ in 0..count {
            for _ in 0..40 {
                let c = vec2(
                    rand::gen_range(-150.0, SCREEN_W + 150.0),
                    rand::gen_range(-100.0, SCREEN_H + 150.0),
                );
                let r = rand::gen_range(rlo, rhi);
                let gap = road
                    .pos
                    .iter()
                    .map(|p| p.distance(c))
                    .fold(f32::MAX, f32::min);
                let apart = self
                    .lakes
                    .iter()
                    .all(|&(o, or, _)| o.distance(c) > or + r + 30.0);
                if gap > ROAD_FLAT + 30.0 + r * 0.6 && apart {
                    self.lakes
                        .push((c, r, rand::gen_range(0.0, std::f32::consts::TAU)));
                    break;
                }
            }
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
        let mut h = (broad + up - down).max(-100.0) * self.scale;
        // Lakes: a roughly round (wobbly-shored) basin that slopes down to a flat bed.
        for &(c, r, ph) in &self.lakes {
            let off = p - c;
            let d = off.length() / (r * (1.0 + 0.22 * (3.0 * off.y.atan2(off.x) + ph).sin()));
            if d < 1.0 {
                let w = ease((1.0 - d) / 0.6);
                h = h * (1.0 - w) + (WATER_H - 14.0) * w;
            }
        }
        h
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
    let mut closest = (f32::MAX, 0usize, 0.0f32);
    let near: Vec<(f32, f32)> = cand
        .iter()
        .map(|&i| {
            let (d, t) = road.seg_dist(p, i);
            if d < closest.0 {
                closest = (d, i, t);
            }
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
    let h = natural * (1.0 - w) + (road_h - 1.5) * w;
    // Under the road and its barriers the land never rises above that road. (Blending in the
    // heights of neighbouring stretches round a bend could lift it through the road's inner
    // edge, where it showed the road picture shifted and stretched: smeared kerbs.)
    let (d, i, t) = closest;
    if d < road.hw_at(i, t) + BARRIER {
        h.min(road.ground_h(i, t) - 1.5)
    } else {
        h
    }
}
