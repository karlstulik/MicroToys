//! The road as one smooth ribbon: centre line, heights, banking, puddles and lookup.

use super::*;

// Crossing and lump sizes (`ramp_len`, `ramp_h`, `bridge_ramp`, `bridge_slope`, `bridge_deck`,
// `bridge_h`, `mound_h_max`) live in `tuning.rs` so they can be tweaked live; see there for what
// each one does.
/// Half-width of the trench at a jump crossing: barely wider than the road that runs along its
/// floor (`under`, that road's half-width at the crossing), so the ramps come right up to the edge
/// of the road they cross, with no gap or wall either side of it.
pub(super) fn gap_half(under: f32) -> f32 {
    under + 1.0
}

/// Height of the jump ramps over a road of half-width `under`: in proportion to its width, so the
/// wider the road below, the higher the ramps that clear it (`ramp_h` is the height at `JUMP_REF`).
pub(super) fn jump_h(under: f32) -> f32 {
    crate::tuning::ramp_h() * under / JUMP_REF
}

/// Steepest a jump ramp may be over a road of half-width `under`: the default ramp's slope at
/// `JUMP_REF`, and in proportion to the width beyond that, because a wider trench needs a steeper
/// take-off (the distance a car flies grows with the slope it leaves at).
fn jump_slope(under: f32) -> f32 {
    JUMP_SLOPE * under / JUMP_REF
}

/// Steepest a jump ramp may be (rise per pixel of length): the slope of the default ramp.
/// Whatever sets the sizes (the tuner, `tuning.txt` or `MICROTOYS_TUNE`), a ramp that would be
/// steeper is made longer when the road is built, so every circuit gets the same ramp rules.
const JUMP_SLOPE: f32 = 24.0 / 100.0;

/// How far either way from the crossing the road is guaranteed to run straight: the crossing cell
/// and its four neighbours are plain straights, so one and a half cells. A ramp, deck or approach
/// that ran past this would climb round a bend and lose its smooth profile, so the generator never
/// lets one.
pub(super) const CROSS_STRAIGHT: f32 = crate::tuning::CROSSING_STRAIGHT;
/// The shortest bridge approach (also what a long deck leaves of the straight).
const MIN_APPROACH: f32 = crate::tuning::BRIDGE_MIN_APPROACH;

/// Length of each jump ramp: as asked, but never so short that the ramp is steeper than
/// `JUMP_SLOPE`, and never so long that it leaves the straight (the slope rule gives way).
fn ramp_len(under: f32) -> f32 {
    crate::tuning::ramp_len()
        .max(jump_h(under) / jump_slope(under))
        .min(CROSS_STRAIGHT - gap_half(under))
}

/// Half-length of the bridge deck: as asked, but long enough to span the road it crosses (plus its
/// barriers) with a margin, and short enough to leave room for an approach on the straight.
pub(super) fn bridge_span() -> f32 {
    (crate::tuning::bridge_deck() / 2.0)
        .max(ROAD_HALF + BARRIER + 6.0)
        .min(CROSS_STRAIGHT - MIN_APPROACH)
}

/// Length of each bridge approach: as asked, but cut short where deck plus approach would run past
/// the straight road around the crossing (a bend there would spoil the smooth profile).
fn bridge_ramp() -> f32 {
    crate::tuning::bridge_ramp()
        .max(MIN_APPROACH)
        .min(CROSS_STRAIGHT - bridge_span())
}

/// Height of the bridge deck: never smaller than the smallest bridge (cars must pass under it and
/// it must read as a bridge) and never more than the approach can climb at its gradient, however
/// the values were set. The gradient is raised if the smallest bridge needs a steeper approach.
pub(super) fn bridge_h() -> f32 {
    let len = bridge_ramp();
    let slope = crate::tuning::bridge_slope()
        .max(crate::tuning::BRIDGE_MIN_H / len)
        .min(crate::tuning::BRIDGE_MAX_SLOPE);
    crate::tuning::bridge_h()
        .max(crate::tuning::BRIDGE_MIN_H)
        .min(len * slope)
}

/// Smoother-step: 0 to 1 with zero slope and zero curvature at both ends (smoother than `ease`).
fn smoother(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

/// How the two roads of a crossing meet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cross {
    /// Both at ground level, cars may turn from one to the other.
    Flat,
    /// One road leaps a trench the other runs along.
    Jump,
    /// One road passes over the other on a bridge.
    Bridge,
}
/// Road half-widths (pixels): the narrowest anywhere, the narrowest an ordinary stretch gets (the
/// widest is `ROAD_HALF`), the widest anywhere, and across a jump crossing.
const HALF_MIN: f32 = 30.0;
const ORDINARY_MIN: f32 = 64.0;
const HALF_MAX: f32 = 128.0;
/// Half-width of the road running under a jump crossing is drawn between these (pixels)...
const JUMP_HALF_MIN: f32 = 30.0;
const JUMP_HALF_MAX: f32 = 64.0;
/// ...and the jump is `ramp_h` high over a road of this half-width.
const JUMP_REF: f32 = 48.0;
/// On paved roads the width is this much more than on dirt, and the widest is lower.
const PAVED_SCALE: f32 = 1.25;
const PAVED_MAX: f32 = 120.0;
/// Lumps, puddles and mud keep this far from a crossing.
const CROSS_CLEAR: f32 = 240.0;

/// A heap of earth lying on a dirt road, to be driven over (or round). It slopes up for `len`
/// pixels behind its crest at `c` (in the direction of travel `dir`), then drops away abruptly,
/// throwing cars into the air. Across the road it covers `hw` either side of `c` and falls away
/// smoothly towards its sides.
pub(super) struct Lump {
    pub(super) c: Vec2,
    pub(super) dir: Vec2,
    pub(super) len: f32,
    pub(super) hw: f32,
    pub(super) h: f32,
}

/// How far earth may rise above a puddle's floor before the water stops there (pixels).
pub(super) const PUDDLE_BANK: f32 = 0.8;

/// Length of a lump's abrupt drop-off lip (pixels).
pub(super) const LUMP_LIP: f32 = 28.0;

impl Lump {
    /// Height of the lump above the road at `p` (0 outside it).
    pub(super) fn height_at(&self, p: Vec2) -> f32 {
        let q = p - self.c;
        let (a, b) = (q.dot(self.dir), q.dot(vec2(-self.dir.y, self.dir.x)).abs());
        if a < -self.len || a > LUMP_LIP || b >= self.hw {
            return 0.0;
        }
        // Rounded like a real heap of earth: a smooth, long rise with a domed crest and a
        // shorter, softly curving back.
        let along = if a <= 0.0 {
            let up = (a + self.len) / self.len;
            0.5 * (1.0 - (up * std::f32::consts::PI).cos())
        } else {
            0.5 * (1.0 + (a / LUMP_LIP * std::f32::consts::PI).cos())
        };
        let across = ease(((1.0 - b / self.hw) * 1.5).clamp(0.0, 1.0));
        self.h * along * across
    }
}

/// A puddle lying on the road: an ellipse (`rx` along the road, `ry` across it) at height `z`.
pub(super) struct Puddle {
    pub(super) c: Vec2,
    pub(super) dir: Vec2,
    pub(super) rx: f32,
    pub(super) ry: f32,
    pub(super) z: f32,
    /// How deep the mud bowl is carved below the road (0 for water puddles).
    pub(super) hump: f32,
    /// Washboard troughs along the patch (0 = one smooth bowl).
    pub(super) waves: f32,
    /// What fills it.
    pub(super) kind: Liquid,
    /// 0..1. For a puddle: how deep it is in the middle (most are shallow films). For a mud
    /// patch: how liquid the mud is (1 = soupy and splashy, 0 = thick and stodgy).
    pub(super) depth: f32,
    /// Mud patches only: 0 = ordinary deep mud, up to 1 = a very shallow film or sun-baked hard
    /// crust that hardly slows a car.
    pub(super) firm: f32,
}

impl Puddle {
    /// Road height offset for this mud bowl at `p` (negative in the dip, 0 outside).
    pub(super) fn mud_bowl_at(&self, p: Vec2) -> f32 {
        if self.kind != Liquid::Mud || self.hump <= 0.0 {
            return 0.0;
        }
        let d2 = Road::puddle_d2(self, p);
        if d2 >= 1.0 {
            return 0.0;
        }
        // Rim flush with the road, deepest in the middle.
        let bowl = 0.5 * (1.0 - (d2.sqrt() * std::f32::consts::PI).cos());
        let mut dip = self.hump * bowl;
        if self.waves > 0.0 {
            let a = (p - self.c).dot(self.dir) / self.rx;
            let crest = 0.5 + 0.5 * (a * self.waves * std::f32::consts::PI).cos();
            dip *= 0.45 + 0.55 * (1.0 - crest);
        }
        let crust = 1.0 - 0.85 * self.firm;
        -dip * crust
    }
}

/// A loose stone lying on the road: small ones are common, big ones scarce. Purely scenery.
pub(super) struct Stone {
    pub(super) c: Vec2,
    /// Radius on the road (pixels).
    pub(super) r: f32,
    /// Picks the stone's lumpy shape and tone.
    pub(super) seed: usize,
    /// Tallest it may stand: stones lying in a deep pool are capped to stay under the liquid
    /// (`f32::INFINITY` for stones on dry road).
    pub(super) cap: f32,
}

impl Stone {
    /// How tall the stone stands above the road (shared by the drawn rock and the physics).
    pub(super) fn peak(&self) -> f32 {
        (self.r * (0.55 + 0.3 * hash01(self.seed, 12))).min(self.cap)
    }

    /// Height of the stone above the road at `p` (0 outside it): a hard dome that cars bump over.
    pub(super) fn height_at(&self, p: Vec2) -> f32 {
        let d2 = p.distance_squared(self.c) / (self.r * self.r);
        if d2 >= 1.0 {
            0.0
        } else {
            self.peak() * (1.0 - d2)
        }
    }
}

/// Spacing of the road's sample points (pixels).
pub(super) const STEP: f32 = 8.0;
/// Size of the spatial-index buckets used for "what road is near here?" questions.
pub(super) const BUCKET: f32 = 64.0;

/// Spatial index over the road's segments (sample i to sample i+1).
pub(super) struct Buckets {
    pub(super) origin: Vec2,
    pub(super) cols: i32,
    pub(super) rows: i32,
    pub(super) cells: Vec<Vec<usize>>,
}

impl Buckets {
    pub(super) fn new(pos: &[Vec2]) -> Self {
        Self::new_impl(pos, false)
    }

    /// Open polyline (bench strip): no wrap-around segment.
    #[cfg(feature = "bench")]
    pub(super) fn new_open(pos: &[Vec2]) -> Self {
        Self::new_impl(pos, true)
    }

