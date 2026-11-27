use crate::gfx::{rng as rand, Color, GMesh};
use crate::tuning;
use bevy::math::{vec2, vec3, Vec2, Vec3};

#[cfg(feature = "bench")]
mod bench;
mod layout;
mod mesh;
mod road;
mod scenery;
pub mod spec;
mod terrain;
mod textures;

use layout::*;
use mesh::*;
pub use mesh::{depth_z, draw_poly, draw_poly_shaded};
use road::*;
use terrain::*;
use textures::*;

// The map is a grid of square cells. Each road shape holds a bit of road plus its own barriers
// and covers one or more cells:
//   Straight  - 1 cell, road runs edge to edge
//   Corner    - 1 cell, road bends through a quarter circle
//   Sweeper   - 2x2 cells, wide 90 degree bend
//   Chicane   - 3x2 cells, smooth S-bend that shifts the road sideways
//   Hairpin   - 3x3 cells, wide 180 degree turn
// Shapes are rotated (and mirrored) so a chain of them forms a closed circuit.

/// Size of one piece in pixels, and the grid size. A piece is wider than the road plus both
/// barriers of two neighbouring roads plus `BARRIER_GAP` of free ground between them
/// (2 x (`ROAD_HALF` + `BARRIER`) + `BARRIER_GAP` = 232; rounded up to 240), so roads running side by side never
/// touch. Widen the road and this has to grow with it (checked at compile time below).
pub const PIECE: usize = 240;
pub const COLS: usize = 8;
pub const ROWS: usize = 7;
pub const SCREEN_W: f32 = (COLS * PIECE) as f32;
pub const SCREEN_H: f32 = (ROWS * PIECE) as f32;
/// Size of the window's own coordinate space (screen space after `project`, and the UI layout).
/// Independent of the grid: the whole map is scaled by `ZOOM` to fit it.
pub const UI_W: f32 = 1024.0;
pub const UI_H: f32 = 896.0;

/// Angled view: world y is squashed with perspective (far = narrower), and anything with a
/// height is lifted up the screen.
pub const WALL_H: f32 = 6.0;
const VIEW_CY: f32 = UI_H / 2.0; // screen y of the middle of the map
/// Camera pitch above the horizon: 35 degrees (90 = straight down). Ground distances along y
/// shrink by sin(35) = `GROUND_Y`, and heights lift things up the screen by cos(35) = `LIFT`.
const GROUND_Y: f32 = 0.573_576_4;
const LIFT: f32 = 0.819_152_04;
const VIEW_H: f32 = SCREEN_H * GROUND_Y; // height of the whole map before zooming
const FAR_SCALE: f32 = 1.0; // width of the far edge relative to the near edge (1.0 = no perspective, so cars stay the same size)
/// Scale from world to window pixels: the whole map fits the window width with a margin (the camera sits further away).
/// Fixed (not tied to the grid size) so cars keep their size on screen when the grid grows.
const ZOOM: f32 = 0.8 * UI_W / 1280.0;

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
pub const LAND_VIEW_H: f32 = 2.0
    * (VIEW_CY + VIEW_H * ZOOM * ((SCREEN_H + MARGIN_BOTTOM as f32) / SCREEN_H - 0.5)
        - UI_H / 2.0)
    - 8.0;

/// How hard gravity pulls cars along slopes (px/s^2 per unit of slope).
pub const GRAVITY: f32 = 200.0;

/// World position -> (screen position, scale at that depth). Scale is 1.0 at the near edge.
pub fn project(p: Vec2) -> (Vec2, f32) {
    let t = p.y / SCREEN_H;
    let (a, b) = (FAR_SCALE, 1.0 - FAR_SCALE);
    // Beyond the far edge the view stops narrowing, so the land can fill the top of the window.
    let (scale, depth) = if t < 0.0 {
        (a, a * t / (a + b / 2.0))
    } else {
        (a + b * t, (a * t + b * t * t / 2.0) / (a + b / 2.0))
    };
    let scale = scale * ZOOM;
    (
        vec2(
            512.0 + (p.x - SCREEN_W / 2.0) * scale,
            VIEW_CY + VIEW_H * ZOOM * (depth - 0.5),
        ),
        scale,
    )
}

/// Screen position of a world point `h` units above the ground.
pub fn project3(p: Vec2, h: f32) -> Vec2 {
    let (s, scale) = project(p);
    vec2(s.x, s.y - h * scale * LIFT)
}

/// Road half-width and barrier thickness inside a piece (pixels).
const ROAD_HALF: f32 = 96.0;
const BARRIER: f32 = 12.0;
/// Free ground kept between the barriers of two roads that run side by side, so they never touch.
const BARRIER_GAP: f32 = 16.0;
const _: () = assert!(PIECE as f32 >= 2.0 * (ROAD_HALF + BARRIER) + BARRIER_GAP);
/// Half the width of the lane cars may use (`Track::half_width`): the barrier's face (`ROAD_HALF`)
/// less the car's own half-width, so a car's side meets the wall it is drawn against, and the
/// verge slowdown and the AI's lane see the same edge.
/// How far past the lane cars may cut across the inside of a corner left open (no barrier).
const CORNER_CUT: f32 = 18.0;
const HALF_LANE: f32 = ROAD_HALF - 6.0;

/// Directions are numbered clockwise on screen: 0 = East, 1 = South, 2 = West, 3 = North.
const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// One sample along the road (see `Track::road_samples`).
pub struct RoadSample {
    pub pos: Vec2,
    pub nrm: Vec2,
    pub hw: f32,
    pub surface: Surface,
    /// Sideways offset of the racing line from the road's centre.
    pub line: f32,
}

/// Kinds of road surface. Each has several texture variants and its own handling.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surface {
    Dirt,
    Sand,
    Mud,
    Asphalt,
    /// Snow versions of the four surfaces above, used only on snow maps: packed snow (sand),
    /// snow-dusted dirt, slush (mud) and ice (asphalt). All are slippery.
    Snow,
    SnowDirt,
    Slush,
    Ice,
}

/// What fills a puddle on the road. Decides its look and what it does to a car driving through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Liquid {
    /// Clean rain water: splashes and washes the car.
    Clear,
    /// Murky brown water on dirt or slush: splashes and stains the car a little.
    Dirty,
    /// A pool of liquid mud: thick, dark and cakes the car.
    Mud,
    /// A frozen puddle: a hard, glassy sheet with no splash.
    Ice,
}

impl Liquid {
    /// How high (px) the surface of this liquid stands above the road in the middle of the
    /// deepest pool, so a car wading through is partly under it.
    pub fn lift(self) -> f32 {
        match self {
            Liquid::Clear => 3.0,
            Liquid::Dirty => 3.5,
            Liquid::Mud => 4.5,
            Liquid::Ice => 0.0,
        }
    }

    /// How see-through a deep pool of this liquid is, 0 (clear glass) .. 1 (fully opaque): thin
    /// clean water shows everything under it, thick mud hides it completely.
    pub fn opacity(self) -> f32 {
        match self {
            Liquid::Clear => 0.5,
            Liquid::Dirty => 0.88,
            Liquid::Mud => 1.0,
            Liquid::Ice => 0.92,
        }
    }
}