    fn new_impl(pos: &[Vec2], open: bool) -> Self {
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = Vec2::splat(f32::NEG_INFINITY);
        for &p in pos {
            min = min.min(p);
            max = max.max(p);
        }
        if !min.is_finite() {
            min = Vec2::ZERO;
            max = Vec2::ZERO;
        }
        // Spare ring so slightly-outside points still hit a cell.
        let origin = min - Vec2::splat(BUCKET);
        let span = (max - origin) + Vec2::splat(BUCKET);
        let cols = (span.x / BUCKET).ceil().max(1.0) as i32 + 1;
        let rows = (span.y / BUCKET).ceil().max(1.0) as i32 + 1;
        let mut b = Buckets {
            origin,
            cols,
            rows,
            cells: vec![vec![]; (cols * rows) as usize],
        };
        let n = pos.len();
        let segs = if open { n.saturating_sub(1) } else { n };
        for i in 0..segs {
            let j = if open { i + 1 } else { (i + 1) % n };
            let (p, q) = (pos[i], pos[j]);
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
            (((p.x - self.origin.x) / BUCKET).floor() as i32).clamp(0, self.cols - 1),
            (((p.y - self.origin.y) / BUCKET).floor() as i32).clamp(0, self.rows - 1),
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
    /// Half-width of the road surface at each sample (constant, apart from one wide section on a lumpy dirt straight).
    pub(super) hw: Vec<f32>,
    /// Raised kerbs along the inside of bends on loose-surface roads: the sign says which side
    /// (+1 = the +normal side) and the size how fully it stands (0 = none), easing in and out.
    pub(super) kerb: Vec<f32>,
    /// Banks of loose dirt and grit piled up along the outside of bends (any surface but ice): the sign says
    /// which side (+1 = the +normal side) and the size how fully it stands (0 = none), easing in
    /// and out. A car sliding wide leans into one and is turned along the road instead of
    /// scrubbing off its speed.
    pub(super) berm: Vec<f32>,
    pub(super) puddles: Vec<Puddle>,
    /// Patches of thick mud on dirt stretches (slow the cars down).
    pub(super) mud: Vec<Puddle>,
    /// Heaps of earth on dirt stretches (raise the road under them).
    pub(super) lumps: Vec<Lump>,
    /// Loose stones of all sizes scattered over the road.
    pub(super) stones: Vec<Stone>,
    /// How far a jump ramp raises each sample above the ground (0 away from a crossing).
    pub(super) lift: Vec<f32>,
    /// Samples on the climb of a road ramp (a hill built into the road on a straight).
    pub(super) crest: Vec<bool>,
    /// Samples on a rolling stretch (the whole road rises and falls over a row of mounds).
    pub(super) rolling: Vec<bool>,
    /// Samples inside the trench of a jump: no road surface is drawn there (the other road runs
    /// along the floor).
    pub(super) gap: Vec<bool>,
    /// How far each sample is raised on a bridge deck (the land does not rise under it).
    pub(super) span: Vec<f32>,
    /// True if the crossing is a bridge: the two roads are on different levels.
    pub(super) bridge: bool,
    /// Samples whose barriers are left out because a jump ramp or the other road is in the way.
    pub(super) no_wall: Vec<bool>,
    /// Per sample, `[left, right]`: the inside of a tight bend left open for cars to cut
    /// (loose surfaces only; no barrier, dirt ground).
    pub(super) open_edge: Vec<[bool; 2]>,
    /// Beside a pit straight: which side (+1 = the +normal side, -1 = the other, 0 = neither) has
    /// no barrier and opens onto the pit lane.
    pub(super) pit_side: Vec<f32>,
    /// Open polyline (bench strip): no segment from the last sample back to the first.
    pub(super) open: bool,
    /// Where the circuit crosses itself, if it does (cars may switch roads here).
    pub(super) cross: Option<Vec2>,
    /// The road samples near the crossing (both roads), for quick lookups there.
    pub(super) cross_near: Vec<usize>,
    /// How far out from the centre line a car may drive there (narrowing to the lane at both
    /// ends, so cars funnel in and out), and whether the pit wall stands there.
    pub(super) pit_out: Vec<f32>,
    pub(super) pit_wall: Vec<bool>,
}

/// Raised kerbs on loose-surface bends: how tall they stand, how wide, and how far past the
/// normal road edge their outer slope reaches.
pub(super) const KERB_H: f32 = 5.0;
pub(super) const KERB_W: f32 = 9.0;
pub(super) const KERB_FALL: f32 = 3.0;

/// Kerb height (0..1 of full) at signed distance `s` from the centre line, towards the kerb's
/// side: a ridge between `edge - KERB_W` and `edge` (the road's own half-width there), sloping off
/// both ways, so it sits on the road just inside the barrier.
pub(super) fn kerb_profile(s: f32, edge: f32) -> f32 {
    let up = ((s - (edge - KERB_W)) / KERB_FALL).clamp(0.0, 1.0);
    let down = ((edge + KERB_FALL - s) / KERB_FALL).clamp(0.0, 1.0);
    ease(up.min(down))
}

/// Berms on the outside of bends: how tall they stand against the barrier (before the
/// `berm_height` tuning).
pub(super) const BERM_H: f32 = 4.0;

/// How far in from the road's edge a berm's slope reaches on a road of half-width `edge`: the
/// `berm_width` share of the whole road, so at 100% the bank starts at the inside edge.
pub(super) fn berm_reach(edge: f32) -> f32 {
    let road = 2.0 * edge;
    (road * crate::tuning::berm_width() / 100.0).clamp(1.0, road.max(1.0))
}

/// `berm_reach` where the berm stands at `strength` (0..1): towards its ends it also narrows,
/// by up to the `berm_width_fade` share of its width.
pub(super) fn berm_taper_reach(edge: f32, strength: f32) -> f32 {
    let lost = crate::tuning::berm_width_fade() / 100.0 * (1.0 - strength.clamp(0.0, 1.0));
    (berm_reach(edge) * (1.0 - lost)).max(1.0)
}

/// How sharply the road turns (as in `turn`, per sample) on a gentle bend and on a sharp one,
/// for the chance of a berm, and the shortest piece of bend (samples) one is built on.
const BERM_GENTLE: f32 = 0.045;
const BERM_SHARP: f32 = 0.075;
const BERM_MIN_SAMPLES: usize = 4;

/// The shortest back a berm has behind its crest (px), so it never ends in a cliff.
const BERM_MIN_BACK_SLOPE: f32 = 10.0;

/// How far past the road's edge the crest of a berm lies where it stands at `strength` (0..1).
pub(super) fn berm_crest_past(strength: f32) -> f32 {
    crate::tuning::berm_back() * strength.clamp(0.0, 1.0)
}

/// How far past the road's edge the back of a berm runs where it stands at `strength` (0..1):
/// under the barrier and out beyond the track. Always some way behind the crest.
pub(super) fn berm_spill_at(strength: f32) -> f32 {
    let k = strength.clamp(0.0, 1.0);
    (crate::tuning::berm_spill() * k).max(berm_crest_past(k) + BERM_MIN_BACK_SLOPE)
}

/// Berm height (0..1 of full) at signed distance `s` from the centre line, towards the berm's
/// side, where the berm stands at `strength` (0..1, less towards its ends): a mound of earth set
/// back from the road, so the road only runs up its near side. It starts flat `berm_taper_reach`
/// in from the road's edge `edge`, climbs all the way to the edge and on to a crest
/// `berm_crest_past` outside it, then falls away down its back to reach the ground
/// `berm_spill_at` outside the edge. (The height itself is for the caller to scale by
/// `strength`.)
pub(super) fn berm_profile(s: f32, edge: f32, strength: f32) -> f32 {
    let toe = edge - berm_taper_reach(edge, strength);
    let crest = edge + berm_crest_past(strength);
    if s < crest {
        ease(((s - toe) / (crest - toe).max(0.5)).clamp(0.0, 1.0))
    } else {
        let end = edge + berm_spill_at(strength);
        1.0 - ease(((s - crest) / (end - crest).max(0.5)).clamp(0.0, 1.0))
    }
}

/// Distance from the centre line of the pit wall and the outer edge of the pit lane.
pub(super) const PIT_WALL: f32 = 90.0;
pub(super) const PIT_LANE_OUT: f32 = 154.0;
/// The pit wall stops this far from each end of a pit straight; the lane opens up over this length.
pub(super) const PIT_FUNNEL: f32 = 72.0;

impl Road {
    pub(super) fn n(&self) -> usize {
        self.pos.len()
    }

    /// Number of line segments along the centre line.
    pub(super) fn segment_count(&self) -> usize {
        if self.open {
            self.n().saturating_sub(1)
        } else {
            self.n()
        }
    }

    pub(super) fn seg_end(&self, i: usize) -> usize {
        if self.open {
            i + 1
        } else {
            (i + 1) % self.n()
        }
    }

    pub(super) fn hw_at(&self, i: usize, t: f32) -> f32 {
        let j = self.seg_end(i);
        self.hw[i] + (self.hw[j] - self.hw[i]) * t
    }

    /// Squared distance from `u`'s centre in units of its radii (< 1 is inside the water).
    pub(super) fn puddle_d2(u: &Puddle, p: Vec2) -> f32 {
        let q = p - u.c;
        let (a, b) = (q.dot(u.dir) / u.rx, q.dot(vec2(-u.dir.y, u.dir.x)) / u.ry);
        a * a + b * b
    }

    /// Water surface height if `p` is in a puddle.
    pub(super) fn puddle_at(&self, p: Vec2) -> Option<f32> {
        // (deep pools stand proud of the road, so cars wade rather than skim over them)
        self.liquid_at(p)
            .map(|u| u.z + u.kind.lift() * u.depth * shoal(Self::puddle_d2(u, p)))
    }

    /// The liquid puddle containing `p` (a frozen one is just slick road, not a puddle).
    fn liquid_at(&self, p: Vec2) -> Option<&Puddle> {
        self.puddle_idx(p).map(|i| &self.puddles[i])
    }

    /// Index of the liquid puddle containing `p`.
    pub(super) fn puddle_idx(&self, p: Vec2) -> Option<usize> {
        self.puddles.iter().position(|u| {
            u.kind != Liquid::Ice && Self::puddle_d2(u, p) < 1.0 && self.puddle_holds(u, p)
        })
    }

    /// True if water standing at `u`'s level can lie at `p`: the water moulds around dirt
    /// mounds, so it stops where earth rises more than a little above the pool's floor.
    pub(super) fn puddle_holds(&self, u: &Puddle, p: Vec2) -> bool {
        if self.lumps.is_empty() {
            return true;
        }
        let at = |q: Vec2| self.lumps.iter().map(|l| l.height_at(q)).sum::<f32>();
        at(p) <= at(u.c) + PUDDLE_BANK
    }

    /// How deep the liquid is at `p`, 0..1: the puddle's own depth, fading to nothing towards its
    /// rim where it turns back into solid road.
    pub(super) fn puddle_depth(&self, p: Vec2) -> f32 {
        self.liquid_at(p).map_or(0.0, |u| {
            let band = crate::tuning::puddle_depth_band();
            let t = ((1.0 - Self::puddle_d2(u, p)) / band).clamp(0.0, 1.0);
            u.depth * t * t * (3.0 - 2.0 * t)
        })
    }

    /// How shallow or hard the mud at `p` is (0 = ordinary deep mud, 1 = hard crust); 0 outside
    /// a patch.
    pub(super) fn mud_firm(&self, p: Vec2) -> f32 {
        self.mud
            .iter()
            .filter(|u| Self::puddle_d2(u, p) < 1.0)
            .map(|u| u.firm)
            .fold(0.0, f32::max)
    }

    /// Like `mud_firm`, but over the ragged rim `mud_at` paints: the hardness of the patch that
    /// colours `p` most.
    pub(super) fn mud_firm_at(&self, p: Vec2) -> f32 {
        let (start, band) = (
            crate::tuning::mud_rim_start(),
            crate::tuning::mud_rim_band(),
        );
        self.mud
            .iter()
            .map(|u| {
                (
                    ((start - Self::puddle_d2(u, p)) / band).clamp(0.0, 1.0),
                    u.firm,
                )
            })
            .fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a })
            .1
    }

    /// 0..1: how close `p` is to a patch of mud (1 inside one, fading out to a few radii away).
    pub(super) fn mud_near(&self, p: Vec2) -> f32 {
        let (outer, fade) = (
            crate::tuning::mud_near_outer(),
            crate::tuning::mud_near_fade(),
        );
        self.mud
            .iter()
            .map(|u| ((outer - Self::puddle_d2(u, p)) / fade).clamp(0.0, 1.0))
            .fold(0.0, f32::max)
    }

    /// How liquid the mud at `p` is (0 = thick, 1 = soupy); 0 outside a patch.
    pub(super) fn mud_liquidity(&self, p: Vec2) -> f32 {
        let (start, band) = (
            crate::tuning::mud_liquid_start(),
            crate::tuning::mud_liquid_band(),
        );
        self.mud
            .iter()
            .filter(|u| Self::puddle_d2(u, p) < 1.0)
            .map(|u| {
                let t = ((start - Self::puddle_d2(u, p)) / band).clamp(0.0, 1.0);
                u.depth * t
            })
            .fold(0.0, f32::max)
    }

    /// What fills the puddle at `p`.
    pub(super) fn puddle_kind(&self, p: Vec2) -> Option<Liquid> {
        self.liquid_at(p).map(|u| u.kind)
    }

    /// True if `p` is in a patch of mud.
    pub(super) fn in_mud(&self, p: Vec2) -> bool {
        self.mud.iter().any(|u| Self::puddle_d2(u, p) < 1.0)
    }

    /// Sideways position of the racing line at sample `i`: the road's centre on straights,
    /// swinging to the inside of a bend (the sign matches the side a point is on, `signed`).
    pub(super) fn rut_centre(&self, i: usize) -> f32 {
        let n = self.n();
        let b = (0..7)
            .map(|k| {
                let j = (i + n + k - 3) % n;
                self.nrm[j].perp_dot(self.nrm[(j + 1) % n])
            })
            .sum::<f32>()
            / 7.0;
        (b / 0.05).clamp(-1.0, 1.0) * 0.35 * self.hw[i]
    }

    /// How muddy the road is at `p`: 1 in a patch, fading out over its ragged rim.
    pub(super) fn mud_at(&self, p: Vec2) -> f32 {
        let (start, band) = (
            crate::tuning::mud_rim_start(),
            crate::tuning::mud_rim_band(),
        );
        self.mud
            .iter()
            .map(|u| ((start - Self::puddle_d2(u, p)) / band).clamp(0.0, 1.0))
            .fold(0.0, f32::max)
    }

    /// How wet the road is at `p`: 1 in a puddle, fading to 0 at twice its size.
    pub(super) fn wetness(&self, p: Vec2) -> f32 {
        let (outer, fade) = (
            crate::tuning::puddle_wet_outer(),
            crate::tuning::puddle_wet_fade(),
        );
        self.puddles
            .iter()
            .filter(|u| u.kind != Liquid::Ice)
            .map(|u| ((outer - Self::puddle_d2(u, p)) / fade).clamp(0.0, 1.0))
            .fold(0.0, f32::max)
    }

    /// 0..1 how much a frozen puddle covers `p` (for the painted ice sheet).
    pub(super) fn ice_at(&self, p: Vec2) -> f32 {
        let (start, band) = (
            crate::tuning::puddle_paint_start(),
            crate::tuning::puddle_paint_band(),
        );
        self.puddles
            .iter()
            .filter(|u| u.kind == Liquid::Ice)
            .map(|u| ((start - Self::puddle_d2(u, p)) / band).clamp(0.0, 1.0))
            .fold(0.0f32, f32::max)
    }