/// The depth profile of a pool towards its rim: 1 over most of the pool, easing to 0 where it
/// meets the solid road. `d2` is the squared distance from the centre in units of the radii.
pub fn shoal(d2: f32) -> f32 {
    let band = crate::tuning::puddle_shoal_band();
    let t = ((1.0 - d2) / band).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A puddle's shape, for effects drawn over it.
#[derive(Clone, Copy, Debug)]
pub struct PuddleView {
    pub c: Vec2,
    pub dir: Vec2,
    pub rx: f32,
    pub ry: f32,
    pub z: f32,
    pub depth: f32,
    /// How far the middle of the surface stands above `z`.
    pub lift: f32,
}

/// Surfaces soft enough to wear wheel ruts.
pub(super) fn is_rutted(s: Surface) -> bool {
    matches!(
        s,
        Surface::Dirt | Surface::Mud | Surface::SnowDirt | Surface::Slush
    )
}

impl Surface {
    pub const ALL: [Surface; 8] = [
        Surface::Dirt,
        Surface::Sand,
        Surface::Mud,
        Surface::Asphalt,
        Surface::Snow,
        Surface::SnowDirt,
        Surface::Slush,
        Surface::Ice,
    ];

    /// Short name for the tuner and other pickers.
    #[cfg_attr(not(feature = "bench"), allow(dead_code))]
    pub fn label(self) -> &'static str {
        match self {
            Surface::Dirt => "Dirt",
            Surface::Sand => "Sand",
            Surface::Mud => "Mud",
            Surface::Asphalt => "Asphalt",
            Surface::Snow => "Snow",
            Surface::SnowDirt => "Snowy dirt",
            Surface::Slush => "Slush",
            Surface::Ice => "Ice",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    /// (top speed, acceleration, steering grip) multipliers
    pub fn handling(self) -> (f32, f32, f32) {
        match self {
            Surface::Dirt => (1.12, 1.1, 1.0), // loose, but tar is still quicker
            Surface::Sand => (0.88, 0.86, 0.88), // firm-ish sand: slows the car a little
            Surface::Mud => (0.78, 0.8, 0.9),
            Surface::Asphalt => (1.3, 1.35, 1.2),
            Surface::Snow => (0.95, 0.82, 0.72), // slippery, but the car still answers the wheel
            Surface::SnowDirt => (0.97, 0.92, 0.8),
            Surface::Slush => (0.65, 0.7, 0.7),
            Surface::Ice => (1.15, 0.9, 0.5),
        }
    }

    /// The snow-covered version of a surface (snow surfaces stay as they are).
    pub fn snowy(self) -> Surface {
        match self {
            Surface::Dirt => Surface::SnowDirt,
            Surface::Sand => Surface::Snow,
            Surface::Mud => Surface::Slush,
            Surface::Asphalt => Surface::Ice,
            s => s,
        }
    }

    /// Hard, smooth road (tar or ice) rather than loose ground.
    pub fn is_paved(self) -> bool {
        matches!(self, Surface::Asphalt | Surface::Ice)
    }

    /// How far a turning car skids sideways on this surface (0 = not at all).
    pub fn slide(self) -> f32 {
        match self {
            Surface::Snow => 0.9,
            Surface::SnowDirt => 0.55,
            Surface::Slush => 0.6,
            Surface::Ice => 2.0,
            _ => 0.0,
        }
    }
}

/// Extra decoration a shape paints on top of the plain road.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Plain,
    /// Painted arrows pointing the way round.
    Chevrons,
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
    /// Total length of the part's centre line.
    fn length(&self) -> f32 {
        self.cum.last().copied().unwrap_or(0.0)
    }

    fn new(cells: Vec<(i32, i32)>, line: Vec<Vec2>, plain_straight: bool) -> Self {
        let mut total = 0.0;
        let mut cum = vec![0.0];
        for w in line.windows(2) {
            total += w[0].distance(w[1]);
            cum.push(total);
        }
        Part {
            cells,
            line,
            cum,
            plain_straight,
            surface: Surface::Dirt,
            style: Style::Plain,
            pit_side: 1.0,
        }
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
                best = (
                    d,
                    self.cum[i] + t * ab.length(),
                    if cross >= 0.0 { d } else { -d },
                );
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
    /// The tyre barriers, kept apart because cars batter them (see `batter`).
    pub barrier: GMesh,
    /// See-through water, drawn after everything else.
    pub water: GMesh,
    /// The top-down picture of the land (`map_size`, RGBA).
    pub map: Vec<[u8; 4]>,
    /// Width and height of [`Self::map`] in pixels.
    pub map_size: (u32, u32),
    road: Road,
    /// Theme index, to rebuild the barriers in the same colours.
    theme: usize,
    /// How battered each barrier is at every road sample (`[0]` -normal side, `[1]` +normal).
    wear: [Vec<Wear>; 2],
    /// Set when a hit has changed the barriers and `rebuild_barrier` has yet to redraw them.
    pub barrier_dirty: bool,
    /// Waypoints round the circuit (for the AI and lap counting), starting at the start line.
    pub points: Vec<Vec2>,
    pub half_width: f32,
}

/// The shape of a circuit before anything is painted or meshed: its theme, road shapes, which
/// shape owns each grid cell, and the smoothed road laid over the land.
struct Layout {
    theme: usize,
    parts: Vec<Part>,
    owner: Vec<Vec<Option<usize>>>,
    pit_cells: Vec<Vec<bool>>,
    land: Land,
    road: Road,
    /// How many of each road element the circuit has (see `layout::element_names`).
    counts: Vec<usize>,
}

impl Layout {
    /// How much there is to drive over: the more kinds of road surface, puddles, mud, hills, a
    /// jump or a bridge and the more switches between left and right bends, the higher the score.
    fn variety(&self) -> f32 {
        let r = &self.road;
        let mut kinds: Vec<Surface> = vec![];
        for &s in &r.surface {
            if !kinds.contains(&s) {
                kinds.push(s);
            }
        }
        let mut score = 1.5 * kinds.len().min(4) as f32;
        score += 1.0 * !r.puddles.is_empty() as u32 as f32;
        score += 1.5 * !r.mud.is_empty() as u32 as f32;
        score += 1.0 * !r.lumps.is_empty() as u32 as f32;
        // A rally field (a dense run of mounds) is worth hunting for.
        score += 1.5 * (r.lumps.len() >= 8) as u32 as f32;
        score += if r.gap.iter().any(|&g| g) {
            3.0 // a jump
        } else if r.bridge {
            2.0
        } else if r.cross.is_some() {
            1.0
        } else {
            0.0
        };
        let (lo, hi) =
            r.h.iter()
                .fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        score += ((hi - lo) / 15.0).clamp(0.0, 2.0);
        // Bends: count the turns that change direction, sampled along the whole circuit.
        let step = 12;
        let mut last = 0.0f32;
        let mut flips = 0;
        for i in (0..r.n()).step_by(step) {
            let a = r.pos[i];
            let b = r.pos[(i + step) % r.n()];
            let c = r.pos[(i + 2 * step) % r.n()];
            let turn = (b - a).perp_dot(c - b);
            if turn.abs() > 30.0 {
                if last * turn < 0.0 {
                    flips += 1;
                }
                last = turn;
            }
        }
        score + 0.25 * flips.min(10) as f32
    }

    /// Pick a random theme and loop, cover it with road shapes and lay the road.
    fn random() -> Self {
        /// A candidate loop: its path, the planned shapes and their score.
        type Candidate = (Vec<(i32, i32)>, Vec<Entry>, usize, usize, usize);
        // Debug: MICROTOYS_THEME=0..4 (meadow, racetrack, desert, snow, autumn) forces the theme.
        // The random draw still happens so a fixed MICROTOYS_SEED gives the same loop either way.
        let weights = [
            tuning::gen_theme_meadow(),
            tuning::gen_theme_racetrack(),
            tuning::gen_theme_desert(),
            tuning::gen_theme_snow(),
            tuning::gen_theme_autumn(),
        ];
        let mut pick = rand::gen_range(0.0f32, weights.iter().sum::<f32>().max(0.001));
        let drawn = weights
            .iter()
            .position(|&w| {
                pick -= w;
                pick < 0.0
            })
            .unwrap_or(0);
        // A second theme draw, used only when the request needs loose ground (below). Like every
        // draw up to the loop search it is always made, so a fixed seed gives the same map
        // whatever the settings.
        let alt = rand::gen_range(0.0f32, 1.0);
        let env_theme = std::env::var("MICROTOYS_THEME")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&i| i < spec::THEME_NAMES.len());
        // The map spec (tuner / MICROTOYS_MAP) can pin the theme, the crossing and element counts;
        // its theme wins over MICROTOYS_THEME.
        let spec = spec::get();
        let pinned = spec
            .theme
            .filter(|&i| i < spec::THEME_NAMES.len())
            .or(env_theme);
        let cross_req = crossing_request(&spec);
        let zigzag_req = spec.feature(spec::ZIGZAG).map(|n| n > 0);
        // Jump and flat crossings and zigzag climbs need loose ground, so when one is asked for, a
        // drawn tar circuit makes way for one of the other themes. A pinned theme stays put and
        // the request gives way instead.
        let needs_unpaved =
            matches!(cross_req, Some(Some(Cross::Jump | Cross::Flat))) || zigzag_req == Some(true);
        let ti = match pinned {
            Some(t) => t,
            None if needs_unpaved && THEMES[drawn].paved => {
                let loose: Vec<f32> = weights
                    .iter()
                    .enumerate()
                    .map(|(i, &w)| if THEMES[i].paved { 0.0 } else { w.max(0.0) })
                    .collect();
                let total: f32 = loose.iter().sum();
                if total > 0.0 {
                    let mut p = alt * total;
                    loose
                        .iter()
                        .position(|&w| {
                            p -= w;
                            p < 0.0 && w > 0.0
                        })
                        .unwrap_or(drawn)
                } else {
                    drawn
                }
            }
            None => drawn,
        };
        // A racetrack can lie in any land: it takes that land's colours, scenery and lakes, with
        // only its kerbs and verge nudged to suit.
        let land_pick = rand::gen_range(0, RACETRACKS.len());
        let ti = if ti == 1 { RACETRACKS[land_pick] } else { ti };
        let th = &THEMES[ti];
        // A racetrack has few, long bends; other maps wander more.
        let wiggles = match spec.count(CORNER) {
            // Asking for few corners means few detours: every wiggle adds about two corners to the
            // bare rectangle's four (so 4 corners gives the plainest loop there is).
            Some(c) => {
                let w = (c.saturating_sub(4) / 2) as i32;
                w..w + 1
            }
            None if th.paved => {
                let (a, b) = (tuning::count(tuning::gen_wiggle_paved_min()) as i32, tuning::count(tuning::gen_wiggle_paved_max()) as i32);
                a.min(b)..a.max(b) + 1
            }
            None => {
                let (a, b) = (tuning::count(tuning::gen_wiggle_other_min()) as i32, tuning::count(tuning::gen_wiggle_other_max()) as i32);
                a.min(b)..a.max(b) + 1
            }
        };
        // Try a number of random loops and keep the one that ended up with the most interesting
        // big shapes.
        let mut best: Option<Candidate> = None;
        // Most maps cross over themselves: a jump ramp leaps one stretch over the other.
        // Crossings are fairly rare and never on a paved (tar) circuit. Most are flat (the two
        // roads just cross); only some have a jump ramp.
        // Tar circuits are figure-8s half the time; other maps only rarely.
        let fig8_roll = tuning::chance(if th.paved {
            tuning::gen_fig8_paved()
        } else {
            tuning::gen_fig8_other()
        });
        let roll = rand::gen_range(0.0f32, 100.0);
        // Some maps are a zigzag climb: stacked hairpins up a much steeper slope.
        let zigzag_roll = tuning::chance(tuning::gen_zigzag_chance());
        let jump = tuning::gen_cross_jump();
        // Tar circuits only cross on a bridge (no trench jumps, no flat junctions).
        let drawn_kind = if th.paved {
            Cross::Bridge
        } else if roll < jump {
            Cross::Jump
        } else if roll < jump + tuning::gen_cross_bridge() {
            Cross::Bridge
        } else {
            Cross::Flat
        };
        // Crossing counters (0 or 1), as noted for the tuner below.
        let wanted = [
            (spec::JUMPS, Cross::Jump),
            (spec::BRIDGES, Cross::Bridge),
            (spec::FLATS, Cross::Flat),
        ];
        let (mut figure8, kind) = match cross_req {
            Some(Some(k)) if !th.paved || k == Cross::Bridge => (true, k),
            // A pinned tar circuit can only cross on a bridge: the request gives way.
            Some(Some(_)) => (fig8_roll, drawn_kind),
            Some(None) => (false, drawn_kind),
            // Left to chance, but a counter of 0 rules its kind out.
            None => {
                let ruled_out = wanted
                    .iter()
                    .any(|&(f, k)| k == drawn_kind && spec.feature(f) == Some(0));
                (fig8_roll && !ruled_out, drawn_kind)
            }
        };
        if !tuning::on(tuning::gen_rule_crossings()) {
            figure8 = false;
        }
        let mut zigzag =
            tuning::on(tuning::gen_rule_zigzag()) && !th.paved && zigzag_req.unwrap_or(zigzag_roll);
        // A zigzag climb is built from stacked hairpins, but a crossing keeps its cell and its
        // neighbours plain straights, leaving little room for them. When only one of the two was
        // asked for, the other gives way; when neither was, the crossing stays.
        if figure8 && zigzag {
            let cross_asked = matches!(cross_req, Some(Some(_)));
            let zigzag_asked = zigzag_req == Some(true);
            if zigzag_asked && !cross_asked {
                figure8 = false;
            } else if !zigzag_asked {
                zigzag = false;
            }
        }
        spec::note_feature(spec::ZIGZAG, zigzag as usize);
        // A corner count asks for that many detours, so each one has to really happen.
        let exact = spec.count(CORNER).is_some();
        // The search below draws a varying number of random numbers (more tries when counts are
        // asked for, an early stop on a match), so the rest of the map gets a seed of its own.
        let after_search = rand::gen_range(0i64, i64::MAX) as u64;
        // Asked for particular element counts? Look through many more loops for the closest.
        let tries = if spec.wants_counts() {
            600.max(tuning::count(tuning::gen_tries()))
        } else {
            tuning::count(tuning::gen_tries())
        };
        // The start line needs a plain straight on the bottom row.
        let has_start = |path: &[(i32, i32)], entries: &[Entry]| {
            entries.iter().any(
                |e| matches!(e, Entry::Single(i) if is_straight(path, *i) && path[*i].1 == BOTTOM),
            )
        };
        for _ in 0..tries {
            let path = random_loop(wiggles.clone(), figure8, exact);
            let (entries, score) = plan(&path, th.shapes, zigzag);
            let has_start = has_start(&path, &entries);
            // Fancy shapes count ten each; the rhythm of the lap adds up to about as much again.
            // How much open land the lap leaves counts as well, so laps stop filling the map.
            let rhythm = if has_start && tuning::on(tuning::gen_rule_flow()) {
                layout::flow(&path, &entries) * tuning::gen_flow_weight()
            } else {
                0.0
            };
            let open = if has_start && tuning::on(tuning::gen_rule_open()) {
                layout::openness(&path, &entries) * tuning::gen_open_weight()
            } else {
                0.0
            };
            let score = score * 10 + (rhythm + open).max(0.0) as usize;
            // Every map has the same lap length whatever its theme: the loop whose centre line is
            // closest to the target wins (in steps of half a cell, so the score still decides
            // between loops that are about as long).
            let dev = spec.deviation(&count_elements(&path, &entries));
            let off = if has_start && tuning::on(tuning::gen_rule_min_length()) {
                let len: f32 = entries.iter().map(|e| build_part(&path, e).length()).sum();
                // Within `gen_lap_slack` half-cells of the target every loop counts as the right
                // length, so the shape and openness scores get to choose between more of them.
                (((len - tuning::gen_lap_length() * PIECE as f32).abs() / (PIECE as f32 * 0.5))
                    as usize)
                    .saturating_sub(tuning::count(tuning::gen_lap_slack()))
            } else {
                0
            };
            let better = best.as_ref().is_none_or(|b| {
                (std::cmp::Reverse(dev), std::cmp::Reverse(off), score)
                    > (std::cmp::Reverse(b.3), std::cmp::Reverse(b.4), b.2)
            });
            if has_start && better {
                best = Some((path, entries, score, dev, off));
            }
            // A map that matches the request exactly is good enough (even a short, plain loop,
            // which is what the minimum settings ask for), so stop searching.
            if spec.wants_counts() && best.as_ref().is_some_and(|b| b.3 == 0) {
                break;
            }
        }
        let (path, entries) = match best {
            Some((path, entries, _, _, _)) => (path, entries),
            None => {
                // No loop in the tries left room for the start line. Keep drawing loops the same
                // way, so the crossing, the zigzag and the big shapes stay, and only as a last
                // resort lay a plain loop of single pieces with a straight along the bottom row.
                let planned = (0..FALLBACK_TRIES).find_map(|_| {
                    let path = random_loop(wiggles.clone(), figure8, exact);
                    let (entries, _) = plan(&path, th.shapes, zigzag);
                    has_start(&path, &entries).then_some((path, entries))
                });
                planned.unwrap_or_else(|| {
                    let path = loop {
                        let path = random_loop(wiggles.clone(), figure8, exact);
                        if (0..path.len()).any(|i| is_straight(&path, i) && path[i].1 == BOTTOM) {
                            break path;
                        }
                    };
                    let entries = (0..path.len()).map(Entry::Single).collect();
                    (path, entries)
                })
            }
        };
        rand::srand(after_search);
        let counts = count_elements(&path, &entries);
        let mut parts: Vec<Part> = entries.iter().map(|e| build_part(&path, e)).collect();
        let cross_cell = crossing_cell(&path);
        for (f, k) in wanted {
            let has = figure8 && cross_cell.is_some() && kind == k;
            spec::note_feature(f, has as usize);
        }
        let cross = cross_cell.map(|c| vec2(c.0 as f32 + 0.5, c.1 as f32 + 0.5) * PIECE as f32);
        // Cells that share the crossing's ground: the crossing cell and its four neighbours.
        let by_cross = |c: (i32, i32)| {
            cross_cell.is_some_and(|x| (c.0 - x.0).abs() + (c.1 - x.1).abs() <= 1)
        };

        // The start line goes on a random plain straight along the bottom row of the map (nearest
        // the camera); rotate the loop so it comes first. The start and the piece before it are
        // kept tarmac, so they stay clear of the crossing's dirt where the map allows.
        let m = parts.len();
        let straights: Vec<usize> = (0..m)
            .filter(|&i| parts[i].plain_straight && parts[i].cells.iter().all(|c| c.1 == BOTTOM))
            .collect();
        let clear: Vec<usize> = straights
            .iter()
            .copied()
            .filter(|&i| {
                [i, (i + m - 1) % m]
                    .iter()
                    .all(|&j| !parts[j].cells.iter().any(|&c| by_cross(c)))
            })
            .collect();
        let pool = if clear.is_empty() { &straights } else { &clear };
        let start = pool[rand::gen_range(0, pool.len())];
        parts.rotate_left(start);

        // Surface sections: a few runs of the same surface around the loop.
        let drawn_sections = tuning::draw(tuning::gen_sections_min(), tuning::gen_sections_max());
        // Now and then the whole lap is plain dirt: no sand, mud or tarmac sections.
        let dirt_roll = tuning::chance(tuning::gen_pure_dirt());
        let pure_dirt = !th.paved
            && th.surfaces.contains(&Surface::Dirt)
            && spec.feature(spec::SECTIONS).is_none()
            && dirt_roll;
        let sections = if pure_dirt {
            1
        } else if tuning::on(tuning::gen_rule_sections()) {
            spec.feature(spec::SECTIONS)
                .unwrap_or(drawn_sections)
                .max(1)
        } else {
            1
        };
        spec::note_feature(spec::SECTIONS, sections);
        let mut cur = if pure_dirt { Surface::Dirt } else { th.surfaces[0] };
        // One section means no surface changes at all.
        let cuts: Vec<usize> = if sections <= 1 {
            vec![]
        } else {
            (0..sections)
                .map(|s| s * m / sections + rand::gen_range(0, m / sections / 2 + 1))
                .collect()
        };
        for (i, part) in parts.iter_mut().enumerate() {
            if cuts.contains(&i) {
                let choices: Vec<Surface> =
                    th.surfaces.iter().copied().filter(|&s| s != cur).collect();
                if !choices.is_empty() {
                    cur = choices[rand::gen_range(0, choices.len())];
                }
            }
            part.surface = cur;
        }
        // Sand is brutal, so keep its sections small: one shape at most, then back to what came before.
        for i in 1..m {
            if tuning::on(tuning::gen_rule_sand_limit())
                && parts[i].surface == Surface::Sand && parts[i - 1].surface == Surface::Sand {
                let mut j = i;
                while j > 0 && parts[j].surface == Surface::Sand {
                    j -= 1;
                }
                let back = parts[j].surface;
                parts[i].surface = back;
            }
        }
        // Deep mud is a slog, so it only covers a small share of the lap: the rest turns to dirt.
        let mud_cap = ((m as f32 * tuning::gen_mud_share() / 100.0).ceil() as usize).max(1);
        let mut mud_seen = 0;
        for p in parts.iter_mut().filter(|p| p.surface == Surface::Mud) {
            mud_seen += 1;
            if mud_seen > mud_cap {
                p.surface = Surface::Dirt;
            }
        }
        if th.paved {
            parts.iter_mut().for_each(|p| p.surface = Surface::Asphalt);
        }
        if tuning::on(tuning::gen_rule_paved_start()) {
            parts[0].surface = Surface::Asphalt; // the start piece is paved
            parts[m - 1].surface = Surface::Asphalt;
        }
        // Both roads through a crossing share the ground there, and it is dirt (never tar) unless
        // the circuit is paved, where a bridge keeps both roads tarmac.
        let cross_dirt = !th.paved && tuning::on(tuning::gen_rule_crossing_dirt());
        let at_cross: Vec<usize> = (0..m)
            .filter(|&i| parts[i].cells.len() == 1 && by_cross(parts[i].cells[0]))
            .collect();
        if cross_dirt {
            for &i in &at_cross {
                parts[i].surface = Surface::Dirt;
            }
        }
        // Snow maps: every surface gets its snowy version, and only snow maps have them.
        // Snow lies in patches: stretches that are fully snowy or icy, stretches with only a
        // dusting, and stretches with none.
        if th.snowy && tuning::on(tuning::gen_rule_snow()) {
            let mut level = 0;
            for (k, p) in parts.iter_mut().enumerate() {
                if k == 0 || tuning::chance(tuning::gen_snow_switch()) {
                    let roll = rand::gen_range(0.0f32, 100.0);
                    let clear = tuning::gen_snow_clear();
                    level = if roll < clear {
                        0
                    } else if roll < clear + tuning::gen_snow_dust() {
                        1
                    } else {
                        2
                    };
                }
                p.surface = match level {
                    0 => p.surface,
                    1 => match p.surface {
                        Surface::Asphalt => Surface::Asphalt,
                        Surface::Sand => Surface::SnowDirt,
                        s => s.snowy(),
                    },
                    _ => p.surface.snowy(),
                };
            }
            // The snow pass picks a level per piece, but the two roads share the crossing's
            // ground: give them all the same surface again.
            if cross_dirt {
                if let Some(&first) = at_cross.first() {
                    let s = parts[first].surface;
                    at_cross.iter().for_each(|&i| parts[i].surface = s);
                }
            }
        }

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
        let mut land = Land::new(zigzag);
        let road = build_road(&parts, &mut land, cross, kind, th.look);
        land.add_lakes(th.look, &road);
        spec::note_feature(spec::LAKES, land.lakes.len());
        Layout {
            theme: ti,
            parts,
            owner,
            pit_cells,
            land,
            road,
            counts,
        }
    }
}

/// Loops drawn after a fruitless search before the generator settles for single pieces.
const FALLBACK_TRIES: usize = 200;

/// The crossing a request asks for: `None` leaves it to chance, `Some(None)` asks for no crossing
/// and `Some(Some(kind))` for that kind. One setting decides, the most direct first: the spec's
/// crossing pick (tuner / `MICROTOYS_MAP` `cross=`), then `MICROTOYS_CROSS`, then a crossing
/// counter set to 1. Counters set to 0 only rule a kind out of the random draw.
fn crossing_request(spec: &spec::MapSpec) -> Option<Option<Cross>> {
    match spec.cross {
        spec::CrossPick::Auto => {}
        spec::CrossPick::None => return Some(None),
        spec::CrossPick::Flat => return Some(Some(Cross::Flat)),
        spec::CrossPick::Jump => return Some(Some(Cross::Jump)),
        spec::CrossPick::Bridge => return Some(Some(Cross::Bridge)),
    }
    match std::env::var("MICROTOYS_CROSS").as_deref() {
        Ok("none") => return Some(None),
        Ok("flat") => return Some(Some(Cross::Flat)),
        Ok("jump") => return Some(Some(Cross::Jump)),
        Ok("bridge") => return Some(Some(Cross::Bridge)),
        _ => {}
    }
    [
        (spec::JUMPS, Cross::Jump),
        (spec::BRIDGES, Cross::Bridge),
        (spec::FLATS, Cross::Flat),
    ]
    .into_iter()
    .find(|&(f, _)| spec.feature(f) == Some(1))
    .map(|(_, k)| Some(k))
}

/// The bench window painted in world pixels, with mixed surfaces faded into each other.
#[cfg(feature = "bench")]
fn bench_blend_map(
    road: &Road,
    x0: f32,
    x1: f32,
    surfaces: &[Surface],
) -> (textures::Pixels, u32, u32, Vec2) {
    use crate::bench::{BENCH_LANE_Y, BENCH_MAP_H, BENCH_MAP_PAD};
    let origin = vec2(x0 - BENCH_MAP_PAD, BENCH_LANE_Y - BENCH_MAP_H * 0.5);
    let w = ((x1 - x0) + BENCH_MAP_PAD * 2.0).ceil().max(1.0) as u32;
    let h = BENCH_MAP_H.ceil().max(1.0) as u32;
    let mut pats = Vec::with_capacity(Surface::ALL.len());
    for (i, s) in Surface::ALL.iter().enumerate() {
        crate::gfx::rng::srand(if *s == Surface::Dirt {
            1
        } else {
            10 + i as u64
        });
        pats.push(textures::road_pattern(*s, 0));
    }
    let mut map = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let wx = origin.x + x as f32;
            let wy = origin.y + y as f32;
            // A soft wave so the join is not a straight cut across the road.
            let wave = (wy * 0.17).sin() * 10.0 + (wy * 0.05).sin() * 6.0;
            let (a, b, t) = crate::bench::surface_mix(wx + wave, surfaces);
            let px = wx.rem_euclid(textures::PAT as f32) as usize % textures::PAT;
            let py = wy.rem_euclid(textures::PAT as f32) as usize % textures::PAT;
            let ca = pats[a.index()][py * textures::PAT + px];
            let cb = pats[b.index()][py * textures::PAT + px];
            let mut c = textures::mix_px(ca, cb, t);
            // Mud patches, painted as on a circuit (the bowls take their colour from here).
            let p = vec2(wx + 0.5, wy + 0.5);
            let signed = p.y - BENCH_LANE_Y;
            if signed.abs() < ROAD_HALF + 2.0 {
                let noise = textures::hash01(x as usize / 2, y as usize / 2);
                c = textures::paint_mud(road, p, signed, ROAD_HALF, noise, c);
            }
            map.push(c);
        }
    }
    (map, w, h, origin)
}

/// A line about a theme for the map generator tuner's cards: the road surfaces and bend shapes it
/// uses.
#[cfg(feature = "bench")]
pub fn theme_blurb(theme: usize) -> String {
    let th = &THEMES[theme.min(THEMES.len() - 1)];
    let surfaces: Vec<String> = if th.snowy {
        vec!["snow".into()]
    } else {
        th.surfaces
            .iter()
            .map(|s| format!("{s:?}").to_lowercase())
            .collect()
    };
    format!("Roads: {}. Bends: {}.", surfaces.join(", "), th.shapes.join(", "))
}

/// What one sampled layout looked like (the map generator tuner averages these).
#[cfg(feature = "bench")]
pub struct MapSample {
    pub theme: usize,
    /// Road shapes in the loop.
    pub parts: usize,
    /// Count of each road element (see `element_names`).
    pub counts: Vec<usize>,
    /// Count of each of `spec::FEATURES` noted while the layout was built. Only the features the
    /// layout stage decides (road, crossings, hills, hollows, lakes) are fresh; scenery is not.
    pub features: Vec<usize>,
}

/// Generates `n` layouts (no meshes, no scenery) from seeds derived from `seed`.
#[cfg(feature = "bench")]
pub fn sample_layouts(n: usize, seed: u64) -> Vec<MapSample> {
    (0..n)
        .map(|i| {
            rand::srand(seed.wrapping_add(i as u64 * 7919));
            let l = Layout::random();
            MapSample {
                theme: base_theme(l.theme),
                parts: l.parts.len(),
                counts: l.counts.clone(),
                features: spec::last_features(),
            }
        })
        .collect()
}