    /// Closest point on segment `i`: (distance, t along the segment).
    pub(super) fn seg_dist(&self, p: Vec2, i: usize) -> (f32, f32) {
        if self.open && i + 1 >= self.n() {
            return (f32::MAX, 0.0);
        }
        let (a, b) = (self.pos[i], self.pos[self.seg_end(i)]);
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
            for i in 0..self.segment_count() {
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

    /// Height of every lump (and stone) together at `p`.
    pub(super) fn lump_h(&self, p: Vec2) -> f32 {
        self.lumps.iter().map(|l| l.height_at(p)).sum::<f32>() + self.mud_h(p)
    }

    /// 0..1 how strongly a dirt lump tints the road here (compacted earth on the heap).
    pub(super) fn lump_stain_at(&self, p: Vec2) -> f32 {
        self.lumps
            .iter()
            .map(|l| (l.height_at(p) / l.h.max(1.0)).clamp(0.0, 1.0))
            .fold(0.0f32, f32::max)
    }

    /// Height of the stones lying at `p` (0 on clear road), plus the raised kerbs. Cars are
    /// jolted by this, not lifted: it is kept out of `lump_h` so these never act as ramps.
    pub(super) fn stone_h(&self, p: Vec2) -> f32 {
        self.stones.iter().map(|s| s.height_at(p)).sum::<f32>() + self.kerb_h(p)
    }

    /// Height of the raised kerb at `p` (0 away from one).
    pub(super) fn kerb_h(&self, p: Vec2) -> f32 {
        if self.kerb.iter().all(|&k| k == 0.0) {
            return 0.0;
        }
        let (d, i, t) = self.nearest(p);
        if d > HALF_MAX.max(PAVED_MAX) + KERB_FALL {
            return 0.0;
        }
        let j = (i + 1) % self.n();
        let k = self.kerb[i] + (self.kerb[j] - self.kerb[i]) * t;
        let q = self.pos[i] + (self.pos[j] - self.pos[i]) * t;
        let s = (p - q).dot(self.lerp_nrm(i, t)) * k.signum();
        KERB_H * crate::tuning::kerb_height() * k.abs().min(1.0) * kerb_profile(s, self.hw_at(i, t).min(ROAD_HALF))
    }

    /// The dirt berm at `p`, which lies on segment `i` at `t` (from a nearest-point search):
    /// its height there (pixels), how far up it `p` is (0 off it .. 1 at the top) and the unit
    /// direction pointing out of the bend, into the bank. Zero height where there is none.
    pub(super) fn berm_on(&self, p: Vec2, i: usize, t: f32) -> (f32, f32, Vec2) {
        let j = self.seg_end(i);
        let b = self.berm[i] + (self.berm[j] - self.berm[i]) * t;
        if b == 0.0 {
            return (0.0, 0.0, Vec2::ZERO);
        }
        let out = self.lerp_nrm(i, t) * b.signum();
        let q = self.pos[i] + (self.pos[j] - self.pos[i]) * t;
        let k = b.abs().min(1.0);
        let up = k * berm_profile((p - q).dot(out), self.hw_at(i, t), k);
        let (a, b) = (self.berm_tall(i), self.berm_tall(j));
        ((a + (b - a) * t) * up, up, out)
    }

    /// The height of a full berm's crest at sample `i` (pixels): taller on dirt, easing over a
    /// few samples where the surface changes so the crest never steps.
    pub(super) fn berm_tall(&self, i: usize) -> f32 {
        const BLEND: usize = 4;
        let n = self.n();
        let at = |k: usize| {
            let j = i + n + k - BLEND;
            // (the bench's open strip does not wrap round)
            if self.open {
                (j.saturating_sub(n)).min(n - 1)
            } else {
                j % n
            }
        };
        let dirt = (0..=2 * BLEND)
            .filter(|&k| self.surface[at(k)] == Surface::Dirt)
            .count() as f32
            / (2 * BLEND + 1) as f32;
        let boost = 1.0 + (crate::tuning::berm_dirt_height() - 1.0) * dirt;
        BERM_H * crate::tuning::berm_height() * boost
    }

    /// How high the berm lifts the barrier at sample `i` on `side` (+1 = the +normal side): the
    /// barrier and fence stand on top of the mound that runs under them.
    pub(super) fn berm_lift(&self, i: usize, side: f32) -> f32 {
        let b = self.berm[i] * side;
        if b <= 0.0 {
            return 0.0;
        }
        let k = b.min(1.0);
        let edge = self.hw[i];
        self.berm_tall(i) * k * berm_profile(edge, edge, k)
    }

    /// How high the open ground at `p` is banked up to form the back of a berm: `None` unless
    /// `p` lies outside the road's edge behind one. The land itself rises into the mound, so its
    /// verge and grass run up the back with no seam. It eases off towards any other stretch of
    /// road, which must never be buried.
    pub(super) fn berm_ground(&self, p: Vec2, near: &mut Vec<usize>) -> Option<f32> {
        /// How far under the berm's own surface the ground is kept, where both are drawn.
        const UNDER: f32 = 0.7;
        /// Distance over which the bank fades out short of another road's barrier.
        const ROOM: f32 = 28.0;
        let (_, i, t) = self.nearest(p);
        let (height, _, out) = self.berm_on(p, i, t);
        if height <= UNDER {
            return None;
        }
        let j = self.seg_end(i);
        let q = self.pos[i] + (self.pos[j] - self.pos[i]) * t;
        if (p - q).dot(out) < self.hw_at(i, t) + 1.0 {
            return None; // on the road itself, which has its own surface
        }
        let n = self.n();
        let mut fade = 1.0f32;
        self.buckets.near(p, HALF_MAX.max(PAVED_MAX) + BARRIER + ROOM, near);
        for &k in near.iter() {
            let apart = (k + n - i) % n;
            if apart.min(n - apart) > 30 {
                let gap = self.seg_dist(p, k).0 - self.hw[k] - BARRIER;
                fade = fade.min((gap / ROOM).clamp(0.0, 1.0));
            }
        }
        (fade > 0.0).then(|| self.lerp_h(i, t) + (height - UNDER) * ease(fade))
    }

    /// How far (px) the pool or mud patch `u` reaches up onto a berm, with the direction out of
    /// the bend there. `None` if it is clear of every berm.
    pub(super) fn liquid_on_berm(&self, u: &Puddle) -> Option<(f32, Vec2)> {
        /// Share of a berm's full height below which its toe is as good as flat road.
        const FLAT: f32 = 0.03;
        /// The drawn outline wobbles a little outside the patch's radii.
        const WOBBLE: f32 = 1.15;
        const SPOKES: usize = 24;
        let side = vec2(-u.dir.y, u.dir.x);
        let mut worst: Option<(f32, Vec2)> = None;
        // Points round the outline and part way in, and the middle.
        for ring in [0.0, 0.5, 1.0] {
            for k in 0..SPOKES {
                let a = k as f32 * std::f32::consts::TAU / SPOKES as f32;
                let r = ring * WOBBLE;
                let p = u.c + u.dir * (a.cos() * u.rx * r) + side * (a.sin() * u.ry * r);
                let (_, i, t) = self.nearest(p);
                let (_, up, out) = self.berm_on(p, i, t);
                if up <= FLAT {
                    continue;
                }
                let q = self.pos[i] + (self.pos[self.seg_end(i)] - self.pos[i]) * t;
                let edge = self.hw_at(i, t);
                let k = (self.berm[i].abs()).min(1.0);
                let depth = ((p - q).dot(out) - (edge - berm_taper_reach(edge, k))).max(1.0);
                if worst.is_none_or(|(d, _)| depth > d) {
                    worst = Some((depth, out));
                }
            }
        }
        worst
    }

    /// No puddle, ice or mud lies on a berm: one that reaches onto a bank is slid back towards
    /// the inside of the bend, or taken away if the road has no room for it there. The stones on
    /// a deep pool's bed go where their pool goes.
    fn clear_liquid_off_berms(&mut self) {
        let mut puddles = std::mem::take(&mut self.puddles);
        let mut mud = std::mem::take(&mut self.mud);
        let mut stones = std::mem::take(&mut self.stones);
        // The bed stones of each pool (the only stones with a cap on their height).
        let bed = |u: &Puddle, s: &Stone| s.cap.is_finite() && s.c.distance(u.c) < u.rx.max(u.ry);
        puddles.retain_mut(|u| {
            let old = u.c;
            let mine: Vec<usize> = (0..stones.len()).filter(|&k| bed(u, &stones[k])).collect();
            match self.slide_off_berm(u) {
                true => {
                    for k in mine {
                        stones[k].c += u.c - old;
                    }
                    true
                }
                false => {
                    for k in mine.into_iter().rev() {
                        stones.remove(k);
                    }
                    false
                }
            }
        });
        mud.retain_mut(|u| self.slide_off_berm(u));
        self.puddles = puddles;
        self.mud = mud;
        self.stones = stones;
    }

    /// Slides `u` inwards until it is clear of every berm. False if it cannot be, without
    /// leaving the road.
    fn slide_off_berm(&self, u: &mut Puddle) -> bool {
        for _ in 0..4 {
            let Some((depth, out)) = self.liquid_on_berm(u) else {
                return true;
            };
            u.c -= out * (depth + 2.0);
            let (d, i, t) = self.nearest(u.c);
            let side = vec2(-u.dir.y, u.dir.x);
            let across = (u.dir.dot(out) * u.rx).hypot(side.dot(out) * u.ry);
            if d + across > self.hw_at(i, t) - 2.0 {
                return false;
            }
        }
        self.liquid_on_berm(u).is_none()
    }

    /// True if `p` is on a dirt lump (mud bowls are dips, not launch ramps).
    pub(super) fn on_lump(&self, p: Vec2) -> bool {
        let dirt: f32 = self.lumps.iter().map(|l| l.height_at(p)).sum();
        dirt > 1.0
    }

    /// Height offset of mud bowls carved into the road at `p` (negative in a dip).
    pub(super) fn mud_h(&self, p: Vec2) -> f32 {
        self.mud.iter().map(|u| u.mud_bowl_at(p)).sum()
    }

    pub(super) fn lerp_h(&self, i: usize, t: f32) -> f32 {
        self.h[i] + (self.h[(i + 1) % self.n()] - self.h[i]) * t
    }

    /// Height of the ground under the road: the road itself, except on a bridge deck.
    pub(super) fn ground_h(&self, i: usize, t: f32) -> f32 {
        let j = (i + 1) % self.n();
        self.lerp_h(i, t) - (self.span[i] + (self.span[j] - self.span[i]) * t)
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

/// Widest a road may grow, as a multiple of `ROAD_HALF`, with another stretch of road `d` away:
/// the free space between the two (barriers and `BARRIER_GAP` included) is shared, as the other may
/// widen too.
fn shared_room(d: f32) -> f32 {
    1.0 + (d - 2.0 * ROAD_HALF - 2.0 * BARRIER - BARRIER_GAP) / (2.0 * ROAD_HALF)
}

/// Join all the shapes' centre lines, resample evenly, smooth out the joins between shapes and lay
/// the result on the land. `cross` is the world position of a crossing, if the loop has one;
/// `kind` says whether one road jumps or bridges the other (or they just cross at one level).
pub(super) fn build_road(
    parts: &[Part],
    land: &mut Land,
    cross: Option<Vec2>,
    kind: Cross,
    look: usize,
) -> Road {
    // The road under a jump: how wide it is where the jump crosses it.
    let jump_half = rand::gen_range(JUMP_HALF_MIN, JUMP_HALF_MAX);
    let reach = match kind {
        Cross::Bridge => bridge_span() + bridge_ramp(),
        _ => gap_half(jump_half) + ramp_len(jump_half),
    };
    let flat_to = match kind {
        Cross::Bridge => bridge_span(),
        _ => gap_half(jump_half),
    };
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
    // 4b. Where one shape hands over to the next the curvature jumps (a straight meets a bend
    //     head on). Smooth harder close to each hand-over, fading out with distance, so the road
    //     eases into its bends instead of looking stitched. Left alone near a crossing, which
    //     must stay straight.
    let joins: Vec<usize> = (0..n).filter(|&i| part[i] != part[(i + 1) % n]).collect();
    let join_reach = crate::tuning::count(crate::tuning::gen_join_reach()).max(1) as f32;
    let blend: Vec<f32> = (0..n)
        .map(|i| {
            let d = joins
                .iter()
                .map(|&j| {
                    let g = i.abs_diff(j);
                    g.min(n - g)
                })
                .min()
                .unwrap_or(n) as f32;
            let near_cross = cross.is_some_and(|x| pos[i].distance(x) < CROSS_CLEAR + 40.0);
            if near_cross {
                0.0
            } else {
                0.5 * ease((1.0 - d / join_reach).clamp(0.0, 1.0))
            }
        })
        .collect();
    for _ in 0..crate::tuning::count(crate::tuning::gen_join_passes()) {
        let old = pos.clone();
        for i in 0..n {
            let avg = (old[(i + n - 1) % n] + old[(i + 1) % n]) * 0.5;
            pos[i] = old[i] + (avg - old[i]) * blend[i];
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
    // The two roads through a crossing: `over` is the horizontal one (it jumps), `under` the
    // vertical one (it runs along the trench floor). Both start from the same ground height.
    let near = |i: usize, x: Vec2| pos[i].distance(x);
    let over: Vec<usize> = cross.map_or(vec![], |x| {
        (0..n)
            .filter(|&i| {
                nrm[i].y.abs() > 0.9
                    && (pos[i].y - x.y).abs() < 10.0
                    && (pos[i].x - x.x).abs() <= reach + 6.0
            })
            .collect()
    });
    let under: Vec<usize> = cross.map_or(vec![], |x| {
        (0..n)
            .filter(|&i| {
                nrm[i].x.abs() > 0.9
                    && (pos[i].x - x.x).abs() < 10.0
                    && (pos[i].y - x.y).abs() <= ROAD_HALF + BARRIER + 6.0
            })
            .collect()
    });
    let hub = |set: &[usize], x: Vec2| {
        set.iter()
            .copied()
            .min_by(|&a, &b| near(a, x).total_cmp(&near(b, x)))
    };
    let hubs = cross.and_then(|x| Some((hub(&over, x)?, hub(&under, x)?)));
    if let (Some(x), Some((ia, ib))) = (cross, hubs) {
        let floor = 0.5 * (h[ia] + h[ib]);
        for &i in &over {
            if (pos[i].x - x.x).abs() < flat_to + 16.0 {
                h[i] = floor;
            }
        }
        for &i in &under {
            h[i] = floor;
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
    // A circuit that is all tar only ever rolls gently: a lower slope limit and a longer smooth.
    let all_tar = parts.iter().all(|p| p.surface.is_paved());
    // How far along the road over the crossing it is held level. A bridge's whole approach is:
    // it climbs from the crossing's own level, never from a dip or a rise in the ground that
    // would steepen it.
    let bridge = kind == Cross::Bridge;
    let flat_over = if bridge { reach } else { flat_to } + 16.0;
    let slope = if all_tar { 0.12 } else { 0.27 };
    for _ in 0..80 {
        for i in 0..n {
            relax(&mut h, i, (i + 1) % n, slope * STEP);
        }
        for &(i, j, d) in &pairs {
            relax(&mut h, i, j, 0.12 * d);
        }
    }
    // A final light smooth takes the corners off any kinks the limits left behind.
    for _ in 0..if all_tar { 60 } else { 6 } {
        let old = h.clone();
        for i in 0..n {
            h[i] = 0.5 * old[i] + 0.25 * (old[(i + n - 1) % n] + old[(i + 1) % n]);
        }
    }
    // Keep the crossing roads level with each other after the smoothing.
    if let (true, Some(x), Some((ia, ib))) = (all_tar || bridge, cross, hubs) {
        let floor = 0.5 * (h[ia] + h[ib]);
        for &i in &over {
            if (pos[i].x - x.x).abs() < flat_over {
                h[i] = floor;
            }
        }
        for &i in &under {
            h[i] = floor;
        }
        // Re-levelling leaves a step where the flat zone meets the road around it: smooth the
        // rest of the lap into it (the zone itself stays pinned) so tar never has a sudden dip.
        let mut pinned = vec![false; n];
        for &i in &over {
            pinned[i] = (pos[i].x - x.x).abs() < flat_over;
        }
        for &i in &under {
            pinned[i] = true;
        }
        for _ in 0..300 {
            let old = h.clone();
            for i in 0..n {
                if !pinned[i] {
                    h[i] = 0.5 * old[i] + 0.25 * (old[(i + n - 1) % n] + old[(i + 1) % n]);
                }
            }
        }
    }

    // 5b. The road must never dip down as it heads towards the back of the map: the view looks
    //     down from the front, so a stretch falling away from the camera is foreshortened and
    //     hidden behind its own near barrier. Wherever a step along the road moves backwards
    //     (or forwards) it may not drop (or climb); sideways steps are free. The two ends of a
    //     step that breaks this are pulled level, repeatedly, until none are left.
    //     Tarmac is also kept from climbing or dropping steeply (`TAR_SLOPE`): the levelling can
    //     otherwise leave a stair of flat bits and sharp steps on it. Both rules only ever pull
    //     a step's ends towards each other, so they never fight.
    //     The flat roads at the crossing (`pinned_x`) stay put: the road next to them gives way.
    const TAR_SLOPE: f32 = 0.4;
    let mut pinned_x = vec![false; n];
    if let Some(x) = cross {
        for &i in &over {
            pinned_x[i] = (pos[i].x - x.x).abs() < flat_over;
        }
        for &i in &under {
            pinned_x[i] = true;
        }
    }
    let paved = |k: usize| parts[part[k]].surface.is_paved();
    let level_back = |h: &mut Vec<f32>| {
        // (a slope cap spreads a steep climb along the road slowly, so allow plenty of passes)
        for _ in 0..3000 {
            let mut worst = 0.0f32;
            for i in 0..n {
                let j = (i + 1) % n;
                let d = pos[j] - pos[i];
                let len = d.length().max(1e-4);
                let back = -d.y / len; // >0 heading to the back, <0 to the front
                let rise = h[j] - h[i];
                let (pull, share) = if back.abs() >= 0.2 && rise * back < 0.0 {
                    (rise, 0.5)
                } else if paved(i)
                    && paved(j)
                    && !(pinned_x[i] && pinned_x[j])
                    && rise.abs() > TAR_SLOPE * len
                {
                    // (all of the pull goes to the free end when the other is pinned)
                    let share = if pinned_x[i] {
                        0.0
                    } else if pinned_x[j] {
                        1.0
                    } else {
                        0.5
                    };
                    (rise - rise.signum() * TAR_SLOPE * len, share)
                } else {
                    continue;
                };
                h[i] += pull * share;
                h[j] -= pull * (1.0 - share);
                worst = worst.max(pull.abs());
            }
            if worst < 0.01 {
                break;
            }
        }
    };
    level_back(&mut h);
    // Levelling leaves sharp kinks (steep dips) where a corner turns from heading backwards to
    // sideways. Spread them over a long stretch of road: smooth, then re-level, a few times, so
    // the road eases into and out of every dip. The crossing roads stay pinned.
    for _ in 0..4 {
        for _ in 0..40 {
            let old = h.clone();
            for i in 0..n {
                if !pinned_x[i] {
                    h[i] = 0.5 * old[i] + 0.25 * (old[(i + n - 1) % n] + old[(i + 1) % n]);
                }
            }
        }
        level_back(&mut h);
    }

    // 5c. Keep the road on screen: a stretch near the back of the map must not be lifted so high
    //     that it (or its barriers, or a ramp on it) rides off the top of the window. Rather than
    //     flattening those stretches (which would lay them edge-on to the camera), all heights
    //     (road and land alike) are scaled down together until everything fits.
    const TOP_MARGIN: f32 = 70.0;
    let mut fit = 1.0f32;
    for i in 0..n {
        let (sp, scale) = project(pos[i]);
        let ceiling = (sp.y - TOP_MARGIN) / scale - WALL_H - crate::tuning::mound_h_max() - 3.0;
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
    // Asking for 0 smooths loose roads; leaving it unset keeps the usual undulation. The noise
    // above is always drawn so a fixed seed still places everything else the same way.
    let bump_on = spec::get().feature(spec::BUMPS).unwrap_or(1) > 0;
    let bump_amp = if bump_on {
        2.8 * crate::tuning::bump_height()
    } else {
        0.0
    };
    let mut saw_bump = false;
    for i in 0..n {
        // Paved stretches are smooth; loose surfaces stay bumpy.
        // (nor the levelled ground a bridge climbs from: the approach would carry the bumps)
        let rough = if parts[part[i]].surface.is_paved() || !bump_on || (bridge && pinned_x[i]) {
            0.0
        } else {
            saw_bump = true;
            bump_amp
        };
        h[i] += bump[i] / peak * rough;
    }

    //    c) Dirt lumps: heaps of earth sitting in the middle of dirt roads, to be driven over (or
    //       sometimes round). Only on long straight, horizontal dirt stretches (never on
    //       tarmac, corners or vertical roads), often several in a row.
    let loose = |k: usize| matches!(parts[part[k]].surface, Surface::Dirt | Surface::Mud);
    // Lumps lie on dirt (snowy dirt too) and mud, though dirt gets them most.
    let lumpy = |k: usize| {
        matches!(
            parts[part[k]].surface,
            Surface::Dirt | Surface::SnowDirt | Surface::Mud
        )
    };
    let unpaved = |k: usize| !parts[part[k]].surface.is_paved();
    let dir = |k: usize| (pos[(k + 4) % n] - pos[(k + n - 4) % n]).normalize_or_zero();
    let by_crossing = |i: usize| cross.is_some_and(|x| pos[i].distance(x) < CROSS_CLEAR);
    let straight_run = |i: usize, reach: isize| {
        if by_crossing(i) {
            return false;
        }
        let d0 = dir(i);
        // Lumps are only ever driven horizontally across the screen (left or right), so the
        // profile is seen from the side; never on a stretch running up or down the screen.
        let straight = crate::tuning::gen_lump_straight();
        if d0.x.abs() < crate::tuning::gen_lump_horizontal() {
            return false;
        }
        // The road must be fairly straight, dirt, and clear of sharp corners a short way either side.
        let stride = crate::tuning::count(crate::tuning::gen_lump_stride()).max(1) as isize;
        // Ahead of the mound the road stays straight a little further, so a mound never sits
        // right where a bend begins.
        let margin = crate::tuning::count(crate::tuning::gen_lump_curve_margin()) as isize;
        (-reach..=reach + margin).all(|s| {
            let k = (i + n).wrapping_add_signed(s * stride) % n;
            part[k] != 0 && lumpy(k) && dir(k).dot(d0) > straight
        })
    };
    // A curve lies just beyond the straight run on both sides, so the straight is boxed in
    // between two bends: cars leave one with room to build speed for the ramp and must brake
    // for the next. Used for the knot, which holds the biggest mounds.
    let between_curves = |i: usize, reach: isize| {
        let d0 = dir(i);
        let straight = crate::tuning::gen_lump_straight();
        let stride = crate::tuning::count(crate::tuning::gen_lump_stride()).max(1) as isize;
        let margin = crate::tuning::count(crate::tuning::gen_lump_curve_margin()) as isize;
        let from = (reach + margin) * stride + 1;
        let bend = |sign: isize| {
            (from..from + 12).any(|s| {
                let k = (i + n).wrapping_add_signed(sign * s) % n;
                dir(k).dot(d0) <= straight
            })
        };
        bend(-1) && bend(1)
    };
    let mut order: Vec<usize> = (0..n).collect();
    for k in (1..n).rev() {
        order.swap(k, rand::gen_range(0, k + 1));
    }
    // A chain: lumps this many samples apart, each one's lip landing before the next slope.
    let chain_gap = crate::tuning::count(crate::tuning::gen_lump_gap());
    // Rally fields: links this far apart, each holding three mounds `field_stagger` apart.
    let field_gap = crate::tuning::count(crate::tuning::gen_field_gap());
    let field_stagger = crate::tuning::count(crate::tuning::gen_field_stagger());
    let sample_gap = |a: usize, b: usize| {
        let g = (a as i32 - b as i32).unsigned_abs() as usize;
        g.min(n - g)
    };
    // The map spec (tuner) can cap how many of each road feature are placed.
    let spec = spec::get();
    let cap = |f: usize, usual: usize| spec.feature(f).unwrap_or(usual);
    // The climate decides how much liquid lies about: a desert is nearly dry, an autumn wood sodden.
    let wet = match look {
        2 => crate::tuning::gen_wet_desert(),
        3 => crate::tuning::gen_wet_snow(),
        4 => crate::tuning::gen_wet_autumn(),
        _ => crate::tuning::gen_wet_meadow(),
    } / 100.0;
    let damp = |n: usize| (n as f32 * wet).round() as usize;
    let (chain_cap, field_cap) = (
        cap(spec::LUMP_CHAINS, usize::MAX),
        cap(spec::FIELDS, usize::MAX),
    );
    // Normally at most 40 lump starts; asking for more chains lifts the limit.
    let start_limit = if spec.feature(spec::LUMP_CHAINS).is_some() {
        chain_cap.saturating_mul(4).max(40)
    } else {
        crate::tuning::count(crate::tuning::gen_lump_starts())
    };
    let mut starts: Vec<usize> = vec![];
    let mut chains: Vec<Vec<(usize, f32)>> = vec![];
    // Parallel to `chains`: true for a rally field (mounds everywhere across the road).
    let mut fields: Vec<bool> = vec![];
    // Parallel to `chains`: true for a cluster (a tight knot of big lumps on one spot).
    let mut clusters: Vec<bool> = vec![];

    for i in order {
        // Dirt packs its chains closer together than mud or anything else, so it gets more.
        let dirty = matches!(parts[part[i]].surface, Surface::Dirt | Surface::SnowDirt);
        let apart = if dirty {
            crate::tuning::gen_lump_apart_dirt()
        } else {
            crate::tuning::gen_lump_apart_other()
        };
        // (0 lets chains start right on top of each other, to make odd shapes.)
        let spacing = (apart * chain_gap as f32).round() as usize;
        if starts.iter().any(|&s| sample_gap(i, s) < spacing) || !straight_run(i, 4) {
            continue;
        }
        if starts.len() >= start_limit || chains.len() >= chain_cap {
            break;
        }
        // Mud roads get slightly fewer mounds than dirt, in shorter chains.
        let muddy = parts[part[i]].surface == Surface::Mud;
        if muddy && crate::tuning::chance(crate::tuning::gen_mud_lump_skip()) {
            continue;
        }
        starts.push(i);
        let mut off_hint = rand::gen_range(-1.0f32, 1.0);
        let mut chain = vec![(i, off_hint)];
        let slalom = rand::gen_range(0, 2) == 0;
        // Some dirt stretches are a proper rally field: a long run of mounds across the whole
        // width of the road, not just down its middle.
        let is_field = !muddy
            && crate::tuning::chance(crate::tuning::gen_field_chance())
            && straight_run(i, 8)
            && fields.iter().filter(|&&f| f).count() < field_cap;
        fields.push(is_field);
        // Sometimes the lumps are not strung out but heaped together: a knot of big ones.
        let is_cluster = dirty
            && !is_field
            && crate::tuning::chance(crate::tuning::gen_cluster_chance())
            && {
                // A big, spread-out cluster needs a long enough straight to sit on.
                let reach = ((crate::tuning::gen_cluster_spread()
                    / crate::tuning::count(crate::tuning::gen_lump_stride()).max(1) as f32)
                    .ceil() as isize)
                    .max(6);
                straight_run(i, reach) && between_curves(i, reach)
            };
        clusters.push(is_cluster);
        let gap = if is_field { field_gap } else { chain_gap };
        let links = if is_cluster {
            0 // one start: the whole knot is built round it below
        } else if is_field {
            rand::gen_range(2, 4) // 2..=3 more
        } else if muddy {
            rand::gen_range(0, 3) // 0..=2 more
        } else {
            crate::tuning::draw(crate::tuning::gen_lump_links_min(), crate::tuning::gen_lump_links_max()) // more lumps after the first
        };
        // Each link may be nudged along the road, so chains are not evenly spaced.
        let jitter = (crate::tuning::gen_lump_jitter() / 100.0 * gap as f32).round() as isize;
        for j in 1..=links {
            let nudge = if jitter > 0 {
                rand::gen_range(-(jitter as i32), jitter as i32 + 1) as isize
            } else {
                0
            };
            let k = ((i + j * gap) % n).wrapping_add_signed(nudge) % n;
            if !straight_run(k, if is_field { 8 } else { 4 })
                || starts.iter().any(|&s| sample_gap(k, s) < gap.saturating_sub(jitter as usize))
            {
                break;
            }
            starts.push(k);
            // Either the same line again, or weaving left and right round them.
            off_hint = if slalom {
                -off_hint
            } else {
                rand::gen_range(-1.0f32, 1.0)
            };
            chain.push((k, off_hint));
        }
        chains.push(chain);
    }

    //    b) Width: the same everywhere, except for one wide section per track, only where a chain
    //       of lumps sits on dirt (so there is room to drive round them).
    let mut wide_span: Option<(f32, f32)> = None; // (centre sample, half length of the flat part)
    if !chains.is_empty() {
        // Rally fields get the extra width first: that is where the room is wanted.
        let pool: Vec<usize> = (0..chains.len()).filter(|&c| fields[c]).collect();
        let c = if pool.is_empty() {
            rand::gen_range(0, chains.len())
        } else {
            pool[rand::gen_range(0, pool.len())]
        };
        let chain = &chains[c];
        let span = ((chain.len() - 1) * if fields[c] { field_gap } else { chain_gap }) as f32;
        wide_span = Some((
            (chain[0].0 as f32 + span / 2.0) % n as f32,
            span / 2.0 + 6.0,
        ));
    }
    let wide_amp = rand::gen_range(0.5f32, 1.0);
    //       Run-off: on some bends (any surface) the road opens out beyond the kerb, so the
    //       barrier sits a little further back than usual, as on a real circuit. Picked from the
    //       sample index (not the RNG) so the rest of the map is unchanged. Never wider than the
    //       bend's own radius or the room left by other stretches of road allow.
    // How sharply the road bends at each sample (smoothed; the sign says which side is the inside).
    let turn: Vec<f32> = {
        let raw: Vec<f32> = (0..n).map(|i| nrm[i].perp_dot(nrm[(i + 1) % n])).collect();
        (0..n)
            .map(|i| (0..7).map(|k| raw[(i + n + k - 3) % n]).sum::<f32>() / 7.0)
            .collect()
    };
    let bendy = |i: usize| turn[i].abs() > 0.035 && part[i] != 0 && !by_crossing(i);
    let mut runoff_n = 0;
    let runoff: Vec<f32> = {
        // The sharpest bend within reach of each sample (not the smoothed one, which hides kinks
        // where an edge pushed outwards would fold over itself).
        let sharp: Vec<f32> = {
            let raw: Vec<f32> = (0..n)
                .map(|i| nrm[i].perp_dot(nrm[(i + 1) % n]).abs())
                .collect();
            (0..n)
                .map(|i| {
                    (0..25)
                        .map(|k| raw[(i + n + k - 12) % n])
                        .fold(0.0f32, f32::max)
                })
                .collect()
        };
        let bend = sharp;
        // Where each bend starts: wanted or not, decided once per bend.
        let runoff_cap = spec.feature(spec::RUNOFFS);
        let mut want = vec![0.0f32; n];
        let first = (0..n).find(|&i| !bendy(i)).unwrap_or(0);
        let mut i = 0;
        while i < n {
            let k = (first + i) % n;
            if bendy(k) {
                let mut len = 0;
                while i + len < n && bendy((first + i + len) % n) {
                    len += 1;
                }
                if hash01(k, 4242) < 0.5 && runoff_cap.is_none_or(|c| runoff_n < c) {
                    runoff_n += 1;
                    let amp = (0.18 + 0.14 * hash01(k, 4243)) * crate::tuning::runoff_width();
                    for m in 0..len {
                        want[(first + i + m) % n] = amp;
                    }
                }
                i += len;
            } else {
                i += 1;
            }
        }
        // Ease in and out along the road.
        for _ in 0..3 {
            let old = want.clone();
            for i in 0..n {
                want[i] = (0..9).map(|k| old[(i + n + k - 4) % n]).sum::<f32>() / 9.0;
            }
        }
        (0..n)
            .map(|i| {
                if want[i] <= 0.0 {
                    return 0.0;
                }
                // Room: half the distance to any other stretch, less its own half-width and a
                // slim barrier; and no wider than the bend's radius.
                let mut room = 0.7 * (STEP / bend[i].max(1e-4)) / ROAD_HALF;
                for k in 0..n {
                    let g = (k + n - i) % n;
                    if g.min(n - g) > 40 && (h[k] - h[i]).abs() <= 14.0 {
                        room = room.min(shared_room(pos[k].distance(pos[i])));
                    }
                }
                want[i].min((room - 1.0).max(0.0))
            })
            .collect()
    };
    // Random width: a few slow waves round the loop (whole periods, so it closes seamlessly) make
    // the road drift between its full width and `ORDINARY_MIN`  (never wider: that room is for neighbours).
    let waves: Vec<(f32, f32, f32)> = (2..=4)
        .map(|k| {
            (
                k as f32,
                rand::gen_range(0.0f32, std::f32::consts::TAU),
                rand::gen_range(0.3f32, 1.0),
            )
        })
        .collect();
    let wave_sum: f32 = waves.iter().map(|w| w.2).sum();
    let wobble = |i: usize| -> f32 {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let s: f32 = waves.iter().map(|&(k, ph, amp)| amp * (k * a + ph).sin()).sum();
        1.0 - (1.0 - ORDINARY_MIN / ROAD_HALF) * (0.5 + 0.5 * s / wave_sum)
    };
    // Swells: the road also opens out gently along a few straight stretches (a flat part with a
    // long ramp each side, so the width never jumps). Kept off bends, crossings and the start
    // part, and no wider than the room left by other stretches of road.
    const SWELL_RAMP: f32 = 28.0;
    let swell: Vec<f32> = {
        let mut out = vec![0.0f32; n];
        let count = rand::gen_range(1usize, 4);
        // Where a sharp bend starts: a swell just before one makes a wide braking and overtaking
        // zone that funnels into the corner.
        let braking: Vec<usize> = (0..n)
            .filter(|&i| {
                turn[i].abs() > 0.06
                    && turn[(i + n - 1) % n].abs() <= 0.06
                    && part[i] != 0
                    && !by_crossing(i)
            })
            .collect();
        for _ in 0..count {
            let mut c = rand::gen_range(0usize, n);
            let core = rand::gen_range(6.0f32, 20.0);
            let reach = (core + SWELL_RAMP) as usize + 1;
            let pick = rand::gen_range(0usize, n);
            if !braking.is_empty() && crate::tuning::chance(crate::tuning::gen_brake_zone()) {
                c = (braking[pick % braking.len()] + n - reach - 4) % n;
            }
            let near = |k: usize| (0..=2 * reach).map(move |m| (k + n + m - reach) % n);
            if near(c).any(|k| turn[k].abs() > 0.02 || part[k] == 0 || by_crossing(k)) {
                continue;
            }
            let mut amp = rand::gen_range(0.3f32, 1.0);
            for k in near(c) {
                for j in 0..n {
                    let g = (j + n - k) % n;
                    if g.min(n - g) > 40 && (h[j] - h[k]).abs() <= 14.0 {
                        let room = shared_room(pos[j].distance(pos[k]));
                        amp = amp.min((room - 1.0).max(0.0));
                    }
                }
            }
            for (i, o) in out.iter_mut().enumerate() {
                let g = (i as f32 - c as f32).abs();
                let g = g.min(n as f32 - g);
                *o = o.max(amp * ease((1.0 - (g - core) / SWELL_RAMP).clamp(0.0, 1.0)));
            }
        }
        out
    };
    // Pinches: the road also narrows at a few points (same flat part and long ramps as a swell),
    // so the width shrinks and grows back gradually. Kept off bends, crossings, the start part
    // and anywhere a swell already opens the road out.
    let pinch: Vec<f32> = {
        let mut out = vec![0.0f32; n];
        for _ in 0..rand::gen_range(1usize, 4) {
            let c = rand::gen_range(0usize, n);
            let core = rand::gen_range(4.0f32, 14.0);
            let reach = (core + SWELL_RAMP) as usize + 1;
            if (0..=2 * reach).any(|m| {
                let k = (c + n + m - reach) % n;
                turn[k].abs() > 0.02 || part[k] == 0 || by_crossing(k) || swell[k] > 0.0
            }) {
                continue;
            }
            let amp = rand::gen_range(0.15f32, 0.375);
            for (i, o) in out.iter_mut().enumerate() {
                let g = (i as f32 - c as f32).abs();
                let g = g.min(n as f32 - g);
                *o = o.max(amp * ease((1.0 - (g - core) / SWELL_RAMP).clamp(0.0, 1.0)));
            }
        }
        out
    };
    // How paved each sample is, 0..1, smoothed so the width never jumps where the surface changes.
    let paved_w: Vec<f32> = (0..n)
        .map(|i| {
            (0..25)
                .map(|k| f32::from(parts[part[(i + n + k - 12) % n]].surface.is_paved()))
                .sum::<f32>()
                / 25.0
        })
        .collect();
    // The road below the jump, all the way along its approach (wider than `under`, which is just
    // the stretch the trench cuts across).
    let under_set: Vec<bool> = (0..n)
        .map(|i| cross.is_some_and(|x| nrm[i].x.abs() > 0.9 && (pos[i].x - x.x).abs() < 10.0))
        .collect();
    // Widest the road may be so the barrier on the inside of a bend still curves round with a
    // radius of at least `gen_inner_radius` (a wider road would pinch it into a sharp point). The
    // sharpest bend within reach of each sample counts, then it is smoothed so the road narrows and
    // widens again gradually.
    let inner_cap: Vec<f32> = {
        let raw: Vec<f32> = (0..n)
            .map(|i| nrm[i].perp_dot(nrm[(i + 1) % n]).abs())
            .collect();
        let mut cap: Vec<f32> = (0..n)
            .map(|i| {
                let sharp = (0..25)
                    .map(|k| raw[(i + n + k - 12) % n])
                    .fold(0.0f32, f32::max);
                if by_crossing(i) {
                    f32::MAX
                } else {
                    STEP / sharp.max(1e-4) - BARRIER - crate::tuning::gen_inner_radius()
                }
            })
            .collect();
        for _ in 0..3 {
            let old = cap.clone();
            for i in 0..n {
                cap[i] = (0..9)
                    .map(|k| old[(i + n + k - 4) % n].min(400.0))
                    .sum::<f32>()
                    / 9.0;
            }
        }
        cap
    };
    let hw: Vec<f32> = (0..n)
        .map(|i| {
            let extra = wide_span.map_or(0.0, |(c, core)| {
                let g = (i as f32 - c).abs();
                let g = g.min(n as f32 - g);
                wide_amp * ease((1.0 - (g - core) / 24.0).clamp(0.0, 1.0))
            });
            // Racetracks run a little wider than dirt roads, though not as wide as the widest.
            let paved = paved_w[i];
            let w = ROAD_HALF
                * (1.0 + (PAVED_SCALE - 1.0) * paved)
                // Paved roads keep a steady width: no wavy racetracks.
                * (1.0 + (wobble(i) - 1.0) * (1.0 - paved))
                * (1.0 + extra.max(runoff[i]).max(swell[i]))
                * (1.0 - pinch[i])
                * (crate::tuning::gen_road_width() / 100.0);
            // The road running along a jump's trench floor is narrow, easing in over its approach;
            // the road that leaps it keeps its width.
            let w = match cross {
                Some(x) if kind == Cross::Jump && under_set[i] => {
                    let e = ease(((CROSS_CLEAR - pos[i].distance(x)) / 120.0).clamp(0.0, 1.0));
                    w + (jump_half - w) * e
                }
                _ => w,
            };
            w.min(inner_cap[i].max(ORDINARY_MIN))
                .clamp(HALF_MIN, HALF_MAX + (PAVED_MAX - HALF_MAX) * paved)
        })
        .collect();

    //       Raised kerbs on the inside of bends of loose-surface roads (tarmac has its painted
    //       ones). Which side, signed, and how strongly: smoothed so they ease in and out.
    let kerb_cap = spec.feature(spec::KERBS);
    let mut kerb_n = 0;
    let kerb: Vec<f32> = {
        let ok = |i: usize| bendy(i) && parts[part[i]].surface != Surface::Asphalt;
        let mut side = vec![0.0f32; n];
        // Only some bends get one: decided once per bend (from its index, not the RNG).
        let first = (0..n).find(|&i| !ok(i)).unwrap_or(0);
        let mut i = 0;
        while i < n {
            let k = (first + i) % n;
            if ok(k) {
                let mut len = 0;
                while i + len < n && ok((first + i + len) % n) {
                    len += 1;
                }
                if hash01(k, 5151) < 0.45 && kerb_cap.is_none_or(|c| kerb_n < c) {
                    kerb_n += 1;
                    for m in 0..len {
                        let s = (first + i + m) % n;
                        side[s] = turn[s].signum();
                    }
                }
                i += len;
            } else {
                i += 1;
            }
        }
        (0..n)
            .map(|i| (0..9).map(|k| side[(i + n + k - 4) % n]).sum::<f32>() / 9.0)
            .collect()
    };

    // Half-width of a lump across the road, independent of its height: some are narrow heaps with
    // room to drive round, some span the whole road.
    let lump_half_width = |road_hw: f32| {
        let full = (road_hw - 4.0).max(1.0);
        if crate::tuning::chance(crate::tuning::gen_lump_full_chance()) {
            full
        } else {
            crate::tuning::between(crate::tuning::gen_lump_width_min(), crate::tuning::gen_lump_width_max())
                .min(full)
        }
    };
    // The lumps themselves, now the road width is known.
    let mut lumps: Vec<Lump> = vec![];
    for (ci, chain) in chains.iter().enumerate() {
        for &(i0, off0) in chain {
            // A rally field packs three mounds per link, staggered along the road and spread
            // over the lanes; an ordinary link has just one.
            let spots: Vec<(usize, f32)> = if clusters[ci] {
                // A knot: several lumps within a few samples of each other, across the whole road.
                let count = crate::tuning::draw(
                    crate::tuning::gen_cluster_min(),
                    crate::tuning::gen_cluster_max(),
                )
                .max(2);
                let spread = crate::tuning::gen_cluster_spread();
                let mut knot: Vec<(isize, f32)> = (0..count)
                    .map(|_| {
                        let d = (rand::gen_range(-1.0f32, 1.0) * spread).round() as isize;
                        (d, rand::gen_range(-1.0f32, 1.0))
                    })
                    .collect();
                // In driving order, so the first lump of the knot is the one met first.
                knot.sort_by_key(|&(d, _)| d);
                knot.into_iter()
                    .map(|(d, off)| ((i0 + n).wrapping_add_signed(d) % n, off))
                    .collect()
            } else if fields[ci] {
                vec![
                    (i0, off0),
                    (
                        (i0 + field_stagger) % n,
                        -off0.signum() * rand::gen_range(0.4f32, 1.0),
                    ),
                    ((i0 + 2 * field_stagger) % n, rand::gen_range(-1.0f32, 1.0)),
                ]
            } else {
                vec![(i0, off0)]
            };
            let first_lump = lumps.len();
            for (i, off_hint) in spots {
                // A good spread from small to big mounds, with the odd really large one.
                let mut r = rand::gen_range(0.0f32, 1.0);
                if rand::gen_range(0.0f32, 1.0) < 0.15 {
                    r = 0.85 + 0.15 * rand::gen_range(0.0f32, 1.0);
                }
                if fields[ci] {
                    r *= 0.8; // a bit smaller so there are lines through them
                }
                if clusters[ci] && !crate::tuning::chance(crate::tuning::gen_cluster_mix()) {
                    r = 0.7 + 0.3 * rand::gen_range(0.0f32, 1.0); // a knot is mostly big ones
                }
                let mut height = crate::tuning::mound_h_max() * (0.2 + 0.8 * r);
                if clusters[ci] {
                    // Heaped lumps overlap and their heights add, so keep each one lower.
                    height *= crate::tuning::gen_cluster_height() / 100.0;
                }
                let w = lump_half_width(hw[i]);
                let reach = (hw[i] - 4.0 - w).max(0.0);
                lumps.push(Lump {
                    c: pos[i] + nrm[i] * (off_hint * reach).clamp(-reach, reach),
                    dir: dir(i),
                    len: height / rand::gen_range(0.28f32, 0.34),
                    hw: w,
                    h: height,
                });
            }
            if clusters[ci] && lumps.len() > first_lump {
                // The biggest lump of a knot comes first; swap it with the first one's size.
                let knot = &mut lumps[first_lump..];
                let big = (0..knot.len())
                    .max_by(|&a, &b| knot[a].h.total_cmp(&knot[b].h))
                    .unwrap_or(0);
                if big != 0 {
                    let (h0, l0) = (knot[0].h, knot[0].len);
                    knot[0].h = knot[big].h;
                    knot[0].len = knot[big].len;
                    knot[big].h = h0;
                    knot[big].len = l0;
                }
            }
        }
    }

    //    d) Puddles: flatten a short stretch of road and lay a pool of water on it, away from the
    //       lumps and the start line.
    let mut puddles: Vec<Puddle> = vec![];
    let mut centres: Vec<usize> = vec![];
    let mut tarmac_puddles = 0;
    let mut tries: Vec<usize> = (0..n).collect();
    for k in (1..n).rev() {
        tries.swap(k, rand::gen_range(0, k + 1));
    }
    let gap = |a: usize, b: usize| {
        let g = (a as i32 - b as i32).unsigned_abs() as usize;
        g.min(n - g)
    };
    for i in tries {
        if puddles.len() >= cap(spec::PUDDLES, damp(crate::tuning::count(crate::tuning::gen_puddles()))) {
            break;
        }
        if part[i] == 0 || part[(i + 12) % n] == 0 || part[(i + n - 12) % n] == 0 || by_crossing(i)
        {
            continue;
        }
        // Puddles gather on any unpaved stretch: dirt, mud, sand, snow, slush.
        // On paved stretches only a few clear puddles collect, and never in the pit lane.
        if !(unpaved(i) && unpaved((i + 12) % n) && unpaved((i + n - 12) % n)) {
            let paved = [i, (i + 12) % n, (i + n - 12) % n].iter().all(|&k| {
                parts[part[k]].surface.is_paved() && parts[part[k]].style != Style::Pit
            });
            if !paved || tarmac_puddles >= damp(crate::tuning::count(crate::tuning::gen_puddle_tarmac())) {
                continue;
            }
            // The pool's stretch of road is flattened, so on a climb the slope either side
            // would steepen into a step: tarmac puddles only lie where the road is nearly level.
            let sloped = (-9i32..=9).any(|k| {
                let idx = (i as i32 + k).rem_euclid(n as i32) as usize;
                k != 0 && (h[idx] - h[i]).abs() > 0.12 * STEP * k.unsigned_abs() as f32
            });
            if sloped {
                continue;
            }
        }
        // Puddles may lie among the mounds (they settle into the hollows later), but never
        // start out on top of one.
        if centres.iter().any(|&c| gap(i, c) < crate::tuning::count(crate::tuning::gen_puddle_gap())) {
            continue;
        }
        let ry = (rand::gen_range(14.0f32, 20.0) * crate::tuning::puddle_size()).min(hw[i] * 0.5);
        let reach = hw[i] - 12.0 - ry;
        if reach < 0.0 {
            continue;
        }
        let off = rand::gen_range(-reach, reach);
        if lumps.iter().map(|l| l.height_at(pos[i] + nrm[i] * off)).sum::<f32>() > 0.3 {
            continue;
        }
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
        // What the pool holds depends on the ground it lies on.
        let roll = rand::gen_range(0, 10);
        let kind = match parts[part[i]].surface {
            Surface::Mud => Liquid::Mud,
            Surface::Dirt => {
                if roll < 4 {
                    Liquid::Clear
                } else {
                    Liquid::Dirty
                }
            }
            Surface::Slush => Liquid::Dirty,
            Surface::SnowDirt => {
                if roll < 5 {
                    Liquid::Ice
                } else {
                    Liquid::Dirty
                }
            }
            Surface::Snow => {
                if roll < 7 {
                    Liquid::Ice
                } else {
                    Liquid::Clear
                }
            }
            // Rain on tarmac: puddles freeze on a snowy map.
            s if s.is_paved() && look == 3 && roll < 7 => Liquid::Ice,
            _ => Liquid::Clear, // sand, tarmac
        };
        puddles.push(Puddle {
            c: pos[i] + nrm[i] * off,
            dir: tangent,
            rx: rand::gen_range(24.0, 34.0) * crate::tuning::puddle_size(),
            ry,
            z: zc + 0.9,
            hump: 0.0,
            waves: 0.0,
            firm: 0.0,
            kind,
            // Most puddles are just a film (no real depth); only a few are deep, and not very.
            depth: ((if !crate::tuning::chance(crate::tuning::gen_puddle_deep()) {
                rand::gen_range(0.0f32, 0.08)
            } else {
                0.15 + 0.6 * rand::gen_range(0.0f32, 1.0).powi(2)
            }) * crate::tuning::puddle_depth())
            .min(1.0),
        });
        if parts[part[i]].surface.is_paved() {
            tarmac_puddles += 1;
        }
        centres.push(i);
    }
    // Ice is a kind of puddle. Leaving the count unset keeps whatever the surface rolled; a count
    // freezes that many pools and thaws the rest.
    if let Some(want) = spec.feature(spec::ICE) {
        let mut kept = 0;
        for u in puddles.iter_mut() {
            if u.kind != Liquid::Ice {
                continue;
            }
            if kept < want {
                kept += 1;
            } else {
                u.kind = Liquid::Clear;
            }
        }
        for u in puddles.iter_mut() {
            if kept >= want {
                break;
            }
            if u.kind != Liquid::Ice {
                u.kind = Liquid::Ice;
                kept += 1;
            }
        }
    }

    //    e) Mud: wide, ragged patches of thick mud on dirt and mud stretches, clear of the lumps
    //       and puddles.
    let mut mud: Vec<Puddle> = vec![];
    let mut tries: Vec<usize> = (0..n).collect();
    for k in (1..n).rev() {
        tries.swap(k, rand::gen_range(0, k + 1));
    }
    for i in tries {
        if mud.len() >= cap(spec::MUD, damp(crate::tuning::count(crate::tuning::gen_mud()))) {
            break;
        }
        if part[i] == 0 || part[(i + 14) % n] == 0 || part[(i + n - 14) % n] == 0 || by_crossing(i)
        {
            continue;
        }
        if !(loose(i) && loose((i + 14) % n) && loose((i + n - 14) % n)) {
            continue;
        }
        if starts.iter().any(|&s| gap(i, s) < crate::tuning::count(crate::tuning::gen_mud_lump_gap()))
            || centres.iter().any(|&c| gap(i, c) < 24)
            || mud.iter().any(|m| m.c.distance(pos[i]) < crate::tuning::gen_mud_gap())
        {
            continue;
        }
        let patch = mud_patch(pos[i], nrm[i], hw[i], h[i]);
        // Often a mound just before the patch (in the direction of travel): cars can take its
        // ramp and leap the mud, or skip it and drive into the mud.
        if crate::tuning::chance(crate::tuning::gen_mud_mound_chance()) {
            let r = rand::gen_range(0.2f32, 1.0);
            let height = crate::tuning::mound_h_max() * (0.2 + 0.8 * r);
            let edge = crate::tuning::between(
                crate::tuning::gen_mud_mound_gap_min(),
                crate::tuning::gen_mud_mound_gap_max(),
            );
            // About 1 px per sample, so pixels back along the road are samples back.
            let back = (patch.rx + edge).round() as usize;
            let k = (i + n - back % n) % n;
            let off_hint = rand::gen_range(-1.0f32, 1.0);
            let w = lump_half_width(hw[k]);
            let reach = (hw[k] - 4.0 - w).max(0.0);
            if part[k] != 0
                && straight_run(k, 3)
                && starts.iter().all(|&s| gap(k, s) >= chain_gap)
                && centres.iter().all(|&c| gap(k, c) >= 12)
            {
                starts.push(k);
                lumps.push(Lump {
                    c: pos[k] + nrm[k] * (off_hint * reach).clamp(-reach, reach),
                    dir: dir(k),
                    len: height / rand::gen_range(0.28f32, 0.34),
                    hw: w,
                    h: height,
                });
            }
        }
        mud.push(patch);
    }

    //    e2) Small mounds: low bumps scattered about on every dirt or mud straight, so the road
    //        is rough everywhere and not just where a chain of big ones sits.
    {
        let want = crate::tuning::count(crate::tuning::gen_small_mounds());
        let tallest = crate::tuning::gen_small_mound_h();
        let mut placed = 0;
        for _ in 0..want * 12 {
            if placed >= want {
                break;
            }
            let k = rand::gen_range(0, n);
            if part[k] == 0
                || !straight_run(k, 3)
                || lumps.iter().any(|l| l.c.distance(pos[k]) < 30.0)
                || centres.iter().any(|&c| gap(k, c) < 14)
                || mud.iter().any(|m| m.c.distance(pos[k]) < m.rx.max(m.ry) + 24.0)
            {
                continue;
            }
            let height = tallest * rand::gen_range(0.33f32, 1.0);
            let w = lump_half_width(hw[k]).max(20.0).min((hw[k] - 4.0).max(1.0));
            let reach = (hw[k] - 4.0 - w).max(0.0);
            let off_hint = rand::gen_range(-1.0f32, 1.0);
            lumps.push(Lump {
                c: pos[k] + nrm[k] * (off_hint * reach).clamp(-reach, reach),
                dir: dir(k),
                len: height / rand::gen_range(0.28f32, 0.34),
                hw: w,
                h: height,
            });
            placed += 1;
        }
    }

    //    f) The jump at a crossing: ramps up to the trench either side, and the trench floor
    //       level with the road below. Added last so nothing above flattens it.
    let mut lift = vec![0.0f32; n];
    let mut gap = vec![false; n];
    let mut no_wall = vec![false; n];
    let mut span = vec![0.0f32; n];
    if let (Some(x), Some((_, ib))) = (cross, hubs) {
        let floor = h[ib];
        for &i in &over {
            let ax = (pos[i].x - x.x).abs();
            match kind {
                // A flat crossing: no barriers where the two roads run into each other.
                Cross::Flat => no_wall[i] = ax < ROAD_HALF + BARRIER + 4.0,
                Cross::Jump if ax < gap_half(jump_half) => {
                    gap[i] = true;
                    no_wall[i] = true;
                    h[i] = floor;
                }
                Cross::Jump => {
                    let u = 1.0 - (ax - gap_half(jump_half)) / ramp_len(jump_half);
                    // Eased in at the foot (no kink where it leaves the road), then climbing
                    // steadily to the lip.
                    let u = u.clamp(0.0, 1.0);
                    lift[i] = jump_h(jump_half) * u * u * (1.5 - 0.5 * u);
                    h[i] += lift[i];
                }
                Cross::Bridge if ax < bridge_span() => {
                    // The deck: level, with barriers, over the other road.
                    lift[i] = bridge_h();
                    span[i] = bridge_h();
                    h[i] = floor + bridge_h();
                }
                Cross::Bridge => {
                    let u = (1.0 - (ax - bridge_span()) / bridge_ramp()).clamp(0.0, 1.0);
                    // One smooth curve from the road's own height to the deck: level (and with no
                    // change in curvature) at both ends, and the road's own bumps and slopes fade
                    // out as it climbs, so the approach has no lumps or kinks.
                    lift[i] = (floor + bridge_h() - h[i]) * smoother(u);
                    h[i] += lift[i];
                }
            }
        }
        // The road below has no barriers where the ramps cross it (a bridge keeps them).
        if kind != Cross::Bridge {
            for &i in &under {
                let edge = if kind == Cross::Jump { jump_half } else { ROAD_HALF };
                no_wall[i] = (pos[i].y - x.y).abs() < edge + BARRIER + 4.0;
            }
        }
    }

    //    f1) Rolling stretches: the whole road runs over a row of rounded mounds, so the entire
    //        width rises and falls with the landscape. Horizontal straights on loose surfaces
    //        only, clear of crossings, puddles, mud and lumps; eased in and out at the ends.
    let mut rolling = vec![false; n];
    {
        let margin = crate::tuning::count(crate::tuning::gen_roll_margin());
        let straight = crate::tuning::on(crate::tuning::gen_rule_roll_straight());
        let on_tarmac = crate::tuning::on(crate::tuning::gen_rule_roll_tarmac());
        // With the rule off the clearance is hugely negative, so nothing is ever "too close".
        let clear = if crate::tuning::on(crate::tuning::gen_rule_roll_clear()) {
            crate::tuning::gen_clearance()
        } else {
            f32::MIN / 4.0
        };
        let mut sites = 0;
        for _ in 0..if all_tar && !on_tarmac {
            0
        } else {
            1500usize.max(cap(spec::ROLLING, crate::tuning::count(crate::tuning::gen_rolling())).saturating_mul(500))
        } {
            if sites >= cap(spec::ROLLING, crate::tuning::count(crate::tuning::gen_rolling())) {
                break;
            }
            let i = rand::gen_range(0, n);
            let d0 = dir(i);
            if straight && d0.x.abs() < 0.995 {
                continue;
            }
            let dirt = matches!(parts[part[i]].surface, Surface::Dirt | Surface::SnowDirt);
            if !dirt && crate::tuning::chance(crate::tuning::gen_roll_skip()) {
                continue;
            }
            let mounds = crate::tuning::draw(crate::tuning::gen_roll_mounds_min(), crate::tuning::gen_roll_mounds_max()).max(1);
            let wave = ((crate::tuning::draw(crate::tuning::gen_roll_wave_min(), crate::tuning::gen_roll_wave_max()) as f32 * crate::tuning::rolling_length())
                .round() as usize)
                .max(4); // samples per mound (112..200 px)
            let amp = crate::tuning::between(crate::tuning::gen_roll_amp_min(), crate::tuning::gen_roll_amp_max())
                * if dirt { crate::tuning::gen_roll_dirt_scale() / 100.0 } else { 1.0 }
                * crate::tuning::rolling_height();
            // Tarmac only rolls gently: a mound's steepest bit stays a mild slope (for a wave of
            // `wave` samples it is `amp * PI / (wave * STEP)`), so tar never gets a sudden step.
            let amp = if parts[part[i]].surface.is_paved() {
                amp.min(0.25 * wave as f32 * STEP / std::f32::consts::PI)
            } else {
                amp
            };
            let len = mounds * wave;
            let ok = (0..=len + 2 * margin).all(|j| {
                let k = (i + n + j - margin) % n;
                part[k] != 0
                    && (on_tarmac || unpaved(k))
                    && !rolling[k]
                    // (on tarmac only where the road is nearly level, so the mounds do not
                    // stack on its own climb)
                    && (unpaved(k) || (h[(k + 1) % n] - h[k]).abs() < 0.1 * STEP)
                    && !by_crossing(k)
                    && !gap[k]
                    && lift[k] == 0.0
                    && span[k] == 0.0
                    && !no_wall[k]
                    && parts[part[k]].style != Style::Pit
                    && (!straight || dir(k).dot(d0) > 0.995)
                    && puddles
                        .iter()
                        .chain(mud.iter())
                        .all(|u| pos[k].distance(u.c) > u.rx.max(u.ry) + clear)
                    && lumps
                        .iter()
                        .all(|l| pos[k].distance(l.c) > l.len + l.hw + clear)
            });
            if !ok {
                continue;
            }
            sites += 1;
            for j in 0..=len {
                let k = (i + j) % n;
                let t = j as f32 / len as f32;
                // A window fades the waves in and out; each mound is 0 at its feet.
                let window = (std::f32::consts::PI * t).sin().powi(2);
                let mound = 0.5 - 0.5 * (std::f32::consts::TAU * mounds as f32 * t).cos();
                h[k] += amp * window * mound;
            }
            // Keep a margin so other features do not butt up against the ends.
            for j in 0..=len + 2 * margin {
                rolling[(i + n + j - margin) % n] = true;
            }
        }
    }

    //    f2) Road ramps: a stretch of the road itself climbs in a long rise and drops away
    //        abruptly, on any straight that runs across the screen (any surface). Fast cars
    //        leave the ground at the lip. Kept clear of crossings, puddles, mud and lumps.
    let mut crest = vec![false; n];
    {
        let margin = crate::tuning::count(crate::tuning::gen_ramp_runway());
        let min_gap = crate::tuning::count(crate::tuning::gen_ramp_gap());
        let horizontal = crate::tuning::on(crate::tuning::gen_rule_ramps_horizontal());
        let on_tarmac = crate::tuning::on(crate::tuning::gen_rule_ramps_tarmac());
        // With the rule off the clearance is hugely negative, so nothing is ever "too close".
        let clear = if crate::tuning::on(crate::tuning::gen_rule_ramps_clear()) {
            crate::tuning::gen_clearance()
        } else {
            f32::MIN / 4.0
        };
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        // Road within this many samples of a rolling stretch is off limits to ramps (0: none).
        let keep = crate::tuning::count(crate::tuning::gen_ramp_roll_gap());
        let near_rolling: Vec<bool> = (0..n)
            .map(|k| keep > 0 && (0..=2 * keep).any(|d| rolling[(k + n + d - keep) % n]))
            .collect();
        let mut sites: Vec<usize> = vec![];
        // Never on a tarmac circuit, and never on a paved stretch of a mixed one.
        for _ in 0..if all_tar && !on_tarmac {
            0
        } else {
            2000usize.max(cap(spec::RAMPS, crate::tuning::count(crate::tuning::gen_ramps())).saturating_mul(285))
        } {
            if sites.len() >= cap(spec::RAMPS, crate::tuning::count(crate::tuning::gen_ramps())) {
                break;
            }
            let i = rand::gen_range(0, n);
            let d0 = dir(i);
            // Horizontal straights only (running across the screen, so seen from the side).
            if (horizontal && d0.x.abs() < 0.995) || sites.iter().any(|&s| sample_gap(i, s) < min_gap) {
                continue;
            }
            // Small kickers to big ones: the bigger, the longer the climb (96..208 px, 12..40 high).
            // Dirt roads get them most: more of them, and mostly big.
            let dirt = matches!(parts[part[i]].surface, Surface::Dirt | Surface::SnowDirt);
            if !dirt && crate::tuning::chance(crate::tuning::gen_ramp_skip()) {
                continue;
            }
            let size = rand::gen_range(0.0f32, 1.0);
            let (size, scale) = if dirt {
                (size.sqrt(), crate::tuning::gen_ramp_dirt_scale() / 100.0)
            } else {
                (size, 1.0)
            };
            let up = (lerp(crate::tuning::gen_ramp_climb_min(), crate::tuning::gen_ramp_climb_max(), size) * scale).round() as usize;
            let down = (lerp(crate::tuning::gen_ramp_drop_min(), crate::tuning::gen_ramp_drop_max(), size) * scale).round() as usize;
            let hill = lerp(crate::tuning::gen_ramp_height_min(), crate::tuning::gen_ramp_height_max(), size) * scale * crate::tuning::crest_height();
            // A level, rounded-off top between the climb and the drop (64..160 px).
            let top = (lerp(crate::tuning::gen_ramp_top_min(), crate::tuning::gen_ramp_top_max(), size) * scale).round() as usize;
            let ok = (0..=up + top + down + 2 * margin).all(|j| {
                let k = (i + n + j - margin) % n;
                part[k] != 0
                    && (on_tarmac || unpaved(k))
                    // (on tarmac only where the road is nearly level, or the crest would stack
                    // on the road's own climb into a step)
                    && (unpaved(k) || (h[(k + 1) % n] - h[k]).abs() < 0.1 * STEP)
                    && !near_rolling[k]
                    && !by_crossing(k)
                    && !gap[k]
                    && lift[k] == 0.0
                    && span[k] == 0.0
                    && !no_wall[k]
                    && parts[part[k]].style != Style::Pit
                    && dir(k).dot(d0) > 0.995
                    && puddles
                        .iter()
                        .chain(mud.iter())
                        .all(|u| pos[k].distance(u.c) > u.rx.max(u.ry) + clear)
                    && lumps
                        .iter()
                        .all(|l| pos[k].distance(l.c) > l.len + l.hw + clear)
            });
            if !ok {
                continue;
            }
            sites.push(i);
            for j in 0..=up + top + down {
                let k = (i + j) % n;
                // Rounded all over: eased in at the foot and over a domed crest, then a
                // shorter, still smooth drop.
                let rise = if j <= up {
                    let u = j as f32 / up as f32;
                    u * u * (3.0 - 2.0 * u)
                } else if j <= up + top {
                    1.0
                } else {
                    let d = (j - up - top) as f32 / down as f32;
                    1.0 - d * d * (3.0 - 2.0 * d)
                };
                h[k] += hill * rise;
                crest[k] = j <= up;
            }
        }
    }

    //    f3) Fluids settle: water and mud run downhill. Once every height feature is in, each
    //        puddle and mud patch slides along the road to the lowest ground within reach, so
    //        liquid collects at the bottom of dips, hollows and the valleys between mounds. A
    //        puddle also levels the road round it; mud keeps its carved bowl.
    if crate::tuning::on(crate::tuning::gen_rule_fluid_settle()) {
        let reach = crate::tuning::count(crate::tuning::gen_fluid_reach());
        let sink_ok = |k: usize| {
            part[k] != 0
                && unpaved(k)
                && !by_crossing(k)
                && !gap[k]
                && lift[k] == 0.0
                && span[k] == 0.0
                && !no_wall[k]
                && parts[part[k]].style != Style::Pit
        };
        for is_mud in [false, true] {
            let count = if is_mud { mud.len() } else { puddles.len() };
            for f in 0..count {
                let (c, z0) = {
                    let u = if is_mud { &mud[f] } else { &puddles[f] };
                    (u.c, u.z)
                };
                let kc = (0..n)
                    .min_by(|&a, &b| pos[a].distance_squared(c).total_cmp(&pos[b].distance_squared(c)))
                    .unwrap_or(0);
                if pos[kc].distance(c) > hw[kc] + 8.0 {
                    continue;
                }
                // Roll downhill, a sample at a time, until the ground stops falling. Heaps of
                // earth count: a puddle ends up in the hollow at the foot of a mound.
                let off0 = (c - pos[kc]).dot(nrm[kc]);
                let ground = |k: usize| {
                    h[k] + if is_mud {
                        0.0
                    } else {
                        let p = pos[k] + nrm[k] * off0;
                        lumps.iter().map(|l| l.height_at(p)).sum::<f32>()
                    }
                };
                let mut k = kc;
                for _ in 0..reach {
                    let (a, b) = ((k + n - 1) % n, (k + 1) % n);
                    let next = if ground(a) < ground(b) { a } else { b };
                    if ground(next) >= ground(k) - 0.05 || !sink_ok(next) {
                        break;
                    }
                    k = next;
                }
                if k == kc {
                    continue;
                }
                let off = (c - pos[kc]).dot(nrm[kc]);
                let new_c = pos[k] + nrm[k] * off;
                // Never settle on top of another pool or patch.
                let me = if is_mud { puddles.len() + f } else { f };
                let r = {
                    let u = if is_mud { &mud[f] } else { &puddles[f] };
                    u.rx.max(u.ry)
                };
                let crowded = puddles.iter().chain(mud.iter()).enumerate().any(|(g, v)| {
                    g != me && v.c.distance(new_c) < r + v.rx.max(v.ry)
                });
                if crowded {
                    continue;
                }
                let dz = z0 - h[kc];
                if !is_mud {
                    let zc = h[k];
                    for s in -9i32..=9 {
                        let idx = (k as i32 + s).rem_euclid(n as i32) as usize;
                        let w = if s.abs() <= 4 { 1.0 } else { 1.0 - (s.abs() - 4) as f32 / 5.0 };
                        h[idx] += (zc - h[idx]) * w;
                    }
                }
                let u = if is_mud { &mut mud[f] } else { &mut puddles[f] };
                u.c = new_c;
                u.dir = vec2(nrm[k].y, -nrm[k].x);
                u.z = h[k] + dz;
                if !is_mud {
                    // Water lies on top of any earth still heaped at the spot it settled in.
                    u.z += lumps.iter().map(|l| l.height_at(new_c)).sum::<f32>();
                }
            }
        }
    }

    //    g) Pit straights: open the barrier on the pit side.
    let mut pit_side = vec![0.0f32; n];
    let mut pit_out = vec![0.0f32; n];
    let mut pit_wall = vec![false; n];
    for i in 0..n {
        let p = &parts[part[i]];
        if p.style == Style::Pit {
            let (a, len) = (local[i], p.length());
            let ends = a.min(len - a).max(0.0);
            pit_side[i] = p.pit_side;
            pit_out[i] = 40.0 + (PIT_LANE_OUT - 40.0) * ease((ends / PIT_FUNNEL).clamp(0.0, 1.0));
            pit_wall[i] = ends >= PIT_FUNNEL;
        }
    }

    //    h) Stones: sizes follow a steep curve, so small pebbles are everywhere and the big ones
    //       rare. They keep off tarmac, the start, pits, jumps, puddles, mud and heaps of earth.
    let mut stones: Vec<Stone> = vec![];
    let mut big = 0;
    // More tries when more stones are asked for (1200 tries is plenty for the usual 80).
    for k in 0..1200usize.max(cap(spec::STONES, crate::tuning::count(crate::tuning::gen_stones())).saturating_mul(15)) {
        if stones.len() >= cap(spec::STONES, crate::tuning::count(crate::tuning::gen_stones())) {
            break;
        }
        let i = rand::gen_range(0, n);
        if part[i] == 0
            || by_crossing(i)
            || gap[i]
            || lift[i] > 0.0
            || crest[i]
            || rolling[i]
            || span[i] > 0.0
            || parts[part[i]].style == Style::Pit
            || all_tar
        {
            continue;
        }
        // Most stones lie on dirt; sand, mud and snow get fewer, tarmac the fewest.
        let liking = match parts[part[i]].surface {
            Surface::Dirt | Surface::SnowDirt => 1.0,
            s if s.is_paved() => 0.08,
            _ => 0.35,
        };
        if rand::gen_range(0.0f32, 1.0) > liking {
            continue;
        }
        let unit = 1.6 + 7.4 * rand::gen_range(0.0f32, 1.0).powi(5);
        let r = unit * crate::tuning::stone_size();
        if unit > 6.0 && big >= 5 {
            continue;
        }
        let reach = hw[i] - r - 3.0;
        if reach <= 0.0 {
            continue;
        }
        let c = pos[i] + nrm[i] * rand::gen_range(-reach, reach);
        let clear = puddles
            .iter()
            .chain(mud.iter())
            .all(|u| c.distance(u.c) > u.rx.max(u.ry) + r + 2.0)
            && lumps.iter().all(|l| c.distance(l.c) > l.len + l.hw + r)
            && stones.iter().all(|s| c.distance(s.c) > s.r + r + 1.0);
        if !clear {
            continue;
        }
        big += (unit > 6.0) as usize;
        stones.push(Stone {
            c,
            r,
            seed: k,
            cap: f32::INFINITY,
        });
    }
    // Deep pools hide a few stones on their bed: small ones, flattened so they stay below the
    // surface (the liquid is drawn over them). Shallow films and mud get none.
    if !all_tar {
        for (pi, u) in puddles.iter().enumerate() {
            if u.kind == Liquid::Ice || u.kind == Liquid::Mud || u.depth < 0.15 {
                continue;
            }
            for t in 0..4usize {
                // The odd really big rock (first try only) pokes out a bit; small ones stay under.
                let big = t == 0 && rand::gen_range(0, 10) < 4;
                let r = if big {
                    rand::gen_range(4.0f32, 5.5)
                } else {
                    rand::gen_range(1.2f32, 2.4)
                };
                let (a, b) = if big {
                    (rand::gen_range(-0.2f32, 0.2), rand::gen_range(-0.2f32, 0.2))
                } else {
                    (rand::gen_range(-0.5f32, 0.5), rand::gen_range(-0.5f32, 0.5))
                };
                let side = vec2(-u.dir.y, u.dir.x);
                let c = u.c + u.dir * (a * u.rx) + side * (b * u.ry);
                let d2 = Road::puddle_d2(u, c);
                let others = puddles
                    .iter()
                    .enumerate()
                    .all(|(j, v)| j == pi || c.distance(v.c) > v.rx.max(v.ry) + r + 2.0);
                let rim = (u.rx.min(u.ry) * 0.5).max(r);
                if d2 > 0.3
                    || !others
                    || c.distance(u.c) + r > rim + u.rx.min(u.ry) * 0.2
                    || stones.iter().any(|s| c.distance(s.c) < s.r + r + 1.0)
                {
                    continue;
                }
                // Surface here is 0.9 above the road plus the pool's swell; stay a little under.
                let surface = 0.9 + u.kind.lift() * u.depth * shoal(d2);
                let cap = if big { surface + 1.5 } else { surface - 0.4 };
                if cap < 0.3 {
                    continue;
                }
                stones.push(Stone {
                    c,
                    r,
                    seed: 1000 + pi * 8 + t,
                    cap,
                });
            }
        }
    }

    //    i) Berms along the outside of most bends, on any surface: earth, snow or grit thrown
    //       wide by sliding cars. The sharper the bend, the likelier it has one. Decided once per
    //       bend from its index (not the RNG, so the rest of the map is unchanged). Other things
    //       on the road (mounds, stones, road ramps, rolling stretches) share the space and ride
    //       up over the bank; only a pit lane, jump or bridge keeps it away. Liquids are cleared
    //       off it afterwards (`Road::clear_liquid_off_berms`).
    let berm_cap = spec.feature(spec::BERMS);
    let mut berm_n = 0;
    let berm: Vec<f32> = {
        // Road a berm may lie on. Any surface: on tarmac it is a banked lip of grit and rubber
        // swept wide by the cars, on snow and ice a snowbank.
        let fits = |i: usize| {
            part[i] != 0
                && !by_crossing(i)
                && pit_side[i] == 0.0
                && !gap[i]
                && lift[i] == 0.0
                && span[i] == 0.0
        };
        let ok = |i: usize| bendy(i) && fits(i);
        let gentle = crate::tuning::gen_berm_chance() / 100.0;
        let tight = crate::tuning::gen_berm_sharp_chance() / 100.0;
        let mut side = vec![0.0f32; n];
        // The chosen bends: first sample, length and which side the berm goes.
        let mut runs: Vec<(usize, usize, f32)> = vec![];
        let first = (0..n).find(|&i| !ok(i)).unwrap_or(0);
        let mut i = 0;
        while i < n {
            let k = (first + i) % n;
            if ok(k) {
                let mut len = 0;
                while i + len < n && ok((first + i + len) % n) {
                    len += 1;
                }
                let run = |m: usize| (first + i + m) % n;
                // How sharp the bend is at its tightest: 0 a gentle sweep, 1 a tight corner.
                let peak = (0..len).map(|m| turn[run(m)].abs()).fold(0.0f32, f32::max);
                let sharp = ((peak - BERM_GENTLE) / (BERM_SHARP - BERM_GENTLE)).clamp(0.0, 1.0);
                if hash01(k, 6161) < gentle + (tight - gentle) * sharp
                    && berm_cap.is_none_or(|c| berm_n < c)
                {
                    // The bend in pieces: broken where it swings the other way (an S-bend's outside changes sides).
                    let mut placed = false;
                    let mut m = 0;
                    while m < len {
                        // The outside of the bend is away from the inside the turn points to.
                        let out = -turn[run(m)].signum();
                        let mut piece = 0;
                        while m + piece < len && -turn[run(m + piece)].signum() == out {
                            piece += 1;
                        }
                        // Long enough to slide into (less is a mere stub).
                        if piece >= BERM_MIN_SAMPLES {
                            for q in 0..piece {
                                side[run(m + q)] = out;
                            }
                            runs.push((run(m), piece, out));
                            placed = true;
                        }
                        m += piece.max(1);
                    }
                    berm_n += usize::from(placed);
                }
                i += len;
            } else {
                i += 1;
            }
        }
        // On the way out of a corner, where cars drift wide, the bank carries on at full height
        // for `berm_exit` pixels before its end begins to fade.
        let extra = (crate::tuning::berm_exit() / STEP).round() as usize;
        // Each end fades out over `berm_fade` pixels, height (and with it width) together. The
        // fade runs on past the bend, so a long one makes a longer berm; where there is no room
        // out there, the rest of it is taken from the bend itself.
        let want = ((crate::tuning::berm_fade() / STEP).round() as usize).max(2);
        for &(start, len, out) in &runs {
            // Both ends: the bend's end sample, and the step along the road that leads away.
            for (mut end, away) in [(start, n - 1), ((start + len - 1) % n, 1)] {
                let mut len = len;
                if away == 1 {
                    // (not on into a bend the other way, where this side is the inside)
                    for _ in 0..extra {
                        let s = (end + 1) % n;
                        let swings_back = bendy(s) && -turn[s].signum() != out;
                        if side[s] != 0.0 || !fits(s) || swings_back {
                            break;
                        }
                        side[s] = out;
                        end = s;
                        len += 1;
                    }
                }
                let at = |m: usize| (end + away * m) % n;
                let mut room = 0;
                while room < want {
                    let s = at(room + 1);
                    if side[s] != 0.0 || !fits(s) {
                        break;
                    }
                    room += 1;
                }
                let inward = (want - room).min(len / 2);
                let total = room + inward;
                // `j` counts in from the outer tip.
                for j in 0..total {
                    let s = if j < room {
                        at(room - j)
                    } else {
                        (end + (n - away) * (j - room)) % n
                    };
                    side[s] = out * ease((j + 1) as f32 / (total + 1) as f32);
                }
            }
        }
        side
    };

    let surface = part.iter().map(|&p| parts[p].surface).collect();
    let cross_near = cross.map_or(vec![], |x| {
        (0..n).filter(|&i| pos[i].distance(x) < 200.0).collect()
    });
    // Report what the road ended up with (see `spec::last_features`).
    let runs = |v: &[bool]| (0..n).filter(|&i| v[i] && !v[(i + n - 1) % n]).count();
    for (f, n) in [
        chains.len(),
        fields.iter().filter(|&&f| f).count(),
        puddles.len(),
        mud.len(),
        runs(&rolling),
        runs(&crest),
        stones.len(),
    ]
    .into_iter()
    .enumerate()
    {
        spec::note_feature(f, n);
    }
    spec::note_feature(spec::BUMPS, saw_bump as usize);
    spec::note_feature(spec::KERBS, kerb_n);
    spec::note_feature(spec::RUNOFFS, runoff_n);
    spec::note_feature(spec::BERMS, berm_n);
    spec::note_feature(
        spec::ICE,
        puddles.iter().filter(|u| u.kind == Liquid::Ice).count(),
    );
    let mut road = Road {
        cross,
        cross_near,
        pit_side,
        pit_out,
        pit_wall,
        lift,
        crest,
        rolling,
        gap,
        span,
        bridge: kind == Cross::Bridge && cross.is_some() && hubs.is_some(),
        no_wall,
        open_edge: vec![],
        open: false,
        pos,
        nrm,
        h,
        part,
        local,
        surface,
        buckets,
        hw,
        kerb,
        berm,
        puddles,
        mud,
        lumps,
        stones,
    };
    road.open_edge = super::mesh::cut_corners(&road);
    road.clear_liquid_off_berms();
    spec::note_feature(spec::PUDDLES, road.puddles.len());
    spec::note_feature(spec::MUD, road.mud.len());
    spec::note_feature(
        spec::ICE,
        road.puddles.iter().filter(|u| u.kind == Liquid::Ice).count(),
    );
    road
}

/// One patch of mud on the road centred near `at` (offset a little across it along `nrm`), on a
/// road `hw` wide at height `z`. Shared by the circuit generator and the feature bench so both
/// grow the same patches.
pub(super) fn mud_patch(at: Vec2, nrm: Vec2, hw: f32, z: f32) -> Puddle {
    let ry = (hw * rand::gen_range(0.6f32, 0.95) * crate::tuning::mud_size())
        .max(16.0)
        .min(hw - 4.0);
    let reach = (hw - 3.0 - ry).max(0.0);
    let off = (rand::gen_range(-0.3f32, 0.3) * hw).clamp(-reach, reach);
    let tangent = vec2(nrm.y, -nrm.x);
    // Short along the road: deep mud is a small section, not a long slog.
    let mut rx = rand::gen_range(30.0, 60.0) * crate::tuning::mud_size();
    let hump = rand::gen_range(12.0, 22.0) * crate::tuning::mud_hump();
    let waves = if rand::gen_range(0, 2) == 0 {
        0.0
    } else {
        rand::gen_range(2, 5) as f32
    };
    if waves > 0.0 {
        rx *= 1.2;
    }
    // Most patches are only a shallow film or hard-baked mud: low and flat.
    let firm = if rand::gen_range(0, 10) < 8 {
        rand::gen_range(0.6f32, 1.0)
    } else {
        0.0
    };
    let hump = hump * (1.0 - 0.65 * firm);
    Puddle {
        c: at + nrm * off,
        dir: tangent,
        rx,
        ry,
        z,
        hump,
        waves,
        kind: Liquid::Mud,
        depth: rand::gen_range(0.1f32, 1.0) * (1.0 - firm),
        firm,
    }
}