/// Draws the road of `n` random layouts (seeds derived from `seed`, as in `sample_layouts`) side
/// by side into one PNG, six to a row, to judge a change to the generator at a glance. Roads are
/// coloured by surface, jump trenches are red and the start line is a green dot.
/// Returns the seed of each tile, in reading order.
#[cfg(feature = "bench")]
pub fn contact_sheet(n: usize, seed: u64, path: &str) -> std::io::Result<Vec<u64>> {
    const COLS_PER_ROW: usize = 6;
    const SCALE: f32 = 0.25;
    let (tw, th) = ((SCREEN_W * SCALE) as usize, (SCREEN_H * SCALE) as usize);
    let rows = n.div_ceil(COLS_PER_ROW);
    let (w, h) = (tw * COLS_PER_ROW.min(n.max(1)), th * rows.max(1));
    let mut img = vec![24u8; w * h * 3];
    let mut put = |x: i32, y: i32, c: [u8; 3]| {
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            let k = (y as usize * w + x as usize) * 3;
            img[k..k + 3].copy_from_slice(&c);
        }
    };
    let mut seeds = vec![];
    for i in 0..n {
        let s = seed.wrapping_add(i as u64 * 7919);
        seeds.push(s);
        rand::srand(s);
        let l = Layout::random();
        let (ox, oy) = ((i % COLS_PER_ROW * tw) as i32, (i / COLS_PER_ROW * th) as i32);
        let ground = if THEMES[l.theme].paved { [58, 78, 52] } else { [70, 62, 48] };
        for y in 0..th as i32 {
            for x in 0..tw as i32 {
                let edge = x == 0 || y == 0;
                put(ox + x, oy + y, if edge { [0, 0, 0] } else { ground });
            }
        }
        let disc = |put: &mut dyn FnMut(i32, i32, [u8; 3]), c: Vec2, r: f32, col: [u8; 3]| {
            let (cx, cy) = (c.x * SCALE, c.y * SCALE);
            let ri = r.ceil() as i32;
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    if (dx * dx + dy * dy) as f32 <= r * r {
                        put(ox + cx as i32 + dx, oy + cy as i32 + dy, col);
                    }
                }
            }
        };
        let r = &l.road;
        for k in 0..r.n() {
            let col = if r.gap[k] {
                [220, 50, 40]
            } else {
                match r.surface[k] {
                    Surface::Dirt => [190, 140, 90],
                    Surface::Sand => [230, 205, 120],
                    Surface::Mud => [110, 80, 50],
                    Surface::Asphalt => [150, 155, 165],
                    Surface::Snow => [245, 245, 250],
                    Surface::SnowDirt => [205, 195, 185],
                    Surface::Slush => [150, 150, 160],
                    Surface::Ice => [170, 220, 240],
                }
            };
            let lift: u8 = if r.bridge && r.span[k] > 1.0 { 40 } else { 0 };
            let col = col.map(|v: u8| v.saturating_add(lift));
            disc(&mut put, r.pos[k], (r.hw[k] * SCALE * 0.9).max(1.5), col);
        }
        disc(&mut put, r.pos[0], 3.5, [40, 220, 70]);
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(&img).map_err(std::io::Error::other)?;
    Ok(seeds)
}

impl Track {
    /// Whether the road is paved (tarmac) rather than dirt, sand or snow.
    pub fn paved(&self) -> bool {
        THEMES[self.theme].paved
    }

    /// Build a fresh random circuit.
    pub fn generate() -> Self {
        Self::from_layout(Layout::random())
    }

    /// Sliding window of the infinite bench straight, centred on `center_x`.
    #[cfg(feature = "bench")]
    pub fn generate_bench(feature: usize, center_x: f32, seed: u64, surfaces: &[Surface]) -> Self {
        let (x0, x1) = crate::bench::window(center_x);
        Self::from_layout_bench(
            bench::layout(feature, x0, x1, seed, surfaces),
            x0,
            x1,
            surfaces,
        )
    }

    /// Build the most varied of `tries` random circuits: several surfaces, puddles and mud,
    /// hills, a jump or bridge, and a mix of bends (see `Layout::variety`).
    pub fn generate_varied(tries: usize) -> Self {
        let best = (0..tries.max(1))
            .map(|_| {
                let l = Layout::random();
                (l.variety(), l)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, l)| l)
            .expect("at least one candidate");
        Self::from_layout(best)
    }

    fn from_layout(layout: Layout) -> Self {
        let Layout {
            theme: ti,
            parts,
            owner,
            pit_cells,
            land,
            road,
            counts,
        } = layout;
        spec::set_last(counts);
        let th = &THEMES[ti];

        // Waypoints for the AI and lap counting: every 40px along the road from the start line,
        // which is across the middle of the start straight (where the strip and gantry are).
        let every = (40.0 / STEP) as usize;
        let line = road.nearest(parts[0].line[1]).1;
        let points: Vec<Vec2> = (0..road.n() / every)
            .map(|k| road.pos[(line + k * every) % road.n()])
            .collect();

        let map = paint_map(&parts, &road, th, &owner);

        let (mut textured, mut plain, mut water) = (Builder::new(), Builder::new(), Builder::new());
        build_terrain(
            &land,
            &road,
            &parts,
            th.look,
            th,
            &pit_cells,
            &mut textured,
            &mut plain,
            &mut water,
        );
        let wear = build_road_meshes(&road, th, &mut textured, &mut plain, &mut water);
        let mut barrier = Builder::new();
        build_barrier_mesh(&road, th, &wear, &mut barrier);
        Track {
            textured: textured.mesh,
            plain: plain.mesh,
            barrier: barrier.mesh,
            theme: ti,
            wear,
            barrier_dirty: false,
            water: water.mesh,
            map,
            map_size: (LAND_W as u32, LAND_H as u32),
            road,
            points,
            half_width: HALF_LANE,
        }
    }

    /// Road ribbon only: the window's picture, no land, terrain or scenery (feature bench).
    #[cfg(feature = "bench")]
    fn from_layout_bench(layout: Layout, x0: f32, x1: f32, surfaces: &[Surface]) -> Self {
        let Layout {
            theme: ti,
            road,
            counts,
            ..
        } = layout;
        spec::set_last(counts);
        let th = &THEMES[ti];
        let every = (40.0 / STEP) as usize;
        let mut points: Vec<Vec2> = (0..road.n() / every.max(1))
            .map(|k| road.pos[k * every.max(1)])
            .collect();
        if points.len() < 2 {
            points = vec![road.pos[0], *road.pos.last().unwrap_or(&road.pos[0])];
        }
        // One picture of this window. Mixed surfaces are already faded together in the pixels,
        // and each tile is seeded on its own so the pattern does not change as the window slides.
        let (map, mw, mh, origin) = bench_blend_map(&road, x0, x1, surfaces);
        let (textured, plain, water, wear, barrier) =
            with_baked_uv(origin, vec2(mw as f32, mh as f32), || {
                let (mut textured, mut plain, mut water) =
                    (Builder::new(), Builder::new(), Builder::new());
                let wear = build_road_meshes(&road, th, &mut textured, &mut plain, &mut water);
                draw_bench_crossings(&road, &mut textured);
                let mut barrier = Builder::new();
                build_barrier_mesh(&road, th, &wear, &mut barrier);
                (textured, plain, water, wear, barrier)
            });
        Track {
            textured: textured.mesh,
            plain: plain.mesh,
            barrier: barrier.mesh,
            theme: ti,
            wear,
            barrier_dirty: false,
            water: water.mesh,
            map,
            map_size: (mw, mh),
            road,
            points,
            half_width: HALF_LANE,
        }
    }

    /// A car hit the barrier near `p` (on road segment `seg`) with `impact` px/s of speed into it:
    /// mash the tyres there in, scuff them and scratch them. The damage is capped, and only the
    /// look changes: the wall itself never gives way, so nothing breaks through.
    pub fn batter(&mut self, p: Vec2, seg: usize, impact: f32) {
        let (_, q, i, t) = self.nearest_on(p, seg);
        let n = self.road.n();
        let s = usize::from((p - q).dot(self.road.lerp_nrm(i, t)) > 0.0);
        let k = (impact / 160.0).clamp(0.0, 1.0);
        let centre = if t < 0.5 { i } else { (i + 1) % n };
        for d in -3i32..=3 {
            let idx = (centre as i32 + d).rem_euclid(n as i32) as usize;
            let w = &mut self.wear[s][idx];
            let fall = 1.0 - d.abs() as f32 / 4.0;
            w.crush = (w.crush + 0.7 * k * fall).min(1.0);
            w.damage = w.damage.max((w.damage + 0.3 * k * fall).min(0.78));
        }
        self.barrier_dirty = true;
    }

    /// Redraw the barriers after `batter` (cheaper than a whole new track).
    pub fn rebuild_barrier(&mut self) {
        let mut b = Builder::new();
        build_barrier_mesh(&self.road, &THEMES[self.theme], &self.wear, &mut b);
        self.barrier = b.mesh;
        self.barrier_dirty = false;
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
        let j = if t < 0.5 { i } else { self.road.seg_end(i) };
        self.road.surface[j]
    }

    /// Which road segment `p` is on, following on from `seg` (the segment it was on last time, or
    /// None to search the whole map). Following the road from where a car was, instead of taking
    /// whichever bit of road is closest, stops cars jumping across to another part of the circuit
    /// that runs alongside (straight through the barriers between them).
    ///
    /// At a crossing a car may turn onto the other road (even to drive it the wrong way): once it
    /// is clearly closer to, or heading along, the other road, it follows that one instead.
    pub fn follow(&self, p: Vec2, seg: Option<usize>, heading: Vec2) -> usize {
        let Some(s) = seg else {
            return self.road.nearest(p).1;
        };
        let (d, i, _) = self.road.nearest_from(p, s, 16);
        // (on a bridge the roads are on different levels: no switching)
        if !self.road.bridge && self.road.cross.is_some_and(|x| p.distance(x) < 90.0) {
            // The nearest bit of the other road (a stretch far from this one round the lap).
            let n = self.road.n();
            let other = self
                .road
                .cross_near
                .iter()
                .copied()
                .filter(|&k| ((k + n - i) % n).min((i + n - k) % n) > 40)
                .map(|k| (self.road.seg_dist(p, k).0, k))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((dg, ig)) = other {
                let aligned = heading.dot(self.direction(ig)).abs()
                    > heading.dot(self.direction(i)).abs() + 0.3;
                if dg + 8.0 < d || (dg < 70.0 && aligned) {
                    return ig;
                }
            }
        }
        i
    }

    /// Closest point on segment `seg` and its neighbours: (distance, point, segment, t).
    fn nearest_on(&self, p: Vec2, seg: usize) -> (f32, Vec2, usize, f32) {
        let (d, i, t) = self.road.nearest_from(p, seg, 2);
        let n = self.road.n();
        let q = self.road.pos[i] + (self.road.pos[(i + 1) % n] - self.road.pos[i]) * t;
        (d, q, i, t)
    }

    /// Height of the ground under something at `p` that was last on road segment `seg` (if
    /// known): on a bridge this tells the deck from the road beneath it.
    pub fn height_near(&self, p: Vec2, seg: Option<usize>) -> f32 {
        seg.map_or_else(|| self.height_at(p), |s| self.height_on(p, s))
    }

    /// Height of the road under `p`, on the stretch of road at segment `seg` (from `follow`).
    pub fn height_on(&self, p: Vec2, seg: usize) -> f32 {
        let (_, _, i, t) = self.nearest_on(p, seg);
        self.road.lerp_h(i, t) + self.road.lump_h(p) + self.road.berm_on(p, i, t).0
    }

    /// The dirt berm under `p` (on road segment `seg`): how far up the bank `p` is (0 = off it,
    /// 1 = at the top, against the barrier) and the unit direction pointing out of the bend into
    /// the bank.
    pub fn berm_at(&self, p: Vec2, seg: usize) -> (f32, Vec2) {
        let (_, _, i, t) = self.nearest_on(p, seg);
        let (_, up, out) = self.road.berm_on(p, i, t);
        (up, out)
    }

    /// True if `p` (on road segment `seg`) is on a jump ramp at a crossing, the only road built
    /// to throw cars into the air (bridge approaches are lifted too, but are not ramps).
    pub fn on_ramp(&self, p: Vec2, seg: usize) -> bool {
        let (_, _, i, _) = self.nearest_on(p, seg);
        if self.road.crest[i] {
            return true; // a ramp built into the road itself
        }
        if self.road.bridge {
            return false;
        }
        self.road.lift[i] > 0.0
    }

    /// True if `p` is on a dirt lump, which can launch cars like a small ramp.
    pub fn on_lump(&self, p: Vec2) -> bool {
        self.road.on_lump(p)
    }

    /// True if `p` (on road segment `seg`) is on a rolling stretch, whose mounds have their own
    /// launch settings.
    pub fn on_rolling(&self, p: Vec2, seg: usize) -> bool {
        let (_, _, i, _) = self.nearest_on(p, seg);
        self.road.rolling[i]
    }

    /// True if `p` (on road segment `seg`) is on the floor of a crossing's trench, where a car
    /// that missed the landing ramp comes down.
    pub fn in_gap(&self, p: Vec2, seg: usize) -> bool {
        if self.road.bridge {
            return false;
        }
        let (_, _, i, _) = self.nearest_on(p, seg);
        self.road.gap[i]
    }

    /// Keep `p` within `wall` pixels of the centre line (the barriers) of the road at segment
    /// `seg` (from `follow`). Returns the corrected position and, if the car hit the wall, the
    /// road's direction there.
    pub fn constrain(&self, p: Vec2, wall: f32, seg: usize) -> (Vec2, Option<Vec2>) {
        let (d, q, i, t) = self.nearest_on(p, seg);
        // Where no barrier is drawn at a crossing (`no_wall`) cars can go any way, but only close
        // to the road: the zone is exactly the one the barriers leave out.
        let j = self.road.seg_end(i);
        if (self.road.no_wall[i] || self.road.no_wall[j]) && d < ROAD_HALF + BARRIER + 6.0 {
            return (p, None);
        }
        // Beside a pit straight the barrier is open: cars may drive out into the pit lane. A low
        // pit wall runs along the middle of it, so they get in and out near the ends.
        let side = self.road.pit_side[i];
        if side != 0.0 {
            let nrm = self.road.lerp_nrm(i, t);
            let s = (p - q).dot(nrm) * side;
            if s > 0.0 {
                let out = self.road.pit_out[i];
                let (lo, hi) = match (self.road.pit_wall[i], s < PIT_WALL) {
                    (true, true) => (0.0, PIT_WALL - 4.0),
                    (true, false) => (PIT_WALL + 4.0, out),
                    _ => (0.0, out),
                };
                let s2 = s.clamp(lo, hi.max(lo));
                return if s2 != s {
                    (p - nrm * side * (s - s2), Some(vec2(nrm.y, -nrm.x)))
                } else {
                    (p, None)
                };
            }
        }
        // Where no barrier is drawn (crowded or folded edges) cars may not leave the lane either:
        // the wall is invisible.
        let wall = wall * self.road.hw_at(i, t) / ROAD_HALF; // the lane narrows with the road
        // In a bend tighter than the lane is wide, points across the middle of the corner are
        // still within `wall` of the road: a car could cut straight over. Towards the inside of
        // the bend, keep it short of the centre of the bend instead.
        let n = self.road.n();
        let (pa, pb, pc) = (
            self.road.pos[(i + n - 1) % n],
            self.road.pos[i],
            self.road.pos[(i + 1) % n],
        );
        let bend = pa + pc - 2.0 * pb; // points to the inside, its length is step^2 / radius
        let mut wall = wall;
        if bend.length() > 1e-3 {
            let inward = bend.normalize();
            let u = (p - q).dot(inward);
            let inner = usize::from(inward.dot(self.road.lerp_nrm(i, t)) > 0.0);
            if self.road.open_edge[i][inner] {
                // A corner left open: cars may cut it a little, on the dirt inside.
                if u > 0.0 {
                    wall += CORNER_CUT;
                }
            } else {
                let radius = pc.distance(pb).powi(2) / bend.length();
                let reach = wall.min((radius - 10.0).max(6.0));
                if u > reach {
                    return (p - inward * (u - reach), Some(vec2(inward.y, -inward.x)));
                }
            }
        }
        if d > wall {
            let nrm = self.road.lerp_nrm(i, t);
            (q + (p - q) / d * wall, Some(vec2(nrm.y, -nrm.x)))
        } else {
            (p, None)
        }
    }

    /// The direction of travel along the road at segment `seg` (unit vector).
    pub fn direction(&self, seg: usize) -> Vec2 {
        let n = self.road.n();
        (self.road.pos[(seg + 1) % n] - self.road.pos[seg]).normalize_or_zero()
    }

    /// How far either side of the centre line a car can drive at `p` before it meets the barrier.
    pub fn lane_at(&self, p: Vec2) -> f32 {
        let (_, _, i, t) = self.nearest(p);
        (self.half_width - 2.0) * self.road.hw_at(i, t) / ROAD_HALF
    }

    pub fn on_track(&self, p: Vec2) -> bool {
        let (d, _, i, t) = self.nearest(p);
        d <= self.half_width * self.road.hw_at(i, t) / ROAD_HALF
    }

    /// The road sampled along its length, with the racing line's sideways offset, for laying the
    /// wheel tracks that earlier cars left before the race.
    pub fn road_samples(&self) -> Vec<RoadSample> {
        let r = &self.road;
        (0..r.n())
            .map(|i| RoadSample {
                pos: r.pos[i],
                nrm: r.nrm[i],
                hw: r.hw[i],
                surface: r.surface[i],
                line: r.rut_centre(i),
            })
            .collect()
    }

    /// Road height from dirt lumps and mud bowls at `p` (negative in a mud dip).
    pub fn lump_height(&self, p: Vec2) -> f32 {
        self.road.lump_h(p)
    }

    /// Height (pixels) of the stones lying on the road at `p` (0 on clear road).
    pub fn stone_height(&self, p: Vec2) -> f32 {
        self.road.stone_h(p)
    }

    /// Height (pixels) of the raised kerb at `p` (0 where there is none).
    pub fn kerb_height(&self, p: Vec2) -> f32 {
        self.road.kerb_h(p)
    }

    /// True if `p` is in a patch of mud on the road.
    pub fn in_mud(&self, p: Vec2) -> bool {
        self.road.in_mud(p)
    }

    /// True if `p` is in a puddle on the road.
    pub fn in_puddle(&self, p: Vec2) -> bool {
        self.road.puddle_at(p).is_some()
    }

    /// 0..1: how deep the liquid is at `p` (0 outside puddles and at their thin, shallow rims).
    pub fn puddle_depth(&self, p: Vec2) -> f32 {
        self.road.puddle_depth(p)
    }

    /// 0..1: how shallow or hard the mud at `p` is (0 = ordinary mud, 1 = baked crust).
    pub fn mud_firm(&self, p: Vec2) -> f32 {
        self.road.mud_firm(p)
    }

    /// 0..1: how close `p` is to a patch of mud (1 in it, fading out around it).
    pub fn mud_near(&self, p: Vec2) -> f32 {
        self.road.mud_near(p)
    }

    /// 0..1: how liquid the mud at `p` is (0 = thick and stodgy, 1 = soupy; 0 outside mud).
    pub fn mud_liquidity(&self, p: Vec2) -> f32 {
        self.road.mud_liquidity(p)
    }

    /// The barrier face next to `p` (a car on road segment `seg`): the point on its surface at
    /// road level, the unit vector pointing out through the wall, and the road height there.
    pub fn wall_face(&self, p: Vec2, seg: usize) -> (Vec2, Vec2, f32) {
        let (_, q, i, t) = self.nearest_on(p, seg);
        let out = (p - q).normalize_or_zero();
        let out = if out == Vec2::ZERO {
            self.road.lerp_nrm(i, t)
        } else {
            out
        };
        let face = q + out * (self.road.hw_at(i, t) - 0.4);
        (face, out, self.road.lerp_h(i, t))
    }

    /// If `p` is just beyond the road edge, in the barrier: the point on its face, the outward
    /// direction and the road height there (None on the road, away from the road or at a crossing).
    pub fn wall_at(&self, p: Vec2) -> Option<(Vec2, Vec2, f32)> {
        let (d, q, i, t) = self.nearest(p);
        let hw = self.road.hw_at(i, t);
        let j = self.road.seg_end(i);
        if d <= hw
            || d > hw + 10.0
            || self.road.pit_side[i] != 0.0
            || self.road.no_wall[i]
            || self.road.no_wall[j]
        {
            return None;
        }
        let out = (p - q).normalize_or_zero();
        let side = usize::from(out.dot(self.road.lerp_nrm(i, t)) > 0.0);
        if self.road.open_edge[i][side] {
            return None; // an open corner has no wall to hit
        }
        Some((q + out * (hw - 0.4), out, self.road.lerp_h(i, t)))
    }

    /// Index of the (liquid) puddle at `p`, to key per-puddle state on.
    pub fn puddle_index(&self, p: Vec2) -> Option<usize> {
        self.road.puddle_idx(p)
    }

    /// Every puddle on the road, in index order.
    pub fn puddle_views(&self) -> Vec<PuddleView> {
        self.road
            .puddles
            .iter()
            .map(|u| PuddleView {
                c: u.c,
                dir: u.dir,
                rx: u.rx,
                ry: u.ry,
                z: u.z,
                depth: u.depth,
                lift: u.kind.lift() * u.depth,
            })
            .collect()
    }

    /// What the puddle at `p` is filled with, if `p` is in one (frozen puddles do not count).
    pub fn puddle_liquid(&self, p: Vec2) -> Option<Liquid> {
        self.road.puddle_kind(p)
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
        self.road.lerp_h(i, t) + self.road.lump_h(p) + self.road.berm_on(p, i, t).0
    }

    #[cfg(test)]
    /// True if the circuit crosses itself on a bridge (the two roads are on different levels).
    pub fn bridge(&self) -> bool {
        self.road.bridge
    }

    /// Uphill slope in the direction `dir` at `p` (positive = climbing, as height per pixel).
    /// Berms are left out: running up the bank sideways is not a climb, and must not cost the
    /// speed the berm is there to save.
    pub fn slope_at(&self, p: Vec2, dir: Vec2) -> f32 {
        let ground = |q: Vec2| {
            let (_, _, i, t) = self.nearest(q);
            self.road.lerp_h(i, t) + self.road.lump_h(q)
        };
        (ground(p + dir * 8.0) - ground(p - dir * 8.0)) / 16.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Berms turn up on maps, on the outside of the bend (the
    /// road curves away from them), rising to the road's edge.
    #[test]
    fn berms_sit_on_the_outside_of_bends() {
        let _guard = rand::test_lock();
        let mut found = 0;
        for seed in 1..=30u64 {
            rand::srand(seed);
            let r = &Layout::random().road;
            let n = r.n();
            for i in 0..n {
                let b = r.berm[i];
                if b.abs() < 0.9 {
                    continue;
                }
                found += 1;
                // The bend's centre lies on the far side from the berm.
                let bend = r.pos[(i + n - 4) % n] + r.pos[(i + 4) % n] - 2.0 * r.pos[i];
                assert!(bend.dot(r.nrm[i] * b.signum()) <= 4.5, "seed {seed} sample {i}");
                let at = |s: f32| r.berm_on(r.pos[i] + r.nrm[i] * b.signum() * s, i, 0.0);
                // Flat where it starts, at the inside edge.
                let (h0, ..) = at(-r.hw[i]);
                let (h1, up, _) = at(r.hw[i]);
                // The road only runs up the near side: still climbing all the way to its edge,
                // with the crest at or behind it.
                assert!(h0 == 0.0 && h1 > 0.0 && up > 0.8, "seed {seed} sample {i}");
                assert!(at(r.hw[i] - 12.0).1 < up, "seed {seed} sample {i}");
            }
        }
        assert!(found > 0, "no berms on 30 maps");
        // No water, ice or mud lies on any of them.
        for seed in 1..=30u64 {
            rand::srand(seed);
            let r = &Layout::random().road;
            assert!(
                r.puddles.iter().chain(r.mud.iter()).all(|u| r.liquid_on_berm(u).is_none()),
                "seed {seed}"
            );
        }
    }

    /// The outer edge of every barrier keeps moving forward along the road (it never folds back
    /// on itself in a tight bend), and no barrier reaches into another stretch's barrier.
    #[test]
    fn barriers_do_not_fold_or_overlap() {
        let _guard = rand::test_lock();
        for seed in 1..=40u64 {
            rand::srand(seed);
            let r = &Layout::random().road;
            let n = r.n();
            let bw = barrier_widths(r);
            for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                let edge = |i: usize| r.pos[i] + r.nrm[i] * side * (r.hw[i] + bw[s][i]);
                for i in 0..n {
                    let j = (i + 1) % n;
                    let tangent = r.pos[j] - r.pos[i];
                    if bw[s][i].max(bw[s][j]) >= 1.5 {
                        assert!(
                            (edge(j) - edge(i)).dot(tangent) > -0.5,
                            "seed {seed}: barrier folds back at sample {i}"
                        );
                    }
                    // Halfway between two stretches at most: never past another road's edge
                    // by less than our own barrier width. (Width 0 means no barrier is drawn.)
                    let q = edge(i);
                    for k in 0..n {
                        let arc = (k + n - i) % n;
                        // (a stretch on another level, at a bridge, is not in the way)
                        if bw[s][i] >= 1.5
                            && arc.min(n - arc) > 3
                            && (r.h[k] - r.h[i]).abs() <= 14.0
                        {
                            let (d, t) = r.seg_dist(q, k);
                            assert!(
                                d - r.hw_at(k, t) >= bw[s][i] - 1.5,
                                "seed {seed}: barrier at sample {i} overlaps stretch {k}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// On every map the road never drops while heading towards the back, stays on screen, and
    /// starts on the bottom row.
    #[test]
    fn road_stays_visible() {
        let _guard = rand::test_lock();
        for seed in 1..=40u64 {
            rand::srand(seed);
            let r = &Layout::random().road;
            let n = r.n();
            for i in 0..n {
                let j = (i + 1) % n;
                let d = r.pos[j] - r.pos[i];
                let back = -d.y / d.length();
                if back > 0.2 {
                    // (the road is deliberately bumpy, by up to about 4 between neighbours)
                    assert!(
                        r.h[j] >= r.h[i] - 4.5,
                        "seed {seed}: road dips going back at {:?} ({} -> {})",
                        r.pos[i],
                        r.h[i],
                        r.h[j]
                    );
                }
                let top = project3(r.pos[i], r.h[i] + WALL_H).y;
                assert!(
                    top > 0.0,
                    "seed {seed}: road off the top of the screen at {:?}",
                    r.pos[i]
                );
            }
            assert!(
                r.pos[0].y > (BOTTOM as f32) * PIECE as f32,
                "seed {seed}: start not on the bottom row"
            );
        }
    }

    /// A full build produces a complete circuit: meshes, a full-size map picture and waypoints
    /// that start at the start line and go all the way round.
    #[test]
    fn generated_track_is_complete() {
        let _guard = rand::test_lock();
        for seed in [5u64, 17] {
            rand::srand(seed);
            let t = Track::generate();
            assert!(!t.textured.pos.is_empty(), "seed {seed}: no land mesh");
            assert!(!t.plain.pos.is_empty(), "seed {seed}: no barrier mesh");
            assert_eq!(
                t.map.len(),
                LAND_W * LAND_H,
                "seed {seed}: map picture size"
            );
            assert!(t.points.len() > 10, "seed {seed}: too few waypoints");
            // (sample 0 is where the start straight begins; the line is across its middle)
            let along = t.points[0].distance(t.road.pos[0]);
            assert!(
                (along - PIECE as f32 / 2.0).abs() <= road::STEP,
                "seed {seed}: waypoints start at the line ({along})"
            );
        }
    }

    /// Paved circuits only ever cross on a bridge; the roads at other crossings are dirt.
    #[test]
    fn crossings_are_dirt_only() {
        let _guard = rand::test_lock();
        let mut crossings = 0;
        for seed in 1..=150u64 {
            rand::srand(seed);
            let layout = Layout::random();
            let has_cross = layout.road.bridge || layout.road.no_wall.iter().any(|&w| w);
            if has_cross {
                crossings += 1;
                assert!(
                    !THEMES[layout.theme].paved || layout.road.bridge,
                    "seed {seed}: non-bridge crossing on a tar circuit"
                );
            }
        }
        assert!(
            crossings >= 5,
            "only {crossings} of 150 maps cross themselves"
        );
        assert!(
            crossings < 60,
            "{crossings} of 150 maps cross themselves: too common"
        );
    }

    /// A figure-8 map has exactly one crossing, with a trench in the horizontal road and ramps
    /// either side; the other road runs along the trench floor at the same height. A plain loop
    /// has no ramps at all.
    #[test]
    fn crossings_have_a_jump_ramp() {
        let _guard = rand::test_lock();
        let mut crossings = 0;
        for seed in 1..=150u64 {
            rand::srand(seed);
            let layout = Layout::random();
            let r = &layout.road;
            let n = r.n();
            if !r.gap.iter().any(|&g| g) {
                if r.bridge {
                    continue;
                }
                assert!(
                    r.lift.iter().all(|&l| l == 0.0),
                    "seed {seed}: ramp without a trench"
                );
                continue;
            }
            crossings += 1;
            assert!(
                !THEMES[layout.theme].paved,
                "seed {seed}: ramp on a paved circuit"
            );
            let hub = (0..n).filter(|&i| r.gap[i]).collect::<Vec<_>>();
            let mid = hub[hub.len() / 2];
            // The road below passes through the middle of the trench at the trench floor height.
            let (d, k, _) = r.nearest(r.pos[mid] + vec2(0.0, 30.0));
            assert!(d < 10.0, "seed {seed}: no road below the trench ({d} away)");
            assert!(
                (r.h[k] - r.h[mid]).abs() < 4.0,
                "seed {seed}: trench floor {} but road below at {}",
                r.h[mid],
                r.h[k]
            );
            // Ramps lift the road to `ramp_h` right next to the trench.
            let top = r.lift.iter().copied().fold(0.0, f32::max);
            assert!(
                top > crate::tuning::ramp_h() * 0.55,
                "seed {seed}: ramps only {top} high"
            );
        }
        assert!(
            crossings >= 3,
            "only {crossings} of 150 maps have a jump ramp"
        );
        assert!(
            crossings < 50,
            "{crossings} of 150 maps have a jump ramp: too common"
        );
    }

    /// On tarmac circuits (bridges included) the road never steps or kinks: height changes
    /// gently from one sample to the next.
    #[test]
    fn tar_roads_have_no_sudden_steps() {
        let _guard = rand::test_lock();
        let mut checked = 0;
        for seed in 1..=300u64 {
            rand::srand(seed);
            let layout = Layout::random();
            let r = &layout.road;
            if !THEMES[layout.theme].paved {
                continue;
            }
            checked += 1;
            let n = r.n();
            for i in 0..n {
                let j = (i + 1) % n;
                let slope = (r.h[j] - r.h[i]).abs() / r.pos[i].distance(r.pos[j]).max(1.0);
                // A bridge approach is a designed smooth curve whose steepest point is a little
                // over the road's limit (`bridge_slope` is its average gradient).
                let max = if r.lift[i] > 0.0 || r.lift[j] > 0.0 { 0.5 } else { 0.45 };
                assert!(slope < max, "seed {seed}: slope {slope} at sample {i}");
            }
        }
        assert!(checked > 0);
    }

    /// A bridge carries the horizontal road level over the other road, which stays on the ground;
    /// the deck passes over exactly one road and keeps its barriers.
    #[test]
    fn bridges_go_over_exactly_one_road() {
        let _guard = rand::test_lock();
        let mut bridges = 0;
        for seed in 1..=300u64 {
            rand::srand(seed);
            let layout = Layout::random();
            let r = &layout.road;
            if !r.bridge {
                continue;
            }
            bridges += 1;
            let n = r.n();
            assert!(
                r.gap.iter().all(|&g| !g),
                "seed {seed}: bridge with a trench"
            );
            let deck: Vec<usize> = (0..n).filter(|&i| r.span[i] > 0.0).collect();
            assert!(!deck.is_empty(), "seed {seed}: bridge without a deck");
            for &i in &deck {
                assert!(!r.no_wall[i], "seed {seed}: deck without barriers");
                // Whichever other stretch of road lies below this point of the deck...
                let below: Vec<usize> = (0..n)
                    .filter(|&k| {
                        let gap = (k as i32 - i as i32).unsigned_abs() as usize;
                        gap.min(n - gap) > 40 && r.pos[k].distance(r.pos[i]) < ROAD_HALF + BARRIER
                    })
                    .collect();
                // ...is level ground, a full deck-height beneath it, and only ever one road.
                for &k in &below {
                    let clearance = r.h[i] - r.h[k];
                    assert!(
                        clearance > bridge_h() * 0.8,
                        "seed {seed}: only {clearance} clearance"
                    );
                }
                let mut runs = 0;
                for w in below.windows(2) {
                    runs += usize::from(w[1] - w[0] > 1);
                }
                assert!(
                    runs == 0,
                    "seed {seed}: deck passes over more than one road"
                );
            }
            // The deck is level and the ramps are not steeper than the road elsewhere. (An
            // approach's lift also makes up the ground it climbs from, so it may top the deck's.)
            for &i in &deck {
                assert!(
                    (r.lift[i] - bridge_h()).abs() < 0.01,
                    "seed {seed}: deck {} high",
                    r.lift[i]
                );
            }
            for i in 0..n {
                let j = (i + 1) % n;
                assert!(
                    (r.lift[j] - r.lift[i]).abs() < 0.5 * STEP,
                    "seed {seed}: ramp too steep"
                );
            }
        }
        assert!(bridges >= 3, "only {bridges} of 300 maps have a bridge");
        assert!(
            bridges < 60,
            "{bridges} of 300 maps have a bridge: too common"
        );
    }

    /// Cars stay on their own level at a bridge: one on the deck is not switched onto the road
    /// below, even right over it.
    #[test]
    fn cars_stay_on_the_bridge_deck() {
        let _guard = rand::test_lock();
        let mut tested = 0;
        for seed in 1..=300u64 {
            rand::srand(seed);
            let tr = Track::generate();
            let r = &tr.road;
            if !r.bridge {
                continue;
            }
            let (n, x) = (r.n(), r.cross.unwrap());
            let i = (0..n)
                .filter(|&i| r.span[i] > 0.0)
                .min_by(|&a, &b| r.pos[a].distance(x).total_cmp(&r.pos[b].distance(x)))
                .unwrap();
            // Heading along the road below, standing over it.
            let seg = tr.follow(r.pos[i], Some(i), vec2(0.0, 1.0));
            let gap = (seg as i32 - i as i32).unsigned_abs() as usize;
            assert!(
                gap.min(n - gap) < 20,
                "seed {seed}: car switched roads on the bridge"
            );
            // The barriers still hold it in on the deck.
            let (_, hit) = tr.constrain(r.pos[i] + vec2(0.0, 200.0), 50.0, i);
            assert!(hit.is_some(), "seed {seed}: no barrier on the deck");
            tested += 1;
        }
        assert!(tested >= 3);
    }

    #[test]
    fn surface_index_matches_all() {
        for (i, s) in Surface::ALL.iter().enumerate() {
            assert_eq!(s.index(), i);
        }
    }

    #[test]
    fn dir_of_follows_numbering() {
        assert_eq!(dir_of((0, 0), (1, 0)), 0);
        assert_eq!(dir_of((0, 0), (0, 1)), 1);
        assert_eq!(dir_of((0, 0), (-1, 0)), 2);
        assert_eq!(dir_of((0, 0), (0, -1)), 3);
    }

    /// A mixed bench strip fades across each join instead of cutting from one tile to the next.
    #[cfg(feature = "bench")]
    #[test]
    fn mixture_fades_across_the_join() {
        use crate::bench::{
            window, BENCH_LANE_Y, BENCH_MAP_H, BENCH_MAP_PAD, BENCH_SURFACE_SPAN, BENCH_X0,
        };
        let _guard = rand::test_lock();
        let mix = [Surface::Dirt, Surface::Asphalt];
        let center = BENCH_X0 + BENCH_SURFACE_SPAN;
        let track = Track::generate_bench(0, center, 1, &mix);
        let (x0, _) = window(center);
        let origin = vec2(x0 - BENCH_MAP_PAD, BENCH_LANE_Y - BENCH_MAP_H * 0.5);
        let (w, h) = track.map_size;
        assert_eq!(track.map.len(), (w * h) as usize);
        let sample = |x: f32| {
            let px = (x - origin.x).round().clamp(0.0, w as f32 - 1.0) as u32;
            let py = (BENCH_LANE_Y - origin.y).round().clamp(0.0, h as f32 - 1.0) as u32;
            track.map[(py * w + px) as usize]
        };
        let solid = sample(BENCH_X0 + BENCH_SURFACE_SPAN * 0.5);
        let join = sample(BENCH_X0 + BENCH_SURFACE_SPAN);
        assert_ne!(
            solid, join,
            "the join should not be a hard copy of the span's middle"
        );
    }
}

/// Names of the road elements the map spec can count, in order: every shape of the library, then
/// the plain one-cell straight and corner.
pub fn element_names() -> Vec<&'static str> {
    layout::element_names()
}
