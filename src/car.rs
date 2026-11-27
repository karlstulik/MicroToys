use crate::gfx::{rng as rand, Color, GMesh, BLUE, GREEN, ORANGE, RED, WHITE, YELLOW};
use crate::track::{draw_poly, draw_poly_shaded, Surface, Track, GRAVITY};
use bevy::math::{vec2, vec3, Vec2, Vec3};

/// How far up a berm (0..1 of its crest) a car has to be to count as riding it: the foot of
/// the bank reaches right across the road.
const BERM_RIDING: f32 = 0.5;

pub const LAPS: u32 = 4;
pub const WAYPOINT_RADIUS: f32 = 45.0;

/// How many "levels" of each visible add-on the car shows (0..=`MAX_LEVEL`). Purely cosmetic:
/// `Tune::look` works it out from the fitted parts, and `Car::mesh` draws bumpers, wings, pipes
/// and so on from it. How the car drives comes from `Mods`.
#[derive(Clone, Copy, Default)]
pub struct Look {
    pub accel: u32,
    pub top_speed: u32,
    pub tires: u32,
    pub nitro: u32,
    pub suspension: u32,
    pub armor: u32,
    pub boost: u32,
    pub traction: u32,
    /// Lowered sport springs: the body sits down over the wheels.
    pub lowered: u32,
    /// Lightweight body: carbon-fibre bonnet and roof.
    pub light: u32,
    /// Engine part as heard: 0 stock, 1 turbo (a whistle over the engine), 2 race engine (a
    /// deeper growl that pops and crackles).
    pub engine: u32,
}

pub const MAX_LEVEL: u32 = 5;

/// How long a race engine burbles and pops after the driver lifts off at speed (seconds).
const BURBLE_SECS: f32 = 1.1;

impl Look {
    /// How far the body sits above (or, lowered, below) its stock height on the wheels.
    pub fn ride_height(&self) -> f32 {
        0.5 * self.suspension as f32 - 0.4 * self.lowered as f32
    }
}

/// Number of part slots on the car.
pub const SLOTS: usize = 6;
/// Options per slot: 0 is the stock part, 1 and 2 are bought extras.
pub const OPTIONS: usize = 3;
/// Number of tuning dials (gearing, downforce, steering, tyre pressure, ride height, brake strength,
/// differential).
pub const DIALS: usize = 7;
/// Dial positions run 0..=`DIAL_MAX`; `DIAL_MID` is the neutral setting.
pub const DIAL_MAX: u32 = 6;
pub const DIAL_MID: u32 = 3;
/// Length of a `Tune` saved as numbers.
pub const TUNE_FIELDS: usize = 2 * SLOTS + DIALS;

/// One part that can be bolted onto the car.
pub struct PartInfo {
    pub name: &'static str,
    /// Short description of what it does, shown in the shop.
    pub hint: &'static str,
    pub price: u32,
}

const fn part(name: &'static str, hint: &'static str, price: u32) -> PartInfo {
    PartInfo { name, hint, price }
}

pub const SLOT_NAMES: [&str; SLOTS] = ["Engine", "Tyres", "Suspension", "Aero", "Body", "Nitro"];

/// The parts catalogue: option 0 of every slot is the free stock part, the others are bought once
/// and can then be swapped in and out for free. Every part trades one strength for another.
pub const PARTS: [[PartInfo; OPTIONS]; SLOTS] = [
    [
        part("Stock", "Standard engine", 0),
        part("Turbo", "Higher top speed, slower to spool up", 1000),
        part(
            "Race Engine",
            "Strong everywhere, but thirsty: less nitro",
            1400,
        ),
    ],
    [
        part("Stock", "Balanced all-rounders", 0),
        part(
            "Off-road",
            "Bite on mud, sand and snow; less grip on tarmac",
            600,
        ),
        part(
            "Slicks",
            "Much more grip on tarmac; poor on loose ground",
            800,
        ),
    ],
    [
        part("Stock", "Standard springs", 0),
        part(
            "Rally",
            "Raised: mud, water and verges slow you far less",
            600,
        ),
        part(
            "Sport",
            "Lowered: sharper turn-in, but rough ground hurts",
            600,
        ),
    ],
    [
        part("Stock", "No wings", 0),
        part("Spoiler", "More grip in corners, a little slower", 500),
        part(
            "Big Wing",
            "Lots of grip and turn-in, slower on the straights",
            900,
        ),
    ],
    [
        part("Stock", "Standard body", 0),
        part(
            "Lightweight",
            "Quicker acceleration, but knocks hurt more",
            700,
        ),
        part(
            "Roll Cage",
            "Shrugs off hits, but heavy and slower to accelerate",
            700,
        ),
    ],
    [
        part("Stock", "Standard nitro tank", 0),
        part("Big Tank", "A much bigger tank of nitro", 800),
        part(
            "Hot Mix",
            "Nitro pushes harder and lasts longer, smaller tank",
            1000,
        ),
    ],
];

/// Colour of each slot in the shop (the showroom floor flashes it when a part is bought).
pub const SLOT_COLORS: [Color; SLOTS] = [
    Color::new(0.30, 0.85, 0.35, 1.0),
    Color::new(1.0, 0.75, 0.2, 1.0),
    Color::new(0.75, 0.50, 1.0, 1.0),
    Color::new(0.35, 0.65, 1.0, 1.0),
    Color::new(0.72, 0.78, 0.88, 1.0),
    Color::new(1.0, 0.40, 0.25, 1.0),
];

/// Names and the two ends of each tuning dial.
pub const DIAL_NAMES: [&str; DIALS] = [
    "Gearing",
    "Downforce",
    "Steering",
    "Tyre pressure",
    "Ride height",
    "Brake strength",
    "Differential",
];
pub const DIAL_ENDS: [(&str, &str); DIALS] = [
    ("Acceleration", "Top speed"),
    ("Low drag", "Grip"),
    ("Stable", "Sharp"),
    ("Low pressure", "High pressure"),
    ("Low", "High"),
    ("Weak", "Strong"),
    ("Open", "Locked"),
];
/// One-line explanation of each tuning dial, shown in the shop.
pub const DIAL_HINTS: [&str; DIALS] = [
    "Short gears pull away quickly; long gears reach a higher top speed.",
    "More downforce grips corners but adds drag on the straights.",
    "Sharp steering turns in fast but is twitchy; stable is calmer.",
    "Soft tyres bite on loose ground; hard ones are quicker on tarmac.",
    "A high car rides bumps and jumps better but grips less.",
    "Strong brakes stop the car in a shorter distance, but the heavy brakes cost a little acceleration.",
    "A locked diff pulls out of slippery corners and holds a drift, but resists turning.",
];

/// How the car's performance is scaled by its parts and dials (1.0 / 0.0 when stock).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mods {
    pub accel: f32,
    pub top: f32,
    pub turn: f32,
    /// Sideways grip of the tyres.
    pub grip: f32,
    /// Traction levels: how well slippery surfaces and hills are handled.
    pub traction: f32,
    /// Armour levels: hits shove the car less and walls scrub less speed.
    pub armor: f32,
    /// Suspension levels: softens the penalty for verge, mud and water.
    pub susp: f32,
    /// Boost levels: nitro lasts longer and pushes harder.
    pub boost: f32,
    /// Size of the nitro tank.
    pub nitro: f32,
    /// How readily the tail steps out (0 = neutral, below zero the car understeers). Rear brake
    /// A locked diff, hard tyres and little downforce loosen it; `drift_quality` rates it.
    pub loose: f32,
    /// How hard the brakes bite (1 = stock): scales the braking deceleration of drivers and AI.
    pub brake: f32,
    /// Multipliers on the design's own springs (see `Car::springs`): how fast the body bobs
    /// (stiffer or lighter is quicker), how soon the bobbing dies away, and how far it moves.
    pub spring_rate: f32,
    pub damping: f32,
    pub bounce: f32,
}

/// How a car's body rides on its springs.
#[derive(Clone, Copy, Debug)]
pub struct Springs {
    /// Natural frequency (rad/s).
    pub rate: f32,
    /// Damping ratio: lower keeps bouncing for longer.
    pub damping: f32,
    /// How hard bumps kick the body and how far it can move (1 = a plain car).
    pub travel: f32,
}

/// Each design's own springs, in `KIND_NAMES` order.
const KIND_SPRINGS: [Springs; KINDS] = [
    // Coupe: a lively all-rounder.
    springs(19.0, 0.16, 1.2),
    // Pickup: long, soft leaf springs that heave slowly and keep on wallowing.
    springs(15.0, 0.13, 1.6),
    // Hatchback: short and perky, it hops about.
    springs(22.0, 0.13, 1.4),
    // Open-wheel: rock hard, only a quick tight shiver.
    springs(28.0, 0.32, 0.6),
    // Muscle: soft and heavy, it floats.
    springs(16.5, 0.15, 1.35),
];

const fn springs(rate: f32, damping: f32, travel: f32) -> Springs {
    Springs {
        rate,
        damping,
        travel,
    }
}

impl Default for Mods {
    fn default() -> Self {
        Mods {
            accel: 1.0,
            top: 1.0,
            turn: 1.0,
            grip: 1.0,
            traction: 0.0,
            armor: 0.0,
            susp: 0.0,
            boost: 0.0,
            nitro: 1.0,
            loose: 0.0,
            brake: 1.0,
            spring_rate: 1.0,
            damping: 1.0,
            bounce: 1.0,
        }
    }
}

/// `Mods::loose` at which a car drifts best, and how far either side of it the drift still holds
/// up (a stock car sits at 0; turning every drift dial to its end gives about 0.8).
pub const DRIFT_SWEET: f32 = 0.5;
pub const DRIFT_WIDTH: f32 = 0.25;

/// Number of things an AI driver can be good or bad at.
pub const ASPECTS: usize = 6;
/// Indices into a driver's skill sheet (`Car::aspects`).
/// Cruising speed on the straights.
pub const PACE: usize = 0;
/// How late the driver dares to brake.
pub const BRAKING: usize = 1;
/// Speed through bends, the racing line and steering precision.
pub const CORNERING: usize = 2;
/// Passing, dodging and staying out of trouble in traffic.
pub const RACECRAFT: usize = 3;
/// Spotting and avoiding puddles and mud.
pub const OFFROAD: usize = 4;
/// Picking the right moment for nitro.
pub const NITRO: usize = 5;
/// Names of the bars `Mods::stats` fills in the shop.
pub const STAT_NAMES: [&str; 8] = [
    "Acceleration",
    "Top speed",
    "Grip",
    "Steering",
    "Toughness",
    "Off-road",
    "Nitro",
    "Drift",
];

impl Mods {
    /// These mods on a car of design `kind`: each body style has its own strengths and weaknesses
    /// (the coupe is the neutral all-rounder).
    pub fn for_kind(mut self, kind: usize) -> Mods {
        match kind {
            // Pickup: heavy and tough, rides rough ground well, but slow.
            1 => {
                self.accel *= 0.90;
                self.top *= 0.94;
                self.armor += 4.0;
                self.susp += 5.0;
                self.traction += 3.0;
                self.loose += 0.05;
            }
            // Hatchback: light and nimble, but short of top speed and fragile.
            2 => {
                self.accel *= 1.10;
                self.top *= 0.92;
                self.turn *= 1.15;
                self.armor -= 2.0;
                self.loose -= 0.05;
            }
            // Open-wheel: quick and glued to the road, but fragile and hates rough ground.
            3 => {
                self.accel *= 1.12;
                self.top *= 1.12;
                self.grip *= 1.25;
                self.turn *= 1.10;
                self.armor -= 4.0;
                self.susp -= 3.0;
                self.loose -= 0.10;
            }
            // Muscle: big engine and a big nitro tank, but a handful in the corners.
            4 => {
                self.accel *= 1.25;
                self.top *= 1.08;
                self.nitro *= 1.25;
                self.grip *= 0.88;
                self.turn *= 0.92;
                self.armor += 2.0;
                // (all that torque through the rear wheels kicks the tail out)
                self.loose += 0.15;
            }
            _ => {}
        }
        self
    }

    /// How well this car holds a drift, 0..=1: best when the tail is loose enough to swing out
    /// and stay out on the power (`loose` near `DRIFT_SWEET`), poor when it grips like a rail
    /// (stock) or spins round at the slightest touch.
    pub fn drift_quality(&self) -> f32 {
        let off = (self.loose - DRIFT_SWEET) / DRIFT_WIDTH;
        (-off * off).exp()
    }

    /// How good the car is at each of `STAT_NAMES`, 0..=1, with the stock car at 0.5 (except
    /// Drift, which is the raw `drift_quality`: a stock car hardly drifts at all).
    pub fn stats(&self) -> [f32; 8] {
        // Scaled so one good part moves its bar about a quarter of the way and a fully built car
        // fills it.
        let at = |v: f32| (0.5 + v).clamp(0.0, 1.0);
        [
            at((self.accel - 1.0) / 0.9),
            at((self.top - 1.0) / 0.5),
            at((self.grip - 1.0) / 1.5),
            at((self.turn - 1.0) / 0.6),
            at(self.armor / 10.0),
            at((self.susp + self.traction) / 16.0),
            at((self.nitro * (1.0 + 0.15 * self.boost) - 1.0) / 2.4),
            self.drift_quality(),
        ]
    }
}

/// The parts fitted to the player's car and how it is tuned. Parts are bought in the shop and
/// kept for good; one option per slot is fitted at a time, and the dials are free. Saved with the
/// career.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tune {
    /// Fitted option (0 = stock) in each slot.
    pub fitted: [u32; SLOTS],
    /// Bit `n` set: option `n` of the slot is owned (bit 0, the stock part, always is).
    pub owned: [u32; SLOTS],
    pub dial: [u32; DIALS],
}

impl Default for Tune {
    fn default() -> Self {
        Tune {
            fitted: [0; SLOTS],
            owned: [1; SLOTS],
            dial: [DIAL_MID; DIALS],
        }
    }
}

impl Tune {
    pub fn to_array(self) -> [u32; TUNE_FIELDS] {
        let mut a = [0; TUNE_FIELDS];
        a[..SLOTS].copy_from_slice(&self.fitted);
        a[SLOTS..2 * SLOTS].copy_from_slice(&self.owned);
        a[2 * SLOTS..].copy_from_slice(&self.dial);
        a
    }

    /// Build from saved numbers, clamping each into range and never fitting a part that isn't owned.
    pub fn from_array(a: [u32; TUNE_FIELDS]) -> Self {
        let mut t = Tune::default();
        for s in 0..SLOTS {
            t.owned[s] = (a[SLOTS + s] & ((1 << OPTIONS) - 1)) | 1;
            let f = a[s].min(OPTIONS as u32 - 1);
            t.fitted[s] = if t.owned[s] >> f & 1 == 1 { f } else { 0 };
        }
        for d in 0..DIALS {
            t.dial[d] = a[2 * SLOTS + d].min(DIAL_MAX);
        }
        t
    }

    pub fn is_owned(&self, slot: usize, option: usize) -> bool {
        self.owned[slot] >> option & 1 == 1
    }

    /// Fit option `option` of `slot` if it is owned; returns whether it was fitted.
    pub fn fit(&mut self, slot: usize, option: usize) -> bool {
        let ok = self.is_owned(slot, option);
        if ok {
            self.fitted[slot] = option as u32;
        }
        ok
    }

    /// Mark a part as bought and fit it.
    pub fn buy(&mut self, slot: usize, option: usize) {
        self.owned[slot] |= 1 << option;
        self.fitted[slot] = option as u32;
    }

    /// Move dial `i` by `dir` steps, stopping at the ends.
    pub fn turn_dial(&mut self, i: usize, dir: i32) {
        self.dial[i] = (self.dial[i] as i32 + dir).clamp(0, DIAL_MAX as i32) as u32;
    }

    /// `mods` on a car of design `kind`.
    pub fn mods_for(&self, kind: usize) -> Mods {
        self.mods().for_kind(kind)
    }

    /// Everything the fitted parts and dial settings do to the car's performance.
    pub fn mods(&self) -> Mods {
        let mut m = Mods::default();
        // Stock parts are the weak baseline. Every bought part is a big step up in what it is for
        // (much larger than a dial step), with a smaller cost elsewhere, so a car that has been to
        // the shop is clearly quicker than a stock one and tuning only fine-trims the result.
        match self.fitted[0] {
            1 => {
                m.top *= 1.30;
                m.accel *= 0.95;
            }
            2 => {
                m.accel *= 1.45;
                m.top *= 1.22;
                m.nitro *= 0.7;
            }
            _ => {}
        }
        match self.fitted[1] {
            1 => {
                m.traction += 7.0;
                m.grip *= 0.93;
                m.loose += 0.05;
            }
            2 => {
                m.grip *= 1.50;
                m.turn *= 1.10;
                m.traction -= 3.0;
                m.loose -= 0.12;
            }
            _ => {}
        }
        match self.fitted[2] {
            1 => {
                m.susp += 7.0;
                m.turn *= 0.96;
            }
            2 => {
                m.turn *= 1.18;
                m.grip *= 1.10;
                m.susp -= 2.0;
                m.loose += 0.05;
            }
            _ => {}
        }
        match self.fitted[3] {
            1 => {
                m.grip *= 1.28;
                m.top *= 0.97;
                m.loose -= 0.05;
            }
            2 => {
                m.grip *= 1.55;
                m.turn *= 1.10;
                m.top *= 0.92;
                m.loose -= 0.10;
            }
            _ => {}
        }
        match self.fitted[4] {
            1 => {
                m.accel *= 1.32;
                m.top *= 1.04;
                m.armor -= 3.0;
            }
            2 => {
                m.armor += 6.0;
                m.accel *= 0.92;
            }
            _ => {}
        }
        match self.fitted[5] {
            1 => m.nitro *= 2.4,
            2 => {
                m.boost += 8.0;
                m.nitro *= 0.8;
            }
            _ => {}
        }
        // Dials: each step away from the middle trades one strength for another.
        let d = |i: usize| self.dial[i] as f32 - DIAL_MID as f32;
        m.accel *= 1.0 - 0.07 * d(0);
        m.top *= 1.0 + 0.035 * d(0);
        m.grip *= 1.0 + 0.05 * d(1);
        m.top *= 1.0 - 0.02 * d(1);
        m.turn *= 1.0 + 0.06 * d(2);
        m.grip *= 1.0 - 0.04 * d(2);
        // Tyre pressure: soft tyres bite on loose ground, hard ones are quicker and sharper.
        m.traction -= 0.8 * d(3);
        m.top *= 1.0 + 0.015 * d(3);
        m.grip *= 1.0 + 0.02 * d(3);
        // Ride height: low is slippery-fast on the road, high rides out verges, mud and water.
        m.susp += 0.8 * d(4);
        m.top *= 1.0 - 0.02 * d(4);
        m.grip *= 1.0 - 0.025 * d(4);
        // Brake strength: strong brakes shorten stopping distances but weigh the car down.
        m.brake *= 1.0 + 0.06 * d(5);
        m.accel *= 1.0 - 0.008 * d(5);
        // Differential: locked gets the power down on slippery ground but pushes wide.
        m.traction += 0.8 * d(6);
        m.accel *= 1.0 + 0.02 * d(6);
        m.turn *= 1.0 - 0.03 * d(6);
        // Drift balance: a locked diff, hard tyres, little downforce and sharp steering all let
        // the tail swing out. Every dial helps, but only a car set up near `DRIFT_SWEET` holds
        // a drift well; past it the car spins.
        m.loose += 0.16 * d(6) + 0.04 * d(3) - 0.04 * d(1) + 0.03 * d(2);
        self.tune_springs(&mut m);
        m
    }

    /// What the parts and dials do to how the body bounces.
    fn tune_springs(&self, m: &mut Mods) {
        // (spring rate, damping, bounce) multipliers.
        let mut fit = |(rate, damping, bounce): (f32, f32, f32)| {
            m.spring_rate *= rate;
            m.damping *= damping;
            m.bounce *= bounce;
        };
        match self.fitted[1] {
            1 => fit((0.95, 0.90, 1.12)), // Off-road: tall, springy tyres
            2 => fit((1.06, 1.05, 0.90)), // Slicks
            _ => {}
        }
        match self.fitted[2] {
            1 => fit((0.84, 1.15, 1.35)), // Rally: long, soft travel
            2 => fit((1.28, 1.60, 0.65)), // Sport: stiff and well damped
            _ => {}
        }
        match self.fitted[3] {
            1 => fit((1.02, 1.05, 0.95)), // Spoiler: the air presses the body down
            2 => fit((1.05, 1.12, 0.86)), // Big Wing
            _ => {}
        }
        match self.fitted[4] {
            1 => fit((1.12, 0.85, 1.12)), // Lightweight: little weight to settle it
            2 => fit((0.90, 1.00, 0.92)), // Roll Cage: heavy and slow to move
            _ => {}
        }
        let d = |i: usize| self.dial[i] as f32 - DIAL_MID as f32;
        // Downforce holds the body down.
        fit((1.0 + 0.01 * d(1), 1.0 + 0.04 * d(1), 1.0 - 0.04 * d(1)));
        // Hard tyres pass every bump on to the body.
        fit((1.0 + 0.025 * d(3), 1.0 - 0.03 * d(3), 1.0 + 0.035 * d(3)));
        // A high car has soft, long travel; a low one is stiff and tied down.
        fit((1.0 - 0.05 * d(4), 1.0 - 0.06 * d(4), 1.0 + 0.10 * d(4)));
    }

    /// The add-ons the fitted parts show on the car.
    pub fn look(&self) -> Look {
        let f = self.fitted.map(|n| n as usize);
        // Every bought part shows: the pricier option of a slot shows more.
        Look {
            accel: [0, 2, 5][f[0]],
            top_speed: [0, 2, 5][f[3]],
            tires: [0, 3, 4][f[1]],
            nitro: [0, 4, 2][f[5]],
            suspension: [0, 4, 0][f[2]],
            armor: [0, 0, 4][f[4]],
            boost: [0, 0, 5][f[5]],
            traction: [0, 3, 0][f[1]],
            lowered: [0, 0, 2][f[2]],
            light: [0, 1, 0][f[4]],
            engine: f[0] as u32,
        }
    }

    /// Change a car that is already driving to this tune, keeping its nitro tank as full as it
    /// was. Everything takes effect at once, mid-corner if need be.
    pub fn retune(&self, car: &mut Car) {
        let fill = car.nitro_fuel / car.nitro_capacity().max(0.01);
        car.mods = self.mods_for(car.kind);
        car.look = self.look();
        car.nitro_fuel = fill * car.nitro_capacity();
    }

    /// Give `car` this tune (call on a fresh car: it also resets the nitro tank to the right size).
    pub fn apply(&self, car: &mut Car) {
        car.mods = self.mods_for(car.kind);
        car.look = self.look();
        car.nitro_fuel = car.nitro_capacity();
    }
}

/// Paint choices for the body and the stripes, as (name, colour).
pub const PAINTS: [(&str, Color); 10] = [
    ("Green", GREEN),
    ("Red", RED),
    ("Blue", BLUE),
    ("Yellow", YELLOW),
    ("Orange", ORANGE),
    ("Purple", Color::new(0.62, 0.30, 0.92, 1.0)),
    ("Pink", Color::new(1.0, 0.42, 0.72, 1.0)),
    ("White", WHITE),
    ("Black", Color::new(0.13, 0.13, 0.15, 1.0)),
    ("Silver", Color::new(0.70, 0.72, 0.78, 1.0)),
];

/// Names of the car designs (see `model`), in order.
pub const KIND_NAMES: [&str; KINDS] = ["Coupe", "Pickup", "Hatchback", "Open-wheel", "Muscle"];

/// What each design is like to drive, shown where cars are bought (see `Mods::for_kind`).
pub const KIND_INFO: [&str; KINDS] = [
    "The all-rounder: no weaknesses, nothing special. A good first car.",
    "Heavy and tough, it shrugs off hits and rough ground, but is slow off the line.",
    "Light and nimble in the corners and quick away, but short of top speed and fragile.",
    "Very fast and glued to the road, but fragile and hates mud, water and verges.",
    "A huge engine and a big nitro tank, but a handful in the corners.",
];

/// What a new car of each design costs in a career, in `KIND_NAMES` order. Parts bought for one
/// car stay with it.
pub const CAR_PRICES: [u32; KINDS] = [1800, 1500, 1200, 2800, 2200];

/// Cash a new career starts with: enough for any of the cheaper cars and a part or two.
pub const START_CASH: u32 = 2500;

/// Stripe designs down the bodywork as (name, [(centre across, half width)]); mirrored stripes
/// are listed once per side.
pub const STRIPES: [(&str, &[(f32, f32)]); 5] = [
    ("None", &[]),
    ("Single", &[(0.0, 2.0)]),
    ("GT Twin", &[(-2.7, 1.3), (2.7, 1.3)]),
    ("Racing", &[(0.0, 1.2), (-3.9, 0.5), (3.9, 0.5)]),
    ("Rally", &[(-5.4, 0.8), (5.4, 0.8)]),
];

/// Side logos: names, in the order of `logo_polys`.
pub const LOGOS: [&str; 7] = [
    "None", "Roundel", "Star", "Bolt", "Diamond", "Chevron", "Checker",
];

/// The outline of logo `i` as flat polygons in a -1..1 square (u along the car, v up).
fn logo_polys(i: usize) -> Vec<Vec<(f32, f32)>> {
    let fan = |n: usize, r: &dyn Fn(usize) -> f32| -> Vec<Vec<(f32, f32)>> {
        let at = |k: usize| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU + std::f32::consts::FRAC_PI_2;
            (r(k) * a.cos(), r(k) * a.sin())
        };
        (0..n).map(|k| vec![(0.0, 0.0), at(k), at(k + 1)]).collect()
    };
    match i {
        1 => fan(16, &|_| 1.0),
        2 => fan(10, &|k| if k % 2 == 0 { 1.0 } else { 0.45 }),
        3 => {
            let p = [
                (0.35, 1.0),
                (-0.5, -0.05),
                (-0.02, -0.05),
                (-0.35, -1.0),
                (0.5, 0.1),
                (0.02, 0.1),
            ];
            [[0, 1, 2], [0, 2, 5], [5, 2, 3], [5, 3, 4]]
                .iter()
                .map(|t| t.iter().map(|&k| p[k]).collect())
                .collect()
        }
        4 => vec![vec![(0.0, 1.0), (0.7, 0.0), (0.0, -1.0), (-0.7, 0.0)]],
        5 => vec![
            vec![(-0.6, 1.0), (0.0, 1.0), (0.6, 0.0), (0.0, 0.0)],
            vec![(0.0, 0.0), (0.6, 0.0), (0.0, -1.0), (-0.6, -1.0)],
        ],
        6 => vec![
            vec![(-0.95, 0.0), (0.0, 0.0), (0.0, 0.95), (-0.95, 0.95)],
            vec![(0.0, -0.95), (0.95, -0.95), (0.95, 0.0), (0.0, 0.0)],
        ],
        _ => vec![],
    }
}

/// How the player's car looks, as indices into `KIND_NAMES`, `PAINTS`, `STRIPES`, `PAINTS` again
/// (for the stripes), `LOGOS` and `PAINTS` once more (for the logo). Chosen at the start of a
/// career and saved with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Livery {
    pub kind: usize,
    pub paint: usize,
    pub stripe: usize,
    pub stripe_paint: usize,
    pub logo: usize,
    pub logo_paint: usize,
}

/// Number of fields in a `Livery`.
pub const LIVERY_FIELDS: usize = 6;

impl Livery {
    /// Number of choices in each field, in field order.
    pub const COUNTS: [usize; LIVERY_FIELDS] = [
        KINDS,
        PAINTS.len(),
        STRIPES.len(),
        PAINTS.len(),
        LOGOS.len(),
        PAINTS.len(),
    ];

    pub fn to_array(self) -> [u32; LIVERY_FIELDS] {
        [
            self.kind,
            self.paint,
            self.stripe,
            self.stripe_paint,
            self.logo,
            self.logo_paint,
        ]
        .map(|n| n as u32)
    }

    /// Build from saved numbers, clamping each into range.
    pub fn from_array(a: [u32; LIVERY_FIELDS]) -> Self {
        let f = |i: usize| (a[i] as usize).min(Self::COUNTS[i] - 1);
        Livery {
            kind: f(0),
            paint: f(1),
            stripe: f(2),
            stripe_paint: f(3),
            logo: f(4),
            logo_paint: f(5),
        }
    }

    /// Step field `i` by `dir` (+1 or -1), wrapping round.
    pub fn step(&mut self, i: usize, dir: i32) {
        let n = Self::COUNTS[i] as i32;
        let mut a = self.to_array();
        a[i] = (a[i] as i32 + dir).rem_euclid(n) as u32;
        *self = Livery::from_array(a);
    }

    pub fn color(&self) -> Color {
        PAINTS[self.paint].1
    }

    /// Give `car` this look.
    pub fn apply(&self, car: &mut Car) {
        car.color = self.color();
        car.kind = self.kind;
        car.stripe = self.stripe;
        car.stripe_color = PAINTS[self.stripe_paint].1;
        car.logo = self.logo;
        car.logo_color = PAINTS[self.logo_paint].1;
    }
}

/// How an AI driver likes to race. It changes the driver's habits, never the car: skill still
/// decides how well they drive overall.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Personality {
    /// No quirks: a tidy, middle-of-the-road driver (the autopilot).
    #[default]
    Steady,
    /// Brakes late, ploughs through puddles, rams anyone in front and lights nitro at every chance.
    Madman,
    /// Smooth and precise: a clean racing line, overtakes cleanly and saves nitro for long straights.
    Hurricane,
    /// Defensive: cautious in the bends, weaves to block cars behind and hoards nitro for the last lap.
    Jammin,
}

/// The habits behind a personality, as multipliers on the AI's normal behaviour.
struct Traits {
    /// Corner speed and how hard the driver expects to brake (above 1 = later braking).
    brave: f32,
    /// How much the driver cuts to the inside of bends.
    line: f32,
    /// How hard the driver steers round puddles and mud.
    hazard: f32,
    /// How much the driver steers round cars ahead (negative: aims at them).
    pass: f32,
    /// How much the driver moves across to block cars catching up from behind.
    block: f32,
    /// Twitchy steering: extra wander and sharper reactions.
    twitch: f32,
    /// Road needed ahead before using nitro (as a multiple of the normal amount).
    nitro_reach: f32,
    /// Keep the nitro until the final lap.
    hoard: bool,
    /// Boost into cars just ahead to knock them aside.
    ram: bool,
}

impl Personality {
    fn traits(self) -> Traits {
        let t = Traits {
            brave: 1.0,
            line: 1.0,
            hazard: 1.0,
            pass: 1.0,
            block: 0.0,
            twitch: 0.0,
            nitro_reach: 1.0,
            hoard: false,
            ram: false,
        };
        match self {
            Personality::Steady => t,
            Personality::Madman => Traits {
                brave: 1.2,
                line: 0.4,
                hazard: 0.25,
                pass: -2.5,
                ram: true,
                twitch: 0.2,
                nitro_reach: 0.5,
                ..t
            },
            Personality::Hurricane => Traits {
                brave: 1.05,
                line: 1.6,
                hazard: 1.2,
                pass: 1.4,
                nitro_reach: 1.6,
                ..t
            },
            Personality::Jammin => Traits {
                brave: 0.9,
                line: 0.8,
                hazard: 1.6,
                pass: 0.6,
                block: 1.3,
                hoard: true,
                ..t
            },
        }
    }
}

/// What the AI driver does with the controls this frame.
pub struct AiInput {
    pub throttle: f32,
    pub steer: f32,
    pub brake: bool,
    pub nitro: bool,
}

pub struct Car {
    pub pos: Vec2,
    pub angle: f32,
    pub speed: f32,
    pub color: Color,
    pub is_player: bool,
    pub look: Look,
    /// Effect of the fitted parts and tuning dials (neutral for the rivals).
    pub mods: Mods,
    /// Next waypoint index to reach. Reaching waypoint 0 completes a lap.
    pub next_wp: usize,
    /// How long the car has been driving against the flow of the circuit (builds up and fades).
    pub wrong_way_t: f32,
    pub lap: u32,
    pub place: Option<usize>, // 1-based finishing position
    /// Nitro left, in seconds of burn. Only drains while the boost is being held.
    pub nitro_fuel: f32,
    /// Nonzero while boosting this frame (also set by the shop to show off the flame).
    pub nitro_timer: f32,
    /// Whether the boost was on in the last update (what the flame and sparks follow).
    pub boosting: bool,
    /// Height of the car's wheels, its vertical speed, and whether it is off the ground.
    pub z: f32,
    pub vz: f32,
    pub air: bool,
    /// Which car design to draw (0..KINDS).
    pub kind: usize,
    /// Sideways drift from knocks (px/s) and spin from off-centre hits (rad/s).
    pub knock: Vec2,
    /// In reverse gear: `speed` may be negative (down to `-crate::tuning::reverse_max()`) until the car stops.
    pub reversing: bool,
    pub spin: f32,
    /// Last steering input, where the rear wheels were last frame (for tyre tracks), and whether
    /// the car just landed from a jump.
    pub steer: f32,
    /// 0..1, how hard the car is accelerating right now (throttle down and gaining speed),
    /// eased so it swells and fades smoothly. The turbo whistle follows it.
    pub spool: f32,
    /// Throttle in the last update, to catch the moment the driver lifts off.
    pub last_throttle: f32,
    /// Seconds left of the overrun after lifting off at speed: while it lasts, a race engine
    /// pops and bangs out of the exhaust (`backfire`).
    pub burble: f32,
    pub trail: Option<[Vec2; 2]>,
    pub landed: bool,
    /// Brake held by a human driver this frame. Stabbing it while steering at speed flicks the
    /// tail out into a drift (the AI brakes through `brake` alone and never flicks).
    pub handbrake: bool,
    /// Whether `handbrake` was held in the last update (a flick needs a fresh press).
    handbrake_was: bool,
    /// 0..1, how hard the car is drifting right now (eased). Smoke, tyre marks and the HUD use it.
    pub drift: f32,
    /// Seconds into the current drift, and the nitro (seconds of burn) it has earned so far.
    pub drift_t: f32,
    pub drift_gain: f32,
    /// Nitro (seconds of burn) earned in the current jump, and seconds left to show it on screen.
    pub air_gain: f32,
    pub air_show: f32,
    /// How hard the car struck a barrier in the last update (px/s into the wall; 0 if it did not).
    pub wall_hit: f32,
    /// Speed (px/s) while the car was touching a barrier in the last update, 0 if it was clear of it.
    /// Drives the wall-scrape loop.
    pub wall_rub: f32,
    /// How the body is tipped, as slopes (height per pixel): nose up along the car, and right
    /// side up across it. Eased towards the road under the wheels so the car tilts smoothly.
    pub pitch: f32,
    pub roll: f32,
    /// Extra tip from stones and kerbs under the wheels (same units as `pitch` / `roll`). Only
    /// drawn: the physics ground has no stones, so this never changes how the car drives.
    pub rock_pitch: f32,
    pub rock_roll: f32,
    /// The road segment the car is on (see `Track::follow`); None until first placed.
    pub seg: Option<usize>,
    /// AI driver skill, 0 (easy) ..= 1 (expert). Sets pace, steering sharpness and nitro use.
    pub skill: f32,
    /// A driver's skill in each part of driving (`PACE`..`NITRO`), or `None` to use `skill` for all.
    pub aspects: Option<[f32; ASPECTS]>,
    /// AI driving style (see `Personality`).
    pub personality: Personality,
    /// Suspension travel: how far the body rides above its rest height on the wheels (px, up is
    /// positive), plus the extra nose-up and right-side-up tilt of the body over the wheels, each
    /// with its rate of change. Bumps, landings and knocks set these bouncing.
    pub bounce: f32,
    pub bounce_v: f32,
    /// Height of the stones under the car last frame (a rise in it jolts the body).
    stone_h: f32,
    pub bob_pitch: f32,
    pub bob_pitch_v: f32,
    pub bob_roll: f32,
    pub bob_roll_v: f32,
    /// How deep the car has sunk into soft ground (snow, sand, mud...), in pixels; eased by `Fx`.
    pub wallow: f32,
    /// How caked in mud the car is (0 clean .. 1 filthy). Builds up in mud, dirt and behind
    /// cars throwing it up; puddles wash it off (see `Fx::update`).
    pub dirt: f32,
    /// Colour of the grime on the car (rgb): dark brown for mud, lighter tan for murky water.
    pub stain: (f32, f32, f32),
    /// Stripe design (index into `STRIPES`) and its colour.
    pub stripe: usize,
    pub stripe_color: Color,
    /// Side logo (index into `LOGOS`) and its colour.
    pub logo: usize,
    pub logo_color: Color,
}

/// Colour of mud caked on a car.
pub const MUD_STAIN: (f32, f32, f32) = (0.30, 0.21, 0.12);

/// Longest physics step (s): slower frames are split up so the car behaves the same at any rate.
const MAX_STEP: f32 = 1.0 / 60.0;
// The grip, jump, wall and gravity numbers live in `tuning.rs` so they can be tweaked live.

/// Wrap an angle into -PI..=PI.
fn wrap_angle(mut a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}

/// `x` shrunk towards zero by `by` (but not past it).
fn shrink(x: Vec2, by: f32) -> Vec2 {
    let len = x.length();
    if len <= by {
        Vec2::ZERO
    } else {
        x * (1.0 - by / len)
    }
}

impl Car {
    pub fn new(pos: Vec2, angle: f32, color: Color, is_player: bool) -> Self {
        Car {
            pos,
            angle,
            speed: 0.0,
            color,
            is_player,
            look: Look::default(),
            mods: Mods::default(),
            next_wp: 1,
            wrong_way_t: 0.0,
            lap: 0,
            place: None,
            nitro_fuel: 3.0 * 1.5,
            nitro_timer: 0.0,
            boosting: false,
            z: 0.0,
            vz: 0.0,
            air: false,
            kind: 0,
            knock: Vec2::ZERO,
            reversing: false,
            spin: 0.0,
            steer: 0.0,
            spool: 0.0,
            last_throttle: 0.0,
            burble: 0.0,
            trail: None,
            landed: false,
            handbrake: false,
            handbrake_was: false,
            drift: 0.0,
            drift_t: 0.0,
            drift_gain: 0.0,
            air_gain: 0.0,
            air_show: 0.0,
            wall_hit: 0.0,
            wall_rub: 0.0,
            pitch: 0.0,
            roll: 0.0,
            rock_pitch: 0.0,
            rock_roll: 0.0,
            seg: None,
            skill: 1.0,
            aspects: None,
            personality: Personality::Steady,
            bounce: 0.0,
            bounce_v: 0.0,
            stone_h: 0.0,
            bob_pitch: 0.0,
            bob_pitch_v: 0.0,
            bob_roll: 0.0,
            bob_roll_v: 0.0,
            wallow: 0.0,
            dirt: 0.0,
            stain: MUD_STAIN,
            stripe: 0,
            stripe_color: WHITE,
            logo: 0,
            logo_color: WHITE,
        }
    }

    fn accel(&self) -> f32 {
        125.0 * self.mods.accel
    }
    /// Traction levels: whatever tyres and settings add or take away. Below zero (slicks) loose
    /// ground is worse than on stock tyres.
    fn traction(&self) -> f32 {
        self.mods.traction.clamp(-3.0, 8.0)
    }
    /// Armour levels from the body parts. Below zero (lightweight body) knocks hurt more.
    fn armor_level(&self) -> f32 {
        self.mods.armor.clamp(-3.0, 6.0)
    }
    /// How this car's body rides: its design's springs as changed by the parts and dials.
    pub fn springs(&self) -> Springs {
        let base = KIND_SPRINGS[self.kind % KINDS];
        Springs {
            rate: (base.rate * self.mods.spring_rate).clamp(11.0, 40.0),
            damping: (base.damping * self.mods.damping).clamp(0.08, 0.6),
            travel: (base.travel * self.mods.bounce).clamp(0.2, 2.4) * crate::tuning::body_bounce(),
        }
    }
    /// Suspension levels. Below zero (lowered sport springs) rough ground slows the car more.
    fn susp_level(&self) -> f32 {
        self.mods.susp.clamp(-2.0, 8.0)
    }
    /// Pitch of this car's barrier knocks: a roll cage clunks deep and heavy, a lightweight
    /// body rattles thin and high.
    pub fn crash_tone(&self) -> f32 {
        (1.0 - 0.03 * self.armor_level()).clamp(0.85, 1.15)
    }
    /// (pitch, loudness) of touching down after a jump: raised rally springs soak it up in a
    /// soft low thud, lowered sport springs bang down hard.
    pub fn landing_tone(&self) -> (f32, f32) {
        let s = self.susp_level();
        (
            (1.0 - 0.025 * s).clamp(0.88, 1.1),
            (1.0 - 0.04 * s).clamp(0.8, 1.15),
        )
    }
    /// (pitch, loudness) of the nitro whoosh: a hotter mix fires sharper and louder.
    pub fn nitro_tone(&self) -> (f32, f32) {
        let hot = (self.mods.boost / 5.0).clamp(0.0, 1.0);
        (1.0 + 0.12 * hot, 1.0 + 0.25 * hot)
    }
    /// Whether a backfire pops this frame. `roll` is a fresh random 0..1. Pops come thick just
    /// after lifting off and thin out as the overrun dies away, at irregular gaps.
    pub fn backfire(&self, dt: f32, roll: f32) -> bool {
        let left = self.burble / BURBLE_SECS;
        self.burble > 0.0 && roll < 7.0 * left * left * dt
    }

    /// How loud the engine is relative to a stock one (a race engine is louder).
    pub fn engine_loudness(&self) -> f32 {
        [1.0, 1.03, 1.12][self.look.engine.min(2) as usize]
    }

    /// Fuel in a full nitro tank, in seconds.
    pub fn nitro_capacity(&self) -> f32 {
        3.0 * self.nitro_per_charge() * self.mods.nitro
    }
    /// 0..1: how much power the wheels put down (acceleration and top speed upgrades, and a
    /// burst of nitro). A stronger car digs in harder and throws more behind it.
    pub fn power(&self) -> f32 {
        let lv = ((self.mods.accel - 1.0) / 0.6 + (self.mods.top - 1.0) / 0.3) / 2.0;
        (0.3 + 0.7 * lv.clamp(0.0, 1.0) + if self.boosting { 0.3 } else { 0.0 }).min(1.0)
    }
    pub fn top_speed(&self) -> f32 {
        200.0 * self.mods.top
    }
    fn turn_rate(&self) -> f32 {
        2.6 * self.mods.turn
    }

    /// Where the car is going, including any drift from being knocked.
    pub fn velocity(&self) -> Vec2 {
        vec2(self.angle.cos(), self.angle.sin()) * self.speed + self.knock
    }

    /// Set the car moving at `v`: the part along its heading is its speed (never backwards),
    /// the rest is sideways (or backwards) slide.
    fn set_velocity(&mut self, v: Vec2) {
        let f = vec2(self.angle.cos(), self.angle.sin());
        let min = if self.reversing {
            -crate::tuning::reverse_max()
        } else {
            0.0
        };
        self.speed = v.dot(f).max(min);
        self.knock = v - f * self.speed;
    }

    /// Change the car's velocity by `dv` from a hit at world point `at`. The part along the car's
    /// heading changes its speed; the rest becomes sideways drift. Off-centre hits add spin.
    pub fn shove(&mut self, dv: Vec2, at: Vec2) {
        let f = vec2(self.angle.cos(), self.angle.sin());
        let dv = dv / (1.0 + 0.15 * self.armor_level());
        self.set_velocity(self.velocity() + dv);
        let r = at - self.pos;
        self.spin = (self.spin + (r.x * dv.y - r.y * dv.x) * 0.04).clamp(-3.0, 3.0);
        // A knock jolts the body on its springs: it dips and rocks away from the hit.
        let hit = dv.length() * self.springs().travel;
        let side = vec2(-f.y, f.x);
        let dir = r.normalize_or_zero();
        self.bounce_v -= hit * 0.12;
        self.bob_roll_v += dir.dot(side) * hit * 0.006;
        self.bob_pitch_v += dir.dot(f) * hit * 0.006;
    }

    /// Gear (1..=5) the gearbox would be in: same five-gear model as the engine sound.
    pub fn gear(&self) -> u32 {
        let f = (self.speed / self.top_speed()).clamp(0.0, 1.5);
        ((f * 5.0).min(4.999) as u32 + 1).min(5)
    }

    /// Seconds of nitro one full "charge" holds.
    fn nitro_per_charge(&self) -> f32 {
        1.5 + 0.25 * self.mods.boost
    }

    /// Nitro left, in charges (used by the tests; the HUD shows a bar).
    #[cfg(test)]
    pub fn nitro_charges(&self) -> f32 {
        self.nitro_fuel / self.nitro_per_charge()
    }

    /// Boost for this frame, burning fuel; call every frame the button is held. Returns false when empty.
    pub fn burn_nitro(&mut self, dt: f32) -> bool {
        if self.nitro_fuel <= 0.0 {
            return false;
        }
        self.nitro_fuel = (self.nitro_fuel - dt).max(0.0);
        self.nitro_timer = dt.max(1e-4);
        true
    }

    /// Apply the brakes for one frame (no effect while airborne).
    pub fn brake(&mut self, dt: f32) {
        if !self.air {
            self.speed = (self.speed - 400.0 * self.mods.brake * dt).max(0.0);
        }
    }

    /// Back up for one frame (player holding Down once stopped); no effect while airborne.
    pub fn reverse(&mut self, dt: f32) {
        if !self.air {
            self.reversing = true;
            self.speed = (self.speed - 300.0 * dt).max(-crate::tuning::reverse_max());
        }
    }

    /// throttle in 0..=1, steer in -1..=1 (positive turns clockwise on screen).
    /// Long frames are run as several shorter physics steps.
    pub fn update(&mut self, dt: f32, throttle: f32, steer: f32, track: &Track) {
        let n = (dt / MAX_STEP).ceil().max(1.0);
        let h = dt / n;
        let (mut landed, mut wall_hit, mut wall_rub) = (false, 0.0f32, 0.0f32);
        let speed_before = self.speed;
        self.flick(steer);
        let mut drifting = 0.0f32;
        for _ in 0..n as usize {
            drifting += self.step(h, throttle, steer, track) / n;
            landed |= self.landed;
            wall_hit = wall_hit.max(self.wall_hit);
            wall_rub = wall_rub.max(self.wall_rub);
        }
        // The drift meter swells quickly and dies away a little slower, so a drift that
        // wobbles for a frame does not flicker the smoke or the HUD.
        let rate = if drifting > self.drift { 10.0 } else { 4.0 };
        self.drift += (drifting - self.drift) * (1.0 - (-rate * dt).exp());
        if drifting > 0.0 {
            self.drift_t += dt;
        } else if self.drift < 0.05 {
            self.drift_t = 0.0;
            self.drift_gain = 0.0;
        }
        // Accelerating: foot down, wheels on the ground and the speed climbing (not already held
        // at top speed). The target follows how hard the car is pulling rather than switching on
        // and off, and the spool winds up slowly (turbo lag) and runs down a bit quicker, so it
        // never jumps in steps when the pull flickers from frame to frame.
        let pull = if dt > 0.0 && !self.air {
            ((self.speed - speed_before) / dt / 60.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target = throttle.clamp(0.0, 1.0) * pull;
        let rate = if target > self.spool { 1.5 } else { 3.0 };
        self.spool += (target - self.spool) * (1.0 - (-rate * dt).exp());
        // Overrun: a race engine lifted off at speed burbles and pops for a moment; back on
        // the throttle cuts it.
        let lifted = self.last_throttle > 0.5 && throttle < 0.2;
        if self.look.engine == 2 && lifted && self.speed > 0.45 * self.top_speed() {
            self.burble = BURBLE_SECS;
        } else if throttle > 0.5 {
            self.burble = 0.0;
        }
        self.burble = (self.burble - dt).max(0.0);
        self.last_throttle = throttle;
        self.landed = landed;
        self.wall_hit = wall_hit;
        self.wall_rub = wall_rub;
    }

    /// A fresh stab of the brake while steering hard at speed throws the tail out: the body
    /// swings round into the turn while the momentum carries on, starting a drift. A loose car
    /// swings further.
    fn flick(&mut self, steer: f32) {
        let fresh = self.handbrake && !self.handbrake_was;
        self.handbrake_was = self.handbrake;
        if fresh && !self.air && steer.abs() > 0.3 && self.speed > crate::tuning::drift_min_speed()
        {
            let kick = crate::tuning::drift_flick() * (1.0 + self.mods.loose.clamp(-0.5, 1.0));
            self.spin = (self.spin + steer.signum() * kick).clamp(-3.0, 3.0);
        }
    }

    /// One physics step of `update`. Returns how hard the car is drifting (0..1).
    fn step(&mut self, dt: f32, throttle: f32, steer: f32, track: &Track) -> f32 {
        let speed_before = self.speed;
        let angle_before = self.angle;
        let boosting = self.nitro_timer > 0.0;
        self.boosting = boosting;
        self.nitro_timer = (self.nitro_timer - dt).max(0.0);

        // Every car obeys the same physics: only its parts change how it performs.
        let mut top = self.top_speed();
        let mut acc = self.accel();
        if boosting {
            top *= 1.4 + 0.05 * self.mods.boost;
            acc *= 2.5;
        }
        let susp = self.susp_level();
        let trac = self.traction();
        let (surf_top, surf_acc, surf_grip) = track.surface_at(self.pos).handling();
        // Traction pulls slippery surfaces towards full grip and acceleration.
        let mut surf_grip = surf_grip + (1.0 - surf_grip).max(0.0) * 0.12 * trac;
        let surf_acc = surf_acc + (1.0 - surf_acc).max(0.0) * 0.12 * trac;
        if !self.air && track.in_puddle(self.pos) {
            // Wading through water: a shallow film hardly matters, a deep pool drags.
            let d = track.puddle_depth(self.pos);
            top *= 1.0 - (1.0 - (0.7 + 0.05 * susp).min(1.0)) * d;
            surf_grip *= 1.0 - 0.4 * d;
        }
        if !self.air && track.in_mud(self.pos) {
            // Thick mud drags hardest; soupy mud is slippery instead.
            let liq = track.mud_liquidity(self.pos);
            // A shallow film or hard crust of mud barely affects the car at all.
            let soft = 1.0 - track.mud_firm(self.pos);
            let drag = (1.0 - (0.6 + 0.07 * susp).min(1.0)) * soft;
            top *= 1.0 - drag * (1.0 - 0.45 * liq);
            acc *= 1.0 - 0.3 * soft * (1.0 - 0.4 * liq);
            surf_grip *= 1.0 - 0.25 * soft * (0.5 + 0.5 * liq);
        }
        top *= surf_top;
        acc *= surf_acc;
        if !track.on_track(self.pos) {
            top *= 0.45 + 0.08 * susp; // verge drag
        }
        if !self.air && track.kerb_height(self.pos) > 0.5 {
            // Riding up on a raised kerb: a bit slower (better suspension copes a little better).
            top *= (0.78 + 0.03 * susp).min(0.95);
        }

        let facing = vec2(self.angle.cos(), self.angle.sin());
        let seg = track.follow(self.pos, self.seg, facing);
        let ground_before = track.height_on(self.pos, seg);
        // Hills: climbing slows the car, rolling downhill speeds it up.
        let heading = facing;
        let slope = track.slope_at(self.pos, heading).clamp(-0.5, 0.5);
        // Jump ramps, dirt lumps and rolling mounds never rob the car of speed.
        let launch = track.on_ramp(self.pos, seg)
            || track.on_lump(self.pos)
            || track.on_rolling(self.pos, seg);
        if !self.air && slope > 0.0 && !launch {
            // A steep climb makes the engine labour: less pull and a lower top speed, softened
            // by good traction and engine upgrades.
            let strain = (slope * 1.6 * (1.0 - 0.1 * trac).max(0.6)).min(0.45);
            acc *= 1.0 - strain;
            top *= 1.0 - strain * 0.5;
        }
        if !self.air {
            if self.speed > top {
                self.speed -= 300.0 * dt;
            } else {
                self.speed += acc * throttle * dt;
            }
            // Coast friction pulls the speed (either direction) towards zero.
            let friction = 60.0 * dt * (1.0 - throttle);
            self.speed = if self.speed > 0.0 {
                (self.speed - friction).max(0.0)
            } else {
                (self.speed + friction).min(0.0)
            };
            let min = if self.reversing {
                -crate::tuning::reverse_max()
            } else {
                0.0
            };
            self.speed = self.speed.max(min);

            // Gravity along the slope (computed above): climbing slows the car, downhill speeds it.
            // A car crawling up a climb (say after a knock) can always pull away in first gear,
            // even on soft ground, rather than sitting stuck on the slope.
            let hill = if slope > 0.0 && launch {
                // A jump ramp or mound must not rob the car of the speed it needs to clear it.
                0.0
            } else if slope > 0.0 {
                (1.0 - 0.3 * trac).max(0.4) * (self.speed.max(0.0) / 40.0).min(1.0)
            } else {
                1.0
            };
            self.speed = (self.speed - slope * hill * GRAVITY * dt).max(min);
        }

        // Steering turns the body; the car's momentum only follows as far as the tyres can push
        // it round. No steering or grip while in the air.
        let v = self.velocity();
        let grip = if self.air {
            0.0
        } else {
            (self.speed.abs() / 80.0).clamp(0.0, 1.0) * surf_grip
        };
        // Backing up, the wheel works the other way round.
        let steer_dir = if self.speed < 0.0 { -1.0 } else { 1.0 };
        // Slippery ground: the wheel still swings the nose round, but the tyres cannot hold the
        // line, so the tail steps out (a little less with better traction).
        let slide = track.surface_at(self.pos).slide() * (1.0 - 0.1 * trac).max(0.3);
        self.angle += steer
            * steer_dir
            * self.turn_rate()
            * grip
            * (1.0 + crate::tuning::slide_turn() * slide)
            * dt;
        self.steer = steer;
        if self.air {
            self.spin = 0.0; // no turning in the air
        }
        self.angle += self.spin * dt;
        self.spin *= (-4.0 * dt).exp();
        self.set_velocity(v);
        let mut drifting = 0.0;
        if !self.air {
            // A dirt berm on the outside of a bend: the bank takes the outward part of a slide and
            // turns it along the road, so the car keeps its speed instead of scrubbing it off on
            // the tyres or the barrier. Higher up the bank it catches harder; a car driven
            // straight at it gets little help (the barrier is still there).
            let (bank, out) = track.berm_at(self.pos, seg);
            if bank > 0.0 {
                let v = self.velocity();
                let (wide, len) = (v.dot(out), v.length());
                if wide > 0.0 && len > 1.0 {
                    let along = (v - out * wide).length() / len;
                    let take = (1.0 - (-crate::tuning::berm_catch() * bank * bank * dt).exp()) * along;
                    let turned = v - out * wide * take;
                    self.set_velocity(turned.normalize_or_zero() * len);
                }
            }
            // Tyres scrub off sideways motion, up to their grip: past it the car slides, and a
            // sliding tyre grips less, so a slide holds until the car straightens up.
            let mut limit = crate::tuning::tyre_grip() * surf_grip * self.mods.grip;
            if self.knock.length() > limit * dt {
                limit *= crate::tuning::slide_grip();
            }
            // Drifting: sliding fast at a good angle, but not spun round. Slip is the angle from
            // the way the car points to the way it moves.
            let fwd = vec2(self.angle.cos(), self.angle.sin());
            let side = vec2(-fwd.y, fwd.x);
            let slip = self.knock.dot(side).atan2(self.speed.max(1.0));
            let drift = self.speed > crate::tuning::drift_min_speed()
                && slip.abs() > crate::tuning::drift_min_angle()
                && slip.abs() < crate::tuning::drift_max_angle();
            let power = throttle.clamp(0.0, 1.0);
            if drift {
                // On the power the rear wheels spin and keep the tail out; lifting off lets them
                // bite again and the car straightens up.
                limit *= 1.0 - (1.0 - crate::tuning::drift_grip()) * power;
            }
            let v_before = self.velocity();
            self.knock = shrink(self.knock, limit * dt);
            if drift {
                let gained = self.drift_gain;
                drifting = self.drift_step(dt, slip, power, v_before);
                if bank > BERM_RIDING {
                    // Leaning a drift on a berm pays extra nitro.
                    let extra = ((self.drift_gain - gained) * (crate::tuning::berm_nitro() - 1.0))
                        .min((self.nitro_capacity() - self.nitro_fuel).max(0.0))
                        .max(0.0);
                    self.nitro_fuel += extra;
                    self.drift_gain += extra;
                }
            }
        }
        self.pos += self.velocity() * dt;
        if self.speed >= 0.0 {
            self.reversing = false; // stopped: back to forward gear
        }

        // Barriers: can't leave the lane. Hitting one costs speed and turns the car to slide
        // along it rather than stopping it dead.
        let facing = vec2(self.angle.cos(), self.angle.sin());
        let seg = track.follow(self.pos, Some(seg), facing);
        let (p, wall) = track.constrain(self.pos, track.half_width - 2.0, seg);
        let push = p - self.pos;
        self.pos = p;
        let seg = track.follow(self.pos, Some(seg), facing);
        self.seg = Some(seg);
        // Wrong way: moving along the road against its direction.
        let heading = vec2(self.angle.cos(), self.angle.sin());
        if self.speed > 15.0 && heading.dot(track.direction(seg)) < -0.15 {
            self.wrong_way_t += dt;
        } else {
            self.wrong_way_t = (self.wrong_way_t - 2.0 * dt).max(0.0);
        }
        self.wall_hit = 0.0;
        self.wall_rub = 0.0;
        if let Some(along) = wall.filter(|_| !self.air) {
            self.wall_rub = self.speed.abs();
            let armor = (1.0 - 0.15 * self.armor_level()).max(0.1);
            // The speed into the barrier is stopped (with a little bounce back), and the impact
            // drags on the speed along it: a head-on hit costs far more than a glancing one.
            let n = push.normalize_or_zero();
            let mut v = self.velocity();
            let into = -v.dot(n);
            if into > 0.0 {
                v = shrink(
                    v + n * into * (1.0 + crate::tuning::wall_bounce()),
                    crate::tuning::wall_drag() * into * armor,
                );
                self.wall_hit = into;
            }
            // Scraping along it slows the car and turns it to run alongside (turning the body
            // does not turn the car's momentum).
            v *= (-0.4 * dt * armor).exp();
            let heading = vec2(self.angle.cos(), self.angle.sin());
            let along = if along.dot(heading) < 0.0 {
                -along
            } else {
                along
            };
            let diff = wrap_angle(along.y.atan2(along.x) - self.angle);
            self.angle += diff * (10.0 * dt).min(1.0);
            self.set_velocity(v);
        }

        // Fly or stick to the road: if the road falls away faster than gravity pulls the car down
        // (off the end of a ramp) it leaves the ground; otherwise it follows the road.
        let ground = track.height_on(self.pos, seg);
        let was_air = self.air;
        let vz_before = self.vz;
        self.air_show = (self.air_show - dt).max(0.0);
        let g = if self.vz < 0.0 {
            crate::tuning::air_g() * crate::tuning::fall_mult()
        } else {
            crate::tuning::air_g()
        };
        let z_new = self.z + self.vz * dt - 0.5 * g * dt * dt;
        if z_new > ground + 2.0 {
            self.z = z_new;
            self.vz -= g * dt;
            self.air = true;
            // Big air charges the nitro tank.
            if !was_air {
                self.air_gain = 0.0;
            }
            let gain = (crate::tuning::air_nitro() * dt)
                .min((self.nitro_capacity() - self.nitro_fuel).max(0.0));
            self.nitro_fuel += gain;
            self.air_gain += gain;
            self.air_show = 1.5;
        } else {
            self.z = ground;
            // Small bumps in the road height must not throw the car up. Jump ramps launch it
            // (boosted, so jumps carry higher and further); an ordinary hill only lets it carry
            // part of its climb over the top, so it hops at most a little off a sharp crest.
            let rise = (ground - ground_before) / dt.max(1e-3);
            self.vz = if rise < crate::tuning::takeoff_min_vz() {
                if vz_before > 0.0 && track.on_lump(self.pos) {
                    // Over the flat crest of a lump the car keeps the upward speed it gained on
                    // the climb (slowing only as gravity pulls), so the drop-off lip lets it fly.
                    (vz_before - crate::tuning::air_g() * dt).max(rise.clamp(-120.0, 0.0))
                } else {
                    rise.clamp(-120.0, 0.0)
                }
            } else if track.berm_at(self.pos, seg).0 > 0.0
                && !track.on_ramp(self.pos, seg)
                && !track.on_rolling(self.pos, seg)
                && !track.on_lump(self.pos)
            {
                // Running up a berm sideways is quick but it is a bank, not a ramp: never a hop.
                0.0
            } else if track.on_ramp(self.pos, seg) {
                // A slow car gets a little extra lift so it still clears the jump.
                let slow = (1.0 - self.speed / self.top_speed()).clamp(0.0, 1.0);
                // Never faster upward than the car is travelling, so a crawling car only hops.
                (rise
                    * crate::tuning::launch_boost()
                    * (1.0 + crate::tuning::slow_launch_bonus() * slow))
                    .min(crate::tuning::launch_max_vz())
                    .min(self.speed.max(0.0) * crate::tuning::launch_vz_per_speed())
            } else if track.on_rolling(self.pos, seg) {
                // Rolling stretches have their own launch settings (under Rolling road).
                (rise * crate::tuning::rolling_keep()).min(crate::tuning::rolling_max_vz())
            } else if track.on_lump(self.pos) {
                // Dirt lumps act as small ramps.
                (rise * crate::tuning::lump_boost())
                    .min(crate::tuning::lump_max_vz())
                    .min(self.speed.max(0.0) * crate::tuning::launch_vz_per_speed())
            } else {
                (rise * crate::tuning::crest_keep()).min(crate::tuning::crest_max_vz())
            };
            self.air = false;
            self.landed = was_air;
            // Falling short into the trench is a crash landing: most of the momentum is lost.
            if was_air && track.in_gap(self.pos, seg) {
                self.set_velocity(self.velocity() * crate::tuning::gap_landing_keep());
            }
        }

        // Tip the body to match the road under the axles (or the flight path in the air), eased
        // so small bumps in the height lookup do not make the car shake.
        let fwd = vec2(self.angle.cos(), self.angle.sin());
        let side = vec2(-fwd.y, fwd.x);
        let (target_pitch, target_roll, rate) = if self.air {
            ((self.vz / self.speed.max(80.0)).clamp(-0.6, 0.6), 0.0, 3.0)
        } else {
            let h = |p: Vec2| track.height_near(p, Some(seg));
            let pitch = (h(self.pos + fwd * 9.0) - h(self.pos - fwd * 9.0)) / 18.0;
            let roll = (h(self.pos + side * 7.0) - h(self.pos - side * 7.0)) / 14.0;
            (
                pitch.clamp(-0.8, 0.8),
                roll.clamp(-0.4, 0.4),
                if self.landed { 60.0 } else { 14.0 },
            )
        };
        let k = 1.0 - (-rate * dt).exp();
        self.pitch += (target_pitch - self.pitch) * k;
        self.roll += (target_roll - self.roll) * k;

        // Climbing over stones: each wheel rides up on whatever is under it, so the body tips
        // nose-up, tail-up or onto one side as the wheels roll on and off a rock. Quick to follow
        // (a wheel climbs a stone in a few frames) but eased so it does not flicker.
        let (rock_pitch, rock_roll) = if self.air {
            (0.0, 0.0)
        } else {
            let s = |l: f32, w: f32| track.stone_height(self.pos + fwd * l + side * w);
            let (fl, fr, bl, br) = (s(9.0, -7.0), s(9.0, 7.0), s(-9.0, -7.0), s(-9.0, 7.0));
            (
                (((fl + fr) - (bl + br)) / 36.0).clamp(-0.45, 0.45),
                (((fr + br) - (fl + bl)) / 28.0).clamp(-0.35, 0.35),
            )
        };
        let k = 1.0 - (-30.0 * dt).exp();
        self.rock_pitch += (rock_pitch - self.rock_pitch) * k;
        self.rock_roll += (rock_roll - self.rock_roll) * k;

        self.suspension(dt, track, was_air, vz_before, speed_before, angle_before);

        // Waypoint / lap tracking.
        // Look a few waypoints ahead so cutting a corner or flying over one cannot stall the lap.
        let n = track.points.len();
        let mut hit = None;
        // AI drivers only take the next couple of waypoints with no extra reach, so a winding road
        // that doubles back cannot pull them across onto a later stretch of the circuit.
        let (look, grow) = if self.is_player { (6, 0.5) } else { (3, 0.0) };
        // The finish line is waypoint 0: it only counts once the car is actually past it.
        let finish_dir = (track.points[1] - track.points[0]).normalize_or_zero();
        for k in 0..look {
            let wp = (self.next_wp + k) % n;
            // (and only when driving the right way over it: a wrong-way car never finishes a lap).
            // That goes for later waypoints too when reaching them would skip over the line.
            let heading = vec2(self.angle.cos(), self.angle.sin());
            let over_line = (n - self.next_wp) % n <= k;
            let past_line = !over_line
                || ((self.pos - track.points[0]).dot(finish_dir) >= 0.0
                    && heading.dot(finish_dir) > 0.0);
            let d = self.pos.distance(track.points[wp]);
            // Waypoints only count when driving the right way past them.
            let flow = track.points[(wp + 1) % n] - track.points[(wp + n - 1) % n];
            if heading.dot(flow.normalize_or_zero()) < -0.2 {
                continue;
            }
            // AI drivers also count a waypoint they swept past wide of it on a broad bit of road.
            let swept = !self.is_player && d < 2.0 * WAYPOINT_RADIUS && {
                let dir = track.points[(wp + 1) % n] - track.points[(wp + n - 1) % n];
                (self.pos - track.points[wp]).dot(dir) >= 0.0
            };
            if past_line && (d < WAYPOINT_RADIUS * (1.0 + k as f32 * grow) || swept) {
                hit = Some(k);
            }
        }
        if let Some(k) = hit {
            for _ in 0..=k {
                if self.next_wp == 0 {
                    self.lap += 1;
                }
                self.next_wp = (self.next_wp + 1) % n;
            }
        }
        drifting
    }

    /// What a drift does once the tyres have scrubbed this step's slide: carries speed, swings
    /// a loose tail and charges the nitro, each as well as the car's setup allows
    /// (`Mods::drift_quality`). `slip` is the slide angle, `power` the throttle and `v_before`
    /// the velocity before the scrub. Returns how hard the car is drifting (0..1).
    fn drift_step(&mut self, dt: f32, slip: f32, power: f32, v_before: Vec2) -> f32 {
        let q = self.mods.drift_quality();
        // A well set-up car turns the slide into drive instead of scrubbing it off: its
        // momentum swings round to the nose with little loss (never more than it had).
        let lat = self.knock.length();
        let keep = (v_before.length_squared() - lat * lat).max(0.0).sqrt();
        let carry = crate::tuning::drift_carry() * (0.3 + 0.7 * q) * power;
        if keep > self.speed {
            self.speed += (keep - self.speed) * carry;
        }
        // A loose tail keeps swinging out on the power; the driver holds the angle with
        // opposite lock or by easing off.
        let loose = self.mods.loose.max(0.0);
        self.angle -= slip * crate::tuning::drift_yaw() * loose * power * dt;
        // A good drift charges the nitro, more for a big, fast, well-held slide.
        let angle = (slip.abs() / 0.5).min(1.0);
        let pace = (self.speed / self.top_speed()).min(1.0);
        let gain = crate::tuning::drift_nitro() * (0.15 + 0.85 * q) * angle * pace * power * dt;
        let gain = gain.min((self.nitro_capacity() - self.nitro_fuel).max(0.0));
        self.nitro_fuel += gain;
        self.drift_gain += gain;
        angle
    }

    /// True once the car has been driving the wrong way for a moment (show a warning).
    pub fn wrong_way(&self) -> bool {
        self.wrong_way_t > 0.35
    }

    /// Bounce the body on its springs over the wheels. The road kicks it when its height changes
    /// suddenly (bumps, crests, landings), rough ground shakes it, and the body squats and dives as
    /// the car speeds up and slows down and leans out of corners. How much and how long it bounces
    /// depends on the car (`Car::springs`).
    fn suspension(
        &mut self,
        dt: f32,
        track: &Track,
        was_air: bool,
        vz_before: f32,
        speed_before: f32,
        angle_before: f32,
    ) {
        if dt <= 0.0 {
            return;
        }
        let soft = self.mods.susp.max(0.0);
        let Springs {
            rate: w,
            damping: zeta,
            travel,
        } = self.springs();

        let (mut pitch_rest, mut roll_rest) = (0.0, 0.0);
        let mut rest = 0.0;
        // Stones are hard: running onto one jolts the body (and costs a little speed), but the
        // car is never lifted onto it, so they cannot act as ramps.
        let stone = track.stone_height(self.pos);
        let up = (stone - self.stone_h).max(0.0);
        self.stone_h = stone;
        if up > 0.0 && !self.air && !self.landed {
            let fast = (self.speed.abs() / 200.0).min(1.5);
            self.bounce_v += up * 32.0 * fast * travel;
            self.bob_pitch_v -= up * 0.2 * fast * travel;
            self.bob_roll_v += rand::gen_range(-1.0, 1.0) * up * 0.25 * fast * travel;
            // A hard knock: it slows the car and skews it off line a little.
            self.speed *= 1.0 - (up * 0.03).min(0.22);
            self.angle += rand::gen_range(-1.0, 1.0) * up * 0.012 * fast;
        }
        if self.air {
            // The wheels hang down in the air, so the body sits a little high on them.
            rest = 1.2 * travel;
        } else if self.landed {
            // Touchdown: the springs take the fall and the body rocks with it.
            let fall = (-vz_before).max(0.0);
            self.bounce_v -= fall * 0.3 * travel;
            self.bob_pitch_v -= (self.pitch * 4.0 + 0.012 * fall) * travel;
            self.bob_roll_v += rand::gen_range(-1.0, 1.0) * fall * 0.004 * travel;
        } else if !was_air {
            // The road surging up or dropping away under the wheels: the body lags behind it.
            let dvz = self.vz - vz_before;
            self.bounce_v -= dvz * 0.3 * travel;
            self.bob_pitch_v -= dvz * 0.0025 * travel;

            // Rough ground rattles the car more the faster it goes (scaled so the shake is the
            // same at any frame rate).
            let mut rough: f32 = match track.surface_at(self.pos) {
                Surface::Asphalt => 0.16,
                Surface::Dirt => 0.35,
                Surface::Sand => 0.5,
                Surface::Mud => 0.6,
                Surface::Snow | Surface::SnowDirt => 0.2,
                Surface::Slush => 0.4,
                Surface::Ice => 0.1,
            };
            if !track.on_track(self.pos) {
                rough = rough.max(1.2); // bouncing across the verge
            }
            if track.in_mud(self.pos) {
                rough = rough.max(0.8);
            }
            if track.in_puddle(self.pos) {
                rough = rough.max(0.5);
            }
            let rough = rough * (1.0 - 0.08 * soft) * (self.speed / 200.0).min(1.5);
            let shake = rough * dt.sqrt() * travel;
            self.bounce_v += rand::gen_range(-1.0, 1.0) * 95.0 * shake;
            self.bob_pitch_v += rand::gen_range(-1.0, 1.0) * 2.4 * shake;
            self.bob_roll_v += rand::gen_range(-1.0, 1.0) * 3.0 * shake;

            // Squat when accelerating, dive under braking, lean out of turns.
            let accel = (self.speed - speed_before) / dt;
            pitch_rest = (accel * 0.00022).clamp(-0.06, 0.05) * travel;
            let mut turn = self.angle - angle_before;
            while turn > std::f32::consts::PI {
                turn -= std::f32::consts::TAU;
            }
            while turn < -std::f32::consts::PI {
                turn += std::f32::consts::TAU;
            }
            roll_rest = (self.speed * turn / dt * 0.00011).clamp(-0.07, 0.07) * travel;
        }

        // Damped springs, stepped semi-implicitly so they stay stable at low frame rates.
        let spring = |x: &mut f32, v: &mut f32, rest: f32| {
            *v += (-w * w * (*x - rest) - 2.0 * zeta * w * *v) * dt;
            *x += *v * dt;
        };
        spring(&mut self.bounce, &mut self.bounce_v, rest);
        spring(&mut self.bob_pitch, &mut self.bob_pitch_v, pitch_rest);
        spring(&mut self.bob_roll, &mut self.bob_roll_v, roll_rest);

        // Bump stops: the body cannot fall through the wheels or fly off them.
        let stop = |x: &mut f32, v: &mut f32, lo: f32, hi: f32| {
            if *x < lo || *x > hi {
                *x = x.clamp(lo, hi);
                *v *= -0.3;
            }
        };
        // (A bouncier car has more room to move, but never so much that the body swallows
        // the wheels or visibly leaves them.)
        let low = (2.2 * travel.sqrt()).min(2.8);
        let high = (2.6 * travel).min(4.2);
        let tip = (0.11 * travel.sqrt()).min(0.15);
        stop(&mut self.bounce, &mut self.bounce_v, -low, high);
        stop(&mut self.bob_pitch, &mut self.bob_pitch_v, -tip, tip);
        stop(&mut self.bob_roll, &mut self.bob_roll_v, -tip, tip);
    }

    /// Steering grip of the ground at `p` for this car (the same sums as `update`).
    fn grip_at(&self, track: &Track, p: Vec2) -> f32 {
        let trac = self.traction();
        let g = track.surface_at(p).handling().2;
        let mut g = g + (1.0 - g).max(0.0_f32) * 0.12 * trac;
        if track.in_puddle(p) {
            g *= 0.6;
        }
        if track.in_mud(p) {
            g *= 0.75;
        }
        g
    }

    /// AI driver. It follows a line a little ahead along the road, picks a lane that misses
    /// puddles, mud and slower cars, and plans its speed for the bends coming up, braking in time
    /// for the tight ones and saving nitro for straights. `skill` (0..=1) decides how well it does
    /// all of this; the car itself is no different from anyone else's.
    pub fn ai_controls(&self, track: &Track, cars: &[Car]) -> AiInput {
        use std::f32::consts::{PI, TAU};
        let wrap = |mut a: f32| {
            while a > PI {
                a -= TAU;
            }
            while a < -PI {
                a += TAU;
            }
            a
        };
        let ang = |v: Vec2| v.y.atan2(v.x);
        let skill = self.skill.clamp(0.0, 1.0);
        // Drivers with their own skill sheet are good at some things and bad at others; everyone
        // else is equally good at all of them.
        let asp = |k: usize| self.aspects.map_or(skill, |a| a[k].clamp(0.0, 1.0));
        let (s_pace, s_brake, s_corner, s_race, s_off, s_nitro) =
            (asp(PACE), asp(BRAKING), asp(CORNERING), asp(RACECRAFT), asp(OFFROAD), asp(NITRO));
        let me = self.personality.traits();
        let pts = &track.points;
        let n = pts.len();
        let at = |k: usize| pts[k % n];
        let dir_of = |k: usize| (at(k + 1) - at(k)).normalize_or_zero();
        // The road is followed from the waypoint just behind the car. Find it from where the car
        // really is rather than from the lap counter: the player's counter may already have
        // ticked off waypoints round a sharp bend, which would make the autopilot turn in early.
        // Only a short stretch of road around the counter is searched, so a part of the circuit
        // that runs alongside cannot be picked by mistake.
        let mut base = self.next_wp + 2 * n - 1;
        let mut nearest = f32::INFINITY;
        for k in self.next_wp + 2 * n - 8..=self.next_wp + 2 * n {
            let d = self.pos.distance(at(k));
            if d < nearest {
                nearest = d;
                base = k;
            }
        }
        if (self.pos - at(base)).dot(dir_of(base)) < 0.0 {
            base -= 1;
        }
        let side = |d: Vec2| vec2(-d.y, d.x);
        let d0 = dir_of(base);
        let along = (self.pos - at(base)).dot(d0);
        let lat_now = (self.pos - at(base)).dot(side(d0));

        // A point `dist` along the road from the car, with the road's direction there.
        let walk = |dist: f32| -> (Vec2, Vec2) {
            let mut left = dist + along;
            let mut k = base;
            for _ in 0..n {
                let len = at(k).distance(at(k + 1)).max(1.0);
                if left <= len {
                    break;
                }
                left -= len;
                k += 1;
            }
            let d = dir_of(k);
            (at(k) + d * left, d)
        };

        // --- Speed plan: how fast can each bend ahead be taken, and how soon must we brake? ---
        let turn = self.turn_rate();
        // Weaker drivers brake early to be safe; brave ones leave it late.
        let decel = 400.0 * self.mods.brake * (0.55 + 0.45 * s_brake) * me.brave;
        // Experts take bends on the limit and use the full width of the road to open them out.
        let margin = (0.7 + 0.3 * s_corner) * me.brave;
        let width_use = 0.2 + 0.8 * s_corner;
        let corner_speed = |k: usize| -> f32 {
            let (a, b, c) = (at(k + n - 2), at(k), at(k + 2));
            let bend = wrap(ang(c - b) - ang(b - a)).abs();
            let len = 0.5 * (a.distance(b) + b.distance(c));
            let radius =
                len / bend.max(1e-3) + track.lane_at(b) * width_use * (1.0 - bend / PI).max(0.0);
            (margin * turn * self.grip_at(track, b) * radius).max(55.0)
        };
        // Safest speed for the road over the next `reach` pixels.
        let plan = |reach: f32| -> f32 {
            let mut limit = f32::INFINITY;
            let mut dist = -along;
            let mut k = base;
            while dist < reach {
                dist += at(k).distance(at(k + 1));
                k += 1;
                if dist > 0.0 {
                    let v = corner_speed(k);
                    limit = limit.min((v * v + 2.0 * decel * dist).sqrt());
                }
            }
            limit
        };
        let limit = plan(self.speed * self.speed / (2.0 * decel) + 90.0);

        // --- Line: choose a lane across the road ---
        let look = 25.0 + self.speed * 0.3 * (0.6 + 0.4 * s_corner);
        let (tp, td) = walk(look);
        let lane = (track.lane_at(tp) - 8.0).max(1.0);
        // Which way the road bends ahead (positive = turning right on screen).
        let (_, far) = walk(look + 120.0);
        let bend_ahead = wrap(ang(far) - ang(td));
        let mut best = (f32::INFINITY, 0.0);
        for step in -2..=2 {
            let off = step as f32 * 0.4 * lane;
            // Stay near where we already are, so the line does not flick about.
            let mut cost = (off - lat_now).abs() / lane * 0.6;
            // Hug the inside of the bend coming up.
            cost -= bend_ahead.clamp(-1.0, 1.0) * off / lane * 0.8 * s_corner * me.line;
            // Puddles and mud: sharp drivers see them coming and go round.
            for dist in [30.0, 60.0, 100.0, 140.0] {
                let (p, d) = walk(dist);
                let q = p + side(d) * off;
                if track.in_puddle(q) || track.in_mud(q) {
                    cost += 1.5 * (0.15 + 0.85 * s_off) * me.hazard;
                }
            }
            for other in cars {
                if std::ptr::eq(other, self) || other.place.is_some() {
                    continue;
                }
                let rel = other.pos - self.pos;
                let ahead = rel.dot(d0);
                if rel.dot(side(d0)).abs() > 90.0 {
                    continue;
                }
                let their = (other.pos - at(base)).dot(side(d0));
                let in_lane = (their - off).abs() < 24.0;
                // A madman is drawn towards anyone ahead, even from across the road.
                let pull = if me.pass < 0.0 {
                    (1.0 - (their - off).abs() / 70.0).max(0.0)
                } else {
                    in_lane as u32 as f32
                };
                if (0.0..160.0).contains(&ahead) && pull > 0.0 {
                    // Cars ahead: most drivers pick a lane round them; a madman aims at them.
                    let closing = self.speed - other.speed.min(self.speed) + 20.0;
                    cost += me.pass
                        * pull
                        * (0.3 + 0.7 * s_race)
                        * (1.0 - ahead / 160.0)
                        * (closing / 60.0).min(2.0);
                } else if (-30.0..0.0).contains(&ahead) && in_lane && !me.ram {
                    // Alongside: moving across into them would be a side-swipe.
                    cost += 1.2 * (0.4 + 0.6 * s_race);
                } else if (-140.0..-30.0).contains(&ahead)
                    && in_lane
                    && other.speed > self.speed - 15.0
                {
                    // Cars catching up from behind: a blocker moves across in front of them.
                    cost -= me.block * (0.3 + 0.7 * s_race) * (1.0 + ahead / 140.0);
                }
            }
            if cost < best.0 {
                best = (cost, off);
            }
        }
        let target = tp + side(td) * best.1;

        // --- Steering ---
        let diff = wrap(ang(target - self.pos) - self.angle);
        // Weak drivers wander about and react less sharply.
        let wobble =
            (self.pos.x * 0.043 + self.pos.y * 0.061).sin() * (0.3 * (1.0 - s_corner) + me.twitch);
        let mut steer = diff * (2.0 + 1.5 * s_corner) * (1.0 + me.twitch) + wobble;

        // --- Traffic: see who we are about to hit and get out of the way ---
        // Every driver but a madman tries not to crash; better drivers see it coming sooner.
        let mut gap_speed = f32::INFINITY;
        let mut dodging = false;
        if !me.ram {
            let care = 0.4 + 0.6 * s_race;
            let horizon = 0.4 + 0.6 * s_race; // seconds ahead they look for a crash
            let fwd = vec2(self.angle.cos(), self.angle.sin());
            let my_v = self.velocity();
            let mut push = 0.0;
            for other in cars {
                if std::ptr::eq(other, self)
                    || other.place.is_some()
                    || (other.z - self.z).abs() > 8.0
                    || other.pos.distance(self.pos) > 160.0
                {
                    continue;
                }
                let rel = other.pos - self.pos;
                let vrel = other.velocity() - my_v;
                // When are we closest, and how close is that?
                let t = (-rel.dot(vrel) / vrel.length_squared().max(1e-3)).clamp(0.0, horizon);
                let miss = rel + vrel * t;
                const CLEAR: f32 = 26.0;
                let dist = miss.length();
                if dist < CLEAR {
                    // Steer to the side the miss already favours, harder the closer and sooner.
                    let threat = (1.0 - dist / CLEAR) * (1.0 - 0.6 * t / horizon);
                    let s = miss.dot(side(fwd));
                    let away = if s.abs() < 2.0 {
                        // Dead ahead: pass on the side with more road.
                        if lat_now > 0.0 {
                            -1.0
                        } else {
                            1.0
                        }
                    } else {
                        -s.signum()
                    };
                    push += away * threat * 1.6 * care;
                    dodging = true;
                }
                // Someone right in front: don't drive up their back.
                let ahead = rel.dot(fwd);
                if ahead > 0.0 && rel.dot(side(fwd)).abs() < 17.0 {
                    let room = (ahead - 30.0).max(0.0);
                    let theirs = other.velocity().dot(fwd);
                    gap_speed = gap_speed.min(theirs + room * (1.5 + 1.5 * s_race));
                }
            }
            steer += push.clamp(-1.0, 1.0);
        }
        let steer = steer.clamp(-1.0, 1.0);

        // --- Pedals ---
        // Less confident drivers cruise a little below what the car can do on the straights.
        let cruise =
            (0.68 + 0.32 * s_pace) * self.top_speed() * track.surface_at(self.pos).handling().0;
        let want = limit.min(cruise).min(gap_speed.max(20.0));
        let pointing_wrong = diff.abs() > 1.2 && self.speed > 60.0;
        let brake = !self.air && (self.speed > want + 12.0 || pointing_wrong);
        let throttle = if brake || self.speed > want {
            0.0
        } else if diff.abs() > 0.9 && self.speed > 90.0 {
            // Ease off to tighten a sharp turn (never when slow, or a steep hill could stall it).
            0.6
        } else {
            1.0
        };

        // --- Nitro: fire it with a clear road ahead. ---
        let mut nitro = false;
        // A hoarder sits on it until the final lap.
        let saving = me.hoard && self.lap + 1 < LAPS;
        if self.nitro_fuel > 0.0
            && !saving
            && !self.air
            && !brake
            && !dodging
            && gap_speed > self.top_speed() * 1.5
            && self.speed > 0.5 * self.top_speed()
        {
            let boosted = self.top_speed() * (1.4 + 0.05 * self.mods.boost);
            let clear =
                plan(boosted * 1.2 * me.nitro_reach) > boosted * (1.1 - 0.15 * s_nitro) / me.brave;
            if self.boosting {
                nitro = clear || s_nitro < 0.3; // keep it lit until the straight runs out
            } else if me.ram
                && cars.iter().any(|o| {
                    let rel = o.pos - self.pos;
                    !std::ptr::eq(o, self)
                        && (20.0..90.0).contains(&rel.dot(d0))
                        && rel.dot(side(d0)).abs() < 20.0
                })
            {
                nitro = rand::gen_range(0.0, 1.0) < 0.05 + 0.2 * s_nitro; // ram them
            } else if clear {
                // Experts light it as soon as there is room; beginners now and then.
                nitro = rand::gen_range(0.0, 1.0) < 0.01 + 0.3 * s_nitro * s_nitro;
            } else {
                nitro = rand::gen_range(0.0, 1.0) < 0.0015 * (1.0 - s_nitro);
            }
        }
        AiInput {
            throttle,
            steer,
            brake,
            nitro,
        }
    }

    /// Race progress used for ranking: laps, then waypoints, then closeness to the next one.
    pub fn progress(&self, track: &Track) -> f32 {
        let n = track.points.len() as f32;
        let wp = (self.next_wp as f32 + n - 1.0) % n; // last reached waypoint index
        self.lap as f32 * n + wp - self.pos.distance(track.points[self.next_wp]) / 1000.0
    }

    /// Draw the car as a small model sitting on the road: it tips forwards, back and sideways with
    /// the slope under each wheel. Drawn with the depth buffer, so walls and hills in front of it
    /// hide it properly.
    pub fn draw(&self, track: &Track, opaque: &mut GMesh, alpha: &mut GMesh) {
        // Stones are in the drawn ground (the car visibly rides up over them) but not in the
        // physics ground, so they never launch it.
        self.draw_on(
            &|p| track.height_near(p, self.seg) + track.stone_height(p),
            opaque,
            alpha,
        );
    }

    /// Draw the car over ground whose height at a point is `ground(p)` (the track, or a flat floor
    /// for the shop's showroom).
    pub fn draw_on(&self, ground: &dyn Fn(Vec2) -> f32, opaque: &mut GMesh, alpha: &mut GMesh) {
        const HALF_LEN: f32 = 14.0;
        const HALF_WID: f32 = 8.0;

        let fwd = vec2(self.angle.cos(), self.angle.sin());
        let side = vec2(-fwd.y, fwd.x);
        let world = |l: f32, w: f32| self.pos + fwd * l + side * w;
        let corners = [
            (HALF_LEN, -HALF_WID),
            (HALF_LEN, HALF_WID),
            (-HALF_LEN, HALF_WID),
            (-HALF_LEN, -HALF_WID),
        ];
        // The car is a rigid model: one frame (forward, across, up) tipped by the car's pitch and
        // roll, so every part tilts together instead of the body being stretched to fit the road.
        // (Stones under the wheels add their own tip on top of the road's slope.)
        let f3 = vec3(fwd.x, fwd.y, self.pitch + self.rock_pitch).normalize();
        let up = f3
            .cross(vec3(side.x, side.y, self.roll + self.rock_roll))
            .normalize();
        let s3 = up.cross(f3);
        let base = self.z.max(ground(self.pos));
        let origin = vec3(self.pos.x, self.pos.y, base);
        // Over a dip or a crest the flat underside can meet the road somewhere other than the
        // middle; lift the car just enough that the wheels never sink into it.
        let mut sink = 0.0f32;
        for l in [-HALF_LEN, -9.0, 0.0, 9.0, HALF_LEN] {
            for w in [-HALF_WID, 0.0, HALF_WID] {
                let q = origin + f3 * l + s3 * w;
                sink = sink.max(ground(vec2(q.x, q.y)) - q.z);
            }
        }
        // (On soft ground the whole car also settles into it; the ground and the heaped-up
        // material around it, drawn with the depth buffer, then hide its lower half.)
        let lift = vec3(0.0, 0.0, sink + 0.3 - self.wallow);
        // The body rides on its springs (`sprung` on); the wheels and what hangs off them do not.
        let sprung = std::cell::Cell::new(false);
        // Vertical offset of the wheel being drawn (see `wheel_dz`); the wheels move on their own.
        let wheel_z = std::cell::Cell::new(0.0f32);
        let pt = |l: f32, w: f32, h: f32| {
            let travel = if sprung.get() {
                self.bounce + l * self.bob_pitch + w * self.bob_roll
            } else {
                wheel_z.get()
            };
            // (Travel is drawn at the same height scale as the car, so it shows from above.)
            origin + f3 * l + s3 * w + up * ((h + travel) * 1.3) + lift
        };
        // Mud stains the paintwork brown (and clear water washes it back to the car's own colour).
        let stain = (self.dirt * 0.6).clamp(0.0, 0.6);
        let dirty = |c: f32, grime: f32| c + (grime - c) * stain;
        let (sr, sg, sb) = self.stain;
        let paint = |p: Paint, k: f32| -> Color {
            let (r, g, b) = match p {
                Paint::Body => (
                    dirty(self.color.r, sr),
                    dirty(self.color.g, sg),
                    dirty(self.color.b, sb),
                ),
                Paint::Trim => (
                    dirty(self.color.r, sr) * 0.55,
                    dirty(self.color.g, sg) * 0.55,
                    dirty(self.color.b, sb) * 0.55,
                ),
                Paint::Dark => (0.12, 0.12, 0.14),
                Paint::Glass => (0.16, 0.24, 0.36),
                Paint::Lamp => (1.0, 0.95, 0.6),
                Paint::Tail => (0.9, 0.1, 0.1),
                Paint::Metal => (0.66, 0.69, 0.74),
                Paint::Rgb(r, g, b) => (r, g, b),
            };
            Color::new((r * k).min(1.0), (g * k).min(1.0), (b * k).min(1.0), 1.0)
        };

        // Shadow, cast away from the light.
        let sh: Vec<Vec3> = corners
            .iter()
            .map(|&(l, w)| {
                let p = world(l, w);
                vec3(p.x + 4.0, p.y + 4.0, ground(p) + 0.6)
            })
            .collect();
        draw_poly(alpha, &sh, Color::new(0.0, 0.0, 0.0, 0.35));

        // One face of a car part. Shaded from its real tilt in 3D against the sun, so a roof, a
        // windscreen and a side all light differently whichever way the car points or leans. Side
        // faces fade darker towards the ground, which also grounds the car on the road.
        // `hint` is roughly which way the face looks outwards; `grad` makes the first two corners
        // (the bottom edge) darker.
        let mut face = |v: [Vec3; 4], p: Paint, hint: Vec3, grad: bool| {
            let mut n = (v[1] - v[0]).cross(v[3] - v[0]);
            if n.length_squared() < 1e-6 {
                n = (v[2] - v[1]).cross(v[0] - v[1]);
            }
            let mut n = n.normalize_or_zero();
            if n.dot(hint) < 0.0 {
                n = -n;
            }
            let sun = vec3(-0.37, -0.46, 0.80).normalize();
            let k = 0.38 + 0.8 * n.dot(sun).max(0.0);
            let low = if grad { 0.6 } else { 1.0 };
            let cols = [
                paint(p, k * low),
                paint(p, k * low),
                paint(p, k),
                paint(p, k),
            ];
            draw_poly_shaded(opaque, &v, &cols);
        };

        // Draw one solid built from cross-sections along the car, each (length position, centre
        // across, half width, bottom, top): the sides, the top and both end caps.
        let mut loft = |secs: &[Sec], sp: Paint, tp: Paint| {
            let n = secs.len();
            for k in 0..n - 1 {
                let (a, b) = (secs[k], secs[k + 1]);
                for s in [-1.0f32, 1.0] {
                    let (wa, wb) = (a.1 + s * a.2, b.1 + s * b.2);
                    face(
                        [
                            pt(a.0, wa, a.3),
                            pt(b.0, wb, b.3),
                            pt(b.0, wb, b.4),
                            pt(a.0, wa, a.4),
                        ],
                        sp,
                        vec3(side.x * s, side.y * s, 0.0),
                        true,
                    );
                }
                // The steep front of a cabin is the windscreen.
                let top = if matches!(sp, Paint::Glass) && (a.4 - b.4).abs() > 1.2 {
                    Paint::Glass
                } else {
                    tp
                };
                face(
                    [
                        pt(a.0, a.1 - a.2, a.4),
                        pt(a.0, a.1 + a.2, a.4),
                        pt(b.0, b.1 + b.2, b.4),
                        pt(b.0, b.1 - b.2, b.4),
                    ],
                    top,
                    vec3(0.0, 0.0, 1.0),
                    false,
                );
            }
            for (s, out) in [(secs[0], -fwd), (secs[n - 1], fwd)] {
                face(
                    [
                        pt(s.0, s.1 - s.2, s.3),
                        pt(s.0, s.1 + s.2, s.3),
                        pt(s.0, s.1 + s.2, s.4),
                        pt(s.0, s.1 - s.2, s.4),
                    ],
                    sp,
                    vec3(out.x, out.y, 0.0),
                    true,
                );
            }
        };

        let (parts, wheels) = model(self.kind);
        let u = self.look;
        // Suspension lifts the body off the wheels; bigger tyres are wider, taller and set wider apart.
        let raise = u.ride_height();
        let t = u.tires as f32;
        let wheels = (
            wheels.0,
            wheels.1,
            wheels.2 + 0.25 * t,
            wheels.3 * (1.0 + 0.04 * t),
            wheels.4 * (1.0 + 0.12 * t),
        );
        let (wl_front, wl_back, wc, wr, whw) = wheels;
        let (upgrade_body, ground_parts) = upgrade_parts(&parts, u, raise, wheels);
        // The paint stripes go on first so a boost stripe shows over them.
        let mut body_parts = livery_parts(&parts, self.stripe, self.stripe_color);
        body_parts.extend(upgrade_body);
        let lifted = |secs: &[Sec]| -> Vec<Sec> {
            secs.iter()
                .map(|&(l, c, w, b, t)| (l, c, w, b + raise, t + raise))
                .collect()
        };
        sprung.set(true);
        for (secs, sp, tp) in parts.iter().chain(&body_parts) {
            loft(&lifted(secs), *sp, *tp);
        }
        sprung.set(false);
        // Each wheel rides the ground on its own: it drops into a dip the body's plane misses,
        // and hops up when the body is kicked upwards over a bump or crest, so the four wheels
        // move differently from each other and from the body.
        let wheel_dz = |l: f32, c: f32| -> f32 {
            let q = origin + f3 * l + s3 * c + lift;
            let droop = (ground(vec2(q.x, q.y)) - q.z + 0.3).clamp(-2.0, 0.0);
            let body = self.bounce + l * self.bob_pitch + c * self.bob_roll;
            let hop = (0.45 * body).clamp(-0.3, 1.4);
            if self.air {
                -1.2 // wheels hang on their springs in the air
            } else {
                droop + hop
            }
        };
        let nearest = |l: f32, c: f32| -> f32 {
            let axle = if (l - wl_front).abs() < (l - wl_back).abs() {
                wl_front
            } else {
                wl_back
            };
            wheel_dz(axle, c.signum() * wc)
        };
        for (secs, sp, tp) in &ground_parts {
            wheel_z.set(nearest(secs[0].0, secs[0].1));
            loft(secs, *sp, *tp);
        }
        // Wheels: round discs (a many-sided profile from the side). A narrower, full-size tread
        // with a slightly smaller, wider sidewall gives a rounded shoulder; a grey hub shows on
        // the outside.
        for l in [wl_front, wl_back] {
            for s in [-1.0f32, 1.0] {
                let c = s * wc;
                wheel_z.set(wheel_dz(l, c));
                loft(
                    &wheel_disc(l, c, whw * 0.78, wr, wr),
                    Paint::Dark,
                    Paint::Dark,
                );
                loft(
                    &wheel_disc(l, c, whw, wr * 0.9, wr),
                    Paint::Dark,
                    Paint::Dark,
                );
                loft(
                    &wheel_disc(l, s * (wc + whw), 0.2, wr * 0.55, wr),
                    Paint::Rgb(0.45, 0.46, 0.5),
                    Paint::Rgb(0.45, 0.46, 0.5),
                );
            }
        }

        sprung.set(true);
        // A logo on each side of the body, between the wheels, reading forwards on both.
        if self.logo > 0 {
            let main = &parts[0].0;
            let at = |l: f32| -> (f32, f32, f32, f32) {
                let w = main.windows(2).find(|w| l >= w[0].0 && l <= w[1].0);
                let (a, b) = w.map_or((main[0], main[main.len() - 1]), |w| (w[0], w[1]));
                let k = if b.0 > a.0 {
                    ((l - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let mix = |x: f32, y: f32| x + (y - x) * k;
                (mix(a.1, b.1), mix(a.2, b.2), mix(a.3, b.3), mix(a.4, b.4))
            };
            let l0 = (wl_front + wl_back) / 2.0;
            let (centre, half, bottom, top) = at(l0);
            let rad = (0.4 * (top - bottom)).clamp(0.6, 1.8);
            let hc = (bottom + top) / 2.0 + raise;
            let col = Color::new(
                self.logo_color.r * 0.85,
                self.logo_color.g * 0.85,
                self.logo_color.b * 0.85,
                1.0,
            );
            for s in [-1.0f32, 1.0] {
                for poly in logo_polys(self.logo) {
                    let pts: Vec<Vec3> = poly
                        .iter()
                        .map(|&(u, v)| {
                            pt(l0 + u * rad, centre + s * (half + 0.15), hc + v * rad / 1.3)
                        })
                        .collect();
                    draw_poly(opaque, &pts, col);
                }
            }
        }
        // Mud splatters thrown up onto the nose, hood, windscreen and front wings. They stay put
        // on the bodywork (so they ride on the springs) and grow in number with `dirt`.
        if self.dirt > 0.02 {
            const MAX_SPLATS: usize = 46;
            let count = (self.dirt * MAX_SPLATS as f32).ceil() as usize;
            let seed = (self.kind as u32 + 1).wrapping_mul(7919);
            let (front, back) = (parts[0].0[parts[0].0.len() - 1].0, parts[0].0[0].0);
            let sun = vec3(-0.37, -0.46, 0.80).normalize();
            for i in 0..count {
                let r = |n: u32| {
                    hash01(
                        seed.wrapping_add((i as u32).wrapping_mul(131))
                            .wrapping_add(n * 17),
                    )
                };
                // Dense at the front, thinning out towards the tail.
                let u = r(1).powf(2.2);
                let l = front + (back - front) * u * 0.8;
                let Some((top, centre, half, bottom)) = body_at(&parts, l) else {
                    continue;
                };
                let top = top + raise;
                let bottom = bottom + raise;
                let size = (0.5 + 1.3 * r(2)) * (0.7 + 0.5 * self.dirt);
                // Wet mud is dark; older splashes dry lighter.
                let t = r(3);
                let shade = 0.75 + 0.5 * t;
                let mud = |k: f32| {
                    Color::new(
                        (self.stain.0 * (0.9 + 0.55 * t)) * shade * k,
                        (self.stain.1 * (0.8 + 0.6 * t)) * shade * k,
                        (self.stain.2 * (0.75 + 0.7 * t)) * shade * k,
                        1.0,
                    )
                };
                let side = if r(4) < 0.28 {
                    Some(if r(5) < 0.5 { -1.0f32 } else { 1.0 })
                } else {
                    None
                };
                // A ragged blob plus a couple of flecks flung off it.
                let blob = |cl: f32, cc: f32, ch: f32, rad: f32, on_side: bool, salt: u32| {
                    let sides = 7;
                    (0..sides)
                        .map(|j| {
                            let a = j as f32 / sides as f32 * std::f32::consts::TAU;
                            let rr = rad
                                * (0.6
                                    + 0.8
                                        * hash01(
                                            seed ^ salt.wrapping_add(j as u32 * 29 + i as u32 * 3),
                                        ));
                            if on_side {
                                pt(cl + rr * a.cos(), cc, ch + rr * a.sin() * 0.8)
                            } else {
                                pt(
                                    cl + rr * a.cos(),
                                    (cc + rr * a.sin()).clamp(
                                        centre - half.max(0.4) + 0.4,
                                        centre + half.max(0.4) - 0.4,
                                    ),
                                    ch,
                                )
                            }
                        })
                        .collect::<Vec<Vec3>>()
                };
                let lit = if side.is_some() {
                    0.8
                } else {
                    0.7 + 0.5 * up.dot(sun).max(0.0)
                };
                let c0 = (centre + (r(6) * 2.0 - 1.0) * (half - 0.6).max(0.0))
                    .clamp(centre - half.max(0.8) + 0.8, centre + half.max(0.8) - 0.8);
                for fleck in 0..3u32 {
                    let (dl, dc, dh) = if fleck == 0 {
                        (0.0, 0.0, 0.0)
                    } else {
                        (
                            (r(10 + fleck) * 2.0 - 1.0) * size * 2.2,
                            (r(20 + fleck) * 2.0 - 1.0) * size * 2.2,
                            (r(30 + fleck) * 2.0 - 1.0) * size * 1.4,
                        )
                    };
                    let rad = if fleck == 0 { size } else { size * 0.35 };
                    let poly = match side {
                        Some(s) => {
                            let h = (bottom + 0.8 + (top - bottom - 1.6).max(0.1) * r(7) + dh)
                                .clamp(bottom + 0.3, (top - 0.3).max(bottom + 0.3));
                            blob(l + dl, centre + s * (half + 0.12), h, rad, true, 5 + fleck)
                        }
                        None => blob(l + dl, c0 + dc, top + 0.2, rad, false, 5 + fleck),
                    };
                    draw_poly(opaque, &poly, mud(lit));
                }
            }
        }
        sprung.set(true); // the flame comes out of the body's exhaust
        if self.boosting || self.nitro_timer > 0.0 {
            // Boost upgrades make the flame longer and hotter (orange towards blue).
            let b = u.boost as f32;
            let k = b / MAX_LEVEL as f32;
            let mix = |c: Color, t: Color| {
                Color::new(
                    c.r + (t.r - c.r) * k,
                    c.g + (t.g - c.g) * k,
                    c.b + (t.b - c.b) * k,
                    1.0,
                )
            };
            // Three nested, flickering layers: outer fire, bright middle, white-hot core.
            let layers = [
                (1.0, 1.0, mix(ORANGE, Color::new(0.2, 0.5, 1.0, 1.0))),
                (
                    0.7,
                    0.7,
                    mix(
                        Color::new(1.0, 0.85, 0.2, 1.0),
                        Color::new(0.4, 0.8, 1.0, 1.0),
                    ),
                ),
                (0.4, 0.45, Color::new(1.0, 1.0, 0.95, 1.0)),
            ];
            for (lk, wk, col) in layers {
                let len = (12.0 + 1.5 * b) * lk * rand::gen_range(0.8, 1.25);
                let wid = (5.0 + 0.4 * b) * wk;
                // A teardrop: blunt at the exhaust, pointing back.
                let flame: Vec<Vec3> = (0..8)
                    .map(|j| {
                        let a = j as f32 * std::f32::consts::TAU / 8.0;
                        let t = (1.0 - a.cos()) * 0.5; // 0 at the exhaust, 1 at the tip
                        pt(
                            -HALF_LEN + 1.0 - len * t,
                            0.0,
                            4.0 + raise + wid * a.sin() * (1.0 - t * 0.7),
                        )
                    })
                    .collect();
                draw_poly(opaque, &flame, col);
            }
        }
    }
}

/// One cross-section of a car part: (length position, centre across, half width, bottom, top).
type Sec = (f32, f32, f32, f32, f32);

/// A round wheel as cross-sections: a circle of `radius` about the axle at length `l` and across
/// position `c`, `hw` wide. `hub_r` is the full tyre radius, so the axle height stays put when the
/// disc is smaller (hubs, sidewalls).
fn wheel_disc(l: f32, c: f32, hw: f32, radius: f32, hub_r: f32) -> Vec<Sec> {
    const STEPS: usize = 8;
    (0..=STEPS)
        .map(|k| {
            let a = std::f32::consts::PI * k as f32 / STEPS as f32;
            let x = a.cos();
            let h = radius * (1.0 - x * x).sqrt().max(0.12);
            (l + radius * x, c, hw, hub_r - h, hub_r + h)
        })
        .rev()
        .collect()
}

/// Round off a solid's nose and tail: the end sections are pulled in and lowered, with the full
/// shape starting a little way in, so the body tapers instead of ending in a flat box face.
fn soften(secs: &[Sec]) -> Vec<Sec> {
    let n = secs.len();
    if n < 2 {
        return secs.to_vec();
    }
    let shrink = |s: Sec| -> Sec { (s.0, s.1, s.2 * 0.82, s.3 + 0.3, (s.4 - 0.9).max(s.3 + 1.0)) };
    let mut out = Vec::with_capacity(n + 2);
    let (a, b) = (secs[0], secs[1]);
    out.push(shrink(a));
    if b.0 - a.0 > 3.0 {
        out.push((a.0 + 1.3, a.1, a.2, a.3, a.4));
    }
    out.extend_from_slice(&secs[1..n - 1]);
    let (y, z) = (secs[n - 2], secs[n - 1]);
    if n > 2 && z.0 - y.0 > 3.0 {
        out.push((z.0 - 1.3, z.1, z.2, z.3, z.4));
    } else if n == 2 && z.0 - a.0 > 6.0 {
        let last = out.pop().unwrap();
        out.push(last);
        out.push((z.0 - 1.3, z.1, z.2, z.3, z.4));
    }
    out.push(shrink(z));
    out
}

#[derive(Clone, Copy)]
enum Paint {
    Body,
    Trim,
    Dark,
    Glass,
    Lamp,
    Tail,
    Metal,
    Rgb(f32, f32, f32),
}

type Part = (Vec<Sec>, Paint, Paint);

/// A repeatable pseudo-random number in 0..1 from an integer (so splatters don't flicker).
fn hash01(mut x: u32) -> f32 {
    x = x.wrapping_mul(0x9E37_79B1) ^ (x >> 15);
    x = x.wrapping_mul(0x85EB_CA6B) ^ (x >> 13);
    x = x.wrapping_mul(0xC2B2_AE35) ^ (x >> 16);
    (x & 0xFFFF) as f32 / 65536.0
}

/// The highest bodywork at length position `l` across all parts: (top, centre across, half
/// width, bottom). None where no part reaches.
fn body_at(parts: &[Part], l: f32) -> Option<(f32, f32, f32, f32)> {
    let mut best: Option<(f32, f32, f32, f32)> = None;
    for (secs, _, _) in parts {
        for w in secs.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
            if l < lo || l > hi {
                continue;
            }
            let k = if hi > lo {
                (l - a.0) / (b.0 - a.0)
            } else {
                0.0
            };
            let mix = |x: f32, y: f32| x + (y - x) * k;
            let s = (mix(a.4, b.4), mix(a.1, b.1), mix(a.2, b.2), mix(a.3, b.3));
            if best.is_none_or(|p| s.0 > p.0) {
                best = Some(s);
            }
        }
    }
    best
}

/// Height of the top of a solid at length position `l` (clamped to its ends).
fn top_at(secs: &[Sec], l: f32) -> f32 {
    for w in secs.windows(2) {
        let (a, b) = (w[0], w[1]);
        if l >= a.0 && l <= b.0 {
            let k = if b.0 > a.0 {
                (l - a.0) / (b.0 - a.0)
            } else {
                1.0
            };
            return a.4 + (b.4 - a.4) * k;
        }
    }
    if l < secs[0].0 {
        secs[0].4
    } else {
        secs[secs.len() - 1].4
    }
}

/// The painted stripes of a livery: thin slabs lying on the bonnet and boot (all of the first
/// solid) and on the flat of the roof (the cabin, when it is painted).
fn livery_parts(parts: &[Part], stripe: usize, color: Color) -> Vec<Part> {
    let paint = Paint::Rgb(color.r, color.g, color.b);
    let mut out: Vec<Part> = vec![];
    let mut lay = |secs: &[Sec], off: f32, hw: f32| {
        let strip: Vec<Sec> = secs
            .iter()
            .map(|s| {
                let w = hw.min(s.2);
                let c = off.signum() * off.abs().min((s.2 - w).max(0.0));
                (s.0, s.1 + c, w, s.4, s.4 + 0.12)
            })
            .collect();
        out.push((strip, paint, paint));
    };
    for &(off, hw) in STRIPES[stripe.min(STRIPES.len() - 1)].1 {
        lay(&parts[0].0, off, hw);
        if let Some((cabin, _, Paint::Body)) = parts.get(1) {
            for w in cabin.windows(2) {
                if (w[0].4 - w[1].4).abs() < 0.3 {
                    lay(w, off, hw);
                }
            }
        }
    }
    out
}

/// Visible add-ons for a car's upgrades, so you can see what a car has bought. The first list
/// rides on the suspension with the body; the second sits on the wheels (already allowing for the
/// body being raised by `raise`).
fn upgrade_parts(
    parts: &[Part],
    u: Look,
    raise: f32,
    wheels: (f32, f32, f32, f32, f32),
) -> (Vec<Part>, Vec<Part>) {
    use Paint::*;
    let (wl_front, wl_back, wc, wr, whw) = wheels;
    let lv = |n: u32| n as f32;
    let block = |l0: f32, l1: f32, c: f32, hw: f32, lo: f32, hi: f32| {
        vec![(l0, c, hw, lo, hi), (l1, c, hw, lo, hi)]
    };
    let mut body: Vec<Part> = vec![];
    let mut ground: Vec<Part> = vec![];
    let main = &parts[0].0;
    let (b, f) = (main[0], main[main.len() - 1]);
    let all = || parts.iter().flat_map(|(s, _, _)| s.iter().copied());

    // Armor: steel bumpers that get deeper and taller, then side skirts from level 3.
    let bumper = if u.armor > 0 {
        0.6 + 0.4 * lv(u.armor)
    } else {
        0.0
    };
    if u.armor > 0 {
        let hi = 3.0 + 0.35 * lv(u.armor);
        // Bumpers curve in towards their outer edge instead of ending square.
        let rounded = |l0: f32, l1: f32| -> Vec<Sec> {
            vec![(l0, 0.0, 7.6, 1.6, hi), (l1, 0.0, 6.4, 2.0, hi - 0.7)]
        };
        body.push((rounded(f.0, f.0 + bumper), Metal, Metal));
        body.push((
            rounded(b.0, b.0 - bumper).into_iter().rev().collect(),
            Metal,
            Metal,
        ));
        if u.armor >= 3 {
            let hw = 0.3 + 0.1 * lv(u.armor);
            for s in [-1.0, 1.0] {
                body.push((
                    {
                        // Skirts taper away at both ends.
                        let (l0, l1) = (wl_back + wr + 0.5, wl_front - wr - 0.5);
                        let c = s * (8.0 + hw);
                        vec![
                            (l0, c, hw * 0.6, 2.4, 3.8),
                            (l0 + 1.5, c, hw, 1.8, 4.4),
                            (l1 - 1.5, c, hw, 1.8, 4.4),
                            (l1, c, hw * 0.6, 2.4, 3.8),
                        ]
                    },
                    Metal,
                    Metal,
                ));
            }
        }
    }

    // Acceleration: exhaust pipes out the back (two, then four), and a blower on the hood from 4.
    if u.accel > 0 {
        let a = lv(u.accel);
        let back = b.0 - bumper - 0.8 - 0.3 * a;
        let offsets: &[f32] = if u.accel >= 3 { &[2.4, 4.0] } else { &[3.0] };
        for &o in offsets {
            for s in [-1.0, 1.0] {
                // A tube that flares at the tip.
                let c = s * o;
                body.push((
                    vec![
                        (back, c, 0.8, 2.2, 3.7),
                        (back + 0.7, c, 0.5, 2.5, 3.4),
                        (b.0 + 0.2, c, 0.45, 2.55, 3.35),
                        (b.0 + 1.0, c, 0.6, 2.4, 3.5),
                    ],
                    Metal,
                    Dark,
                ));
            }
        }
        if u.accel >= 4 {
            let top = top_at(main, 9.0);
            body.push((
                vec![
                    (7.0, 0.0, 1.0, top - 0.3, top + 0.7),
                    (7.8, 0.0, 1.7, top - 0.3, top + 1.6 + 0.3 * a),
                    (9.7, 0.0, 1.7, top - 0.3, top + 1.6 + 0.3 * a),
                    (10.5, 0.0, 1.0, top - 0.3, top + 0.7),
                ],
                Metal,
                Dark,
            ));
        }
    }

    // Top speed: a rear wing above the roofline at the back, taller and wider each level.
    if u.top_speed > 0 {
        let t = lv(u.top_speed);
        let base = all()
            .filter(|s| s.0 <= -10.0)
            .map(|s| s.4)
            .fold(b.4, f32::max);
        let h = base + 1.6 + 0.4 * t;
        let span = 5.5 + 0.5 * t;
        for s in [-1.0, 1.0] {
            body.push((block(-12.8, -12.0, s * 3.0, 0.35, b.4 - 0.5, h), Dark, Dark));
        }
        body.push((
            vec![
                (-14.0 - 0.2 * t, 0.0, span, h, h + 0.5),
                (-11.0, 0.0, span, h + 0.3, h + 0.9),
            ],
            Rgb(0.35, 0.65, 1.0),
            Rgb(0.35, 0.65, 1.0),
        ));
    }

    // Nitro: one red bottle per level strapped along the roof.
    if u.nitro > 0 {
        let cabin = &parts[1.min(parts.len() - 1)].0;
        let mid = (cabin[0].0 + cabin[cabin.len() - 1].0) / 2.0;
        let top = cabin.iter().map(|s| s.4).fold(0.0, f32::max);
        let n = u.nitro as usize;
        for i in 0..n {
            let c = (i as f32 - (n as f32 - 1.0) / 2.0) * 1.5;
            let r = 0.6;
            body.push((
                vec![
                    (mid - 2.6, c, r * 0.6, top, top + 0.9),
                    (mid - 2.2, c, r, top, top + 1.3),
                    (mid + 2.2, c, r, top, top + 1.3),
                    (mid + 2.6, c, r * 0.6, top, top + 0.9),
                ],
                Rgb(1.0, 0.35, 0.2),
                Rgb(1.0, 0.45, 0.25),
            ));
        }
    }

    // Boost: a cyan racing stripe down the middle of the body, wider each level.
    if u.boost > 0 {
        let hw = 0.4 + 0.35 * lv(u.boost);
        let stripe: Vec<Sec> = main
            .iter()
            .map(|s| (s.0, 0.0, hw.min(s.2), s.4, s.4 + 0.12))
            .collect();
        let cyan = Rgb(0.3, 0.9, 0.95);
        body.push((stripe, cyan, cyan));
    }

    // Lowered (sport springs): a dark splitter lip low under the nose, ahead of any bumper.
    if u.lowered > 0 {
        let l0 = f.0 + bumper - 0.6;
        let reach = 0.8 + 0.4 * lv(u.lowered);
        body.push((
            vec![
                (l0, 0.0, 7.4, 1.4, 2.2),
                (l0 + reach, 0.0, 6.6, 1.5, 1.9),
            ],
            Dark,
            Dark,
        ));
    }

    // Lightweight body: a carbon-fibre bonnet from the windscreen to the nose.
    if u.light > 0 && parts.len() > 1 {
        let cabin = &parts[1].0;
        let l0 = cabin[cabin.len() - 1].0;
        let l1 = f.0 - 1.0;
        if l1 > l0 + 2.0 {
            let width_at = |l: f32| -> f32 {
                main.windows(2)
                    .find(|w| l >= w[0].0 && l <= w[1].0)
                    .map_or(f.2, |w| {
                        let k = if w[1].0 > w[0].0 {
                            (l - w[0].0) / (w[1].0 - w[0].0)
                        } else {
                            0.0
                        };
                        w[0].2 + (w[1].2 - w[0].2) * k
                    })
            };
            let hood: Vec<Sec> = (0..=5)
                .map(|i| {
                    let l = l0 + (l1 - l0) * i as f32 / 5.0;
                    let top = top_at(main, l);
                    (l, 0.0, 0.8 * width_at(l), top, top + 0.08)
                })
                .collect();
            let carbon = Rgb(0.16, 0.16, 0.19);
            body.push((hood, carbon, carbon));
        }
    }

    // Tyres: shiny hubcaps on the outside of the (already bigger) wheels.
    if u.tires > 0 {
        let k = 0.3 + 0.06 * lv(u.tires);
        for l in [wl_front, wl_back] {
            for s in [-1.0, 1.0] {
                // Round chrome hubcap, domed by a smaller disc on top.
                let c = s * (wc + whw);
                ground.push((wheel_disc(l, c, 0.15, wr * k * 1.4 + 0.3, wr), Metal, Metal));
                ground.push((
                    wheel_disc(l, c + s * 0.15, 0.1, wr * k * 0.8, wr),
                    Metal,
                    Metal,
                ));
            }
        }
    }

    // Suspension: purple coil struts showing in the gap between wheel and raised body.
    if u.suspension > 0 {
        for l in [wl_front, wl_back] {
            for s in [-1.0, 1.0] {
                ground.push((
                    {
                        // A coil: a rounded post, widest in the middle.
                        let (lo, hi, c) = (wr * 0.8, 2.5 + raise, s * (wc - whw - 0.5));
                        vec![
                            (l - 0.7, c, 0.3, lo, hi),
                            (l - 0.3, c, 0.6, lo, hi),
                            (l + 0.3, c, 0.6, lo, hi),
                            (l + 0.7, c, 0.3, lo, hi),
                        ]
                    },
                    Rgb(0.75, 0.5, 1.0),
                    Rgb(0.75, 0.5, 1.0),
                ));
            }
        }
    }

    // Traction: mud flaps behind the rear wheels, then the front ones too from level 3.
    if u.traction > 0 {
        let hi = 2.6 + raise + 0.3 * lv(u.traction);
        let axles: &[f32] = if u.traction >= 3 {
            &[wl_back, wl_front]
        } else {
            &[wl_back]
        };
        for &l in axles {
            for s in [-1.0, 1.0] {
                let l0 = l - wr - 0.9;
                ground.push((
                    block(l0, l0 + 0.45, s * wc, whw + 0.3, 0.4, hi),
                    Dark,
                    Rgb(0.85, 0.6, 0.35),
                ));
            }
        }
    }

    (body, ground)
}

/// How many different car designs there are.
pub const KINDS: usize = 5;

/// One solid of a car: cross-sections, side paint, top paint.
type Solid = (Vec<Sec>, Paint, Paint);
/// Wheel layout: front position, rear position, distance from centre, radius, half width.
type Wheels = (f32, f32, f32, f32, f32);

/// The shape of each kind of car: solids (cross-sections, side paint, top paint) and the wheels
/// (front position, rear position, distance from centre, radius, half width). The car is about 28
/// long and 16 wide, facing +length.
fn model(kind: usize) -> (Vec<Solid>, Wheels) {
    use Paint::*;
    let mut p: Vec<Solid> = vec![];

    let wheels = match kind % KINDS {
        // Sports coupe: low, wide, with a swooping cabin and a rear wing.
        0 => {
            p.push((
                vec![
                    (-14.0, 0.0, 7.0, 2.0, 5.0),
                    (-10.0, 0.0, 8.0, 2.0, 6.0),
                    (7.0, 0.0, 8.0, 2.0, 6.0),
                    (14.0, 0.0, 6.5, 2.5, 3.8),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-8.0, 0.0, 6.0, 6.0, 6.0),
                    (-5.0, 0.0, 5.5, 6.0, 9.0),
                    (1.0, 0.0, 5.0, 6.0, 9.0),
                    (5.5, 0.0, 6.0, 6.0, 6.0),
                ],
                Glass,
                Body,
            ));
            p.push((
                vec![(-14.0, 0.0, 8.0, 7.6, 8.2), (-11.0, 0.0, 8.0, 7.6, 8.2)],
                Trim,
                Trim,
            ));
            for s in [-1.0, 1.0] {
                p.push((
                    vec![
                        (-13.0, s * 5.5, 0.6, 5.0, 7.6),
                        (-12.0, s * 5.5, 0.6, 5.0, 7.6),
                    ],
                    Dark,
                    Dark,
                ));
            }
            (9.0, -9.0, 8.4, 3.0, 1.8)
        }
        // Pickup truck: tall cab at the front, open bed behind it.
        1 => {
            p.push((
                vec![
                    (-14.0, 0.0, 8.0, 2.0, 4.0),
                    (-2.0, 0.0, 8.0, 2.0, 4.0),
                    (-2.0, 0.0, 8.0, 2.0, 5.2),
                    (14.0, 0.0, 8.0, 2.0, 4.4),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-3.0, 0.0, 7.0, 5.2, 9.8),
                    (3.0, 0.0, 7.0, 5.2, 9.8),
                    (7.0, 0.0, 7.0, 5.2, 5.4),
                ],
                Glass,
                Body,
            ));
            for s in [-1.0, 1.0] {
                p.push((
                    vec![
                        (-14.0, s * 7.2, 0.8, 4.0, 6.4),
                        (-3.0, s * 7.2, 0.8, 4.0, 6.4),
                    ],
                    Trim,
                    Trim,
                ));
            }
            p.push((
                vec![(-14.0, 0.0, 8.0, 4.0, 6.4), (-13.2, 0.0, 8.0, 4.0, 6.4)],
                Trim,
                Trim,
            ));
            (9.0, -9.0, 8.4, 3.6, 2.0)
        }
        // Hatchback: short, boxy and upright.
        2 => {
            p.push((
                vec![
                    (-13.5, 0.0, 7.5, 2.0, 5.5),
                    (11.0, 0.0, 7.5, 2.0, 5.5),
                    (14.0, 0.0, 7.0, 2.0, 4.4),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-12.5, 0.0, 7.0, 5.5, 6.5),
                    (-11.0, 0.0, 6.8, 5.5, 10.2),
                    (1.0, 0.0, 6.8, 5.5, 10.2),
                    (6.0, 0.0, 7.0, 5.5, 5.8),
                ],
                Glass,
                Body,
            ));
            (9.0, -9.0, 8.0, 2.8, 1.7)
        }
        // Open-wheel racer: narrow body, big wings, exposed wheels.
        3 => {
            p.push((
                vec![
                    (-9.0, 0.0, 3.2, 3.0, 6.0),
                    (0.0, 0.0, 3.2, 3.0, 6.5),
                    (10.0, 0.0, 2.6, 3.0, 4.5),
                    (15.0, 0.0, 1.6, 3.0, 3.6),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-5.0, 0.0, 2.4, 6.0, 6.0),
                    (-3.0, 0.0, 2.2, 6.0, 8.4),
                    (1.0, 0.0, 2.2, 6.0, 8.4),
                    (3.0, 0.0, 2.4, 6.0, 6.0),
                ],
                Dark,
                Dark,
            ));
            p.push((
                vec![(13.5, 0.0, 9.0, 2.5, 3.6), (15.5, 0.0, 9.0, 2.5, 3.6)],
                Trim,
                Trim,
            ));
            p.push((
                vec![(-14.0, 0.0, 8.0, 7.0, 8.6), (-11.0, 0.0, 8.0, 7.0, 8.6)],
                Trim,
                Trim,
            ));
            p.push((
                vec![(-13.0, 0.0, 0.8, 3.0, 7.0), (-12.0, 0.0, 0.8, 3.0, 7.0)],
                Dark,
                Dark,
            ));
            p.push((
                vec![(8.6, 0.0, 8.0, 3.2, 4.2), (9.4, 0.0, 8.0, 3.2, 4.2)],
                Dark,
                Dark,
            ));
            p.push((
                vec![(-9.4, 0.0, 8.0, 3.2, 4.2), (-8.6, 0.0, 8.0, 3.2, 4.2)],
                Dark,
                Dark,
            ));
            (9.0, -9.0, 8.8, 3.4, 2.2)
        }
        // Muscle car: long hood with a scoop, small cabin set back, ducktail spoiler.
        _ => {
            p.push((
                vec![
                    (-14.0, 0.0, 8.0, 2.0, 6.0),
                    (-3.0, 0.0, 8.0, 2.0, 6.4),
                    (13.0, 0.0, 8.0, 2.0, 5.2),
                    (14.5, 0.0, 7.5, 2.5, 4.0),
                ],
                Body,
                Body,
            ));
            p.push((
                vec![
                    (-9.0, 0.0, 7.0, 6.4, 6.4),
                    (-6.5, 0.0, 6.2, 6.4, 9.6),
                    (-2.0, 0.0, 6.2, 6.4, 9.6),
                    (1.5, 0.0, 7.0, 6.4, 6.4),
                ],
                Glass,
                Body,
            ));
            p.push((
                vec![(3.0, 0.0, 3.0, 5.9, 7.4), (8.0, 0.0, 3.0, 5.6, 7.0)],
                Dark,
                Dark,
            ));
            p.push((
                vec![(-14.0, 0.0, 7.5, 6.0, 6.6), (-12.0, 0.0, 7.5, 6.0, 6.8)],
                Trim,
                Trim,
            ));
            (9.5, -9.5, 8.4, 3.2, 1.9)
        }
    };
    // Taper the nose and tail of the painted shell (not wings, glass or trim) so it is not a box.
    for solid in p.iter_mut() {
        if matches!(solid.1, Body) && solid.0.len() >= 2 {
            solid.0 = soften(&solid.0);
        }
    }
    if kind % KINDS != 3 {
        // Headlights and tail lights on the first solid's ends.
        let body = &p[0].0;
        let (b, f) = (body[0], body[body.len() - 1]);
        for s in [-1.0, 1.0] {
            p.push((
                vec![
                    (f.0 - 0.6, s * 5.0, 1.6, f.4 - 1.8, f.4 - 0.5),
                    (f.0 + 0.1, s * 5.0, 1.6, f.4 - 1.8, f.4 - 0.5),
                ],
                Lamp,
                Lamp,
            ));
            p.push((
                vec![
                    (b.0 - 0.1, s * 5.0, 1.8, b.4 - 2.0, b.4 - 0.8),
                    (b.0 + 0.6, s * 5.0, 1.8, b.4 - 2.0, b.4 - 0.8),
                ],
                Tail,
                Tail,
            ));
        }
    }
    (p, wheels)
}

/// Knock cars into each other: each car is two overlapping circles (nose and tail). Overlaps are
/// pushed apart and the cars swap momentum, so a hit from behind shoves the car in front forwards,
/// a side hit throws it sideways and an off-centre hit sets it spinning. Returns where cars hit
/// and how hard.
pub fn collide(cars: &mut [Car]) -> Vec<(Vec2, f32)> {
    const R: f32 = 8.5;
    let mut hits = vec![];
    for i in 0..cars.len() {
        for j in (i + 1)..cars.len() {
            if cars[i].pos.distance(cars[j].pos) > 40.0 || (cars[i].z - cars[j].z).abs() > 8.0 {
                continue;
            }
            let circles = |c: &Car| {
                let f = vec2(c.angle.cos(), c.angle.sin());
                [c.pos + f * 6.0, c.pos - f * 6.0]
            };
            let (ci, cj) = (circles(&cars[i]), circles(&cars[j]));
            let mut deepest: Option<(Vec2, f32, Vec2)> = None;
            for a in ci {
                for b in cj {
                    let d = b - a;
                    let len = d.length();
                    let overlap = 2.0 * R - len;
                    if len > 0.001 && overlap > 0.0 && deepest.is_none_or(|x| overlap > x.1) {
                        deepest = Some((d / len, overlap, (a + b) / 2.0));
                    }
                }
            }
            if let Some((n, overlap, at)) = deepest {
                // Push clear of the overlap plus a small gap so cars do not stay locked together.
                let push = overlap * 0.5 + 1.0;
                cars[i].pos -= n * push;
                cars[j].pos += n * push;
                let approach = (cars[j].velocity() - cars[i].velocity()).dot(n);
                if approach < 6.0 {
                    // equal masses, a lively bounce; slow, resting or drifting-together contacts
                    // still get a kick apart so a pair can never wedge or push each other along
                    let dv = n * (-approach * 0.8).max(25.0);
                    cars[i].shove(-dv, at);
                    cars[j].shove(dv, at);
                    if approach < 0.0 {
                        hits.push((at, -approach));
                    }
                }
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::WHITE;

    fn car_at(pos: Vec2, angle: f32) -> Car {
        Car::new(pos, angle, WHITE, false)
    }

    #[test]
    fn tune_round_trips_and_clamps() {
        let mut t = Tune::default();
        t.buy(1, 2);
        t.buy(3, 1);
        t.fit(3, 0);
        t.turn_dial(0, -9);
        t.turn_dial(2, 2);
        assert_eq!(Tune::from_array(t.to_array()), t);
        assert_eq!(
            t.dial,
            [0, DIAL_MID, DIAL_MID + 2, DIAL_MID, DIAL_MID, DIAL_MID, DIAL_MID]
        );
        // Garbage: unowned parts are never fitted and dials stay in range.
        let bad = Tune::from_array([2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 99, 99, 99, 99, 99, 99, 99]);
        assert_eq!(bad.fitted, [0; SLOTS]);
        assert_eq!(bad.dial, [DIAL_MAX; DIALS]);
        assert!(bad.is_owned(0, 0));
    }

    #[test]
    fn stock_stats_sit_in_the_middle() {
        assert_eq!(Mods::default().stats()[..7], [0.5; 7]);
        let mut t = Tune::default();
        t.buy(4, 2); // roll cage: tougher, slower to accelerate
        let s = t.mods().stats();
        assert!(s[4] > 0.5 && s[0] < 0.5);
    }

    #[test]
    fn stock_tune_changes_nothing() {
        assert_eq!(Tune::default().mods(), Mods::default());
        let mut c = car_at(Vec2::ZERO, 0.0);
        let (top, full) = (c.top_speed(), c.nitro_fuel);
        Tune::default().apply(&mut c);
        assert_eq!((c.top_speed(), c.nitro_fuel), (top, full));
    }

    #[test]
    fn parts_and_dials_trade_off() {
        let mut t = Tune::default();
        t.buy(0, 1); // turbo
        let mut c = car_at(Vec2::ZERO, 0.0);
        let stock_top = c.top_speed();
        t.apply(&mut c);
        assert!(c.top_speed() > stock_top);
        let mut short = Tune::default();
        short.turn_dial(0, -2);
        let (mut a, mut b) = (car_at(Vec2::ZERO, 0.0), car_at(Vec2::ZERO, 0.0));
        short.apply(&mut a);
        Tune::default().apply(&mut b);
        assert!(a.accel() > b.accel() && a.top_speed() < b.top_speed());
        // A big armour upgrade plus a roll cage cannot make walls free.
        let mut cage = Tune::default();
        cage.buy(4, 2);
        let mut c = car_at(Vec2::ZERO, 0.0);
        cage.apply(&mut c);
        assert!(c.armor_level() > 0.0 && c.armor_level() <= 6.0);
    }

    #[test]
    fn new_dials_trade_off() {
        let at = |dial: usize, steps: i32| {
            let mut t = Tune::default();
            t.turn_dial(dial, steps);
            t.mods()
        };
        // Low tyre pressure: more traction on loose ground, less top speed.
        assert!(at(3, -2).traction > 0.0 && at(3, -2).top < 1.0);
        // High ride height: rides out rough ground, loses top speed.
        assert!(at(4, 2).susp > 0.0 && at(4, 2).top < 1.0);
        // Strong brakes stop harder but cost a little acceleration.
        assert!(at(5, 2).brake > 1.0 && at(5, 2).accel < 1.0);
        assert!(at(5, -2).brake < 1.0);
        // Locked differential: traction up, turning down.
        assert!(at(6, 2).traction > 0.0 && at(6, 2).turn < 1.0);
    }

    /// A tune with the drift dial (differential) turned `steps` towards loose.
    fn drift_tune(steps: i32) -> Tune {
        let mut t = Tune::default();
        t.turn_dial(6, steps);
        t
    }

    #[test]
    fn drift_setup_has_a_sweet_spot() {
        let stock = Tune::default().mods().drift_quality();
        let sweet = drift_tune(3).mods().drift_quality();
        assert!(stock < 0.1, "a stock car hardly drifts ({stock})");
        assert!(sweet > 0.9, "a locked diff drifts well ({sweet})");
        // Everything turned loose on a muscle car is past the sweet spot: it spins instead.
        let mut wild = drift_tune(3);
        wild.turn_dial(1, -3);
        wild.turn_dial(2, 3);
        wild.turn_dial(3, 3);
        let wild = wild.mods_for(4);
        assert!(wild.loose > DRIFT_SWEET && wild.drift_quality() < sweet);
        // The shop shows it as its own bar.
        assert_eq!(drift_tune(3).mods().stats()[7], sweet);
    }

    #[test]
    fn a_tuned_car_carries_speed_and_earns_nitro_in_a_drift() {
        // The same slide, scrubbed down to the same sideways speed, on a stock and a tuned car.
        let run = |t: Tune| {
            let mut c = car_at(Vec2::ZERO, 0.0);
            t.apply(&mut c);
            c.nitro_fuel = 0.0;
            c.speed = 150.0;
            c.knock = vec2(0.0, 30.0);
            let before = vec2(150.0, 70.0);
            let slip = 70.0f32.atan2(150.0);
            let hard = c.drift_step(0.1, slip, 1.0, before);
            (c.speed, c.nitro_fuel, hard)
        };
        let (stock_v, stock_n, stock_d) = run(Tune::default());
        let (tuned_v, tuned_n, tuned_d) = run(drift_tune(3));
        assert!(stock_v > 150.0 && tuned_v > stock_v, "{stock_v} {tuned_v}");
        // Never faster than the slide's own momentum.
        assert!(tuned_v <= vec2(150.0, 70.0).length());
        assert!(tuned_n > 2.0 * stock_n && stock_n > 0.0);
        assert!(stock_d > 0.0 && stock_d == tuned_d);
        // Off the throttle there is no carry and no nitro.
        let mut c = car_at(Vec2::ZERO, 0.0);
        drift_tune(3).apply(&mut c);
        c.nitro_fuel = 0.0;
        c.speed = 150.0;
        c.drift_step(0.1, 0.4, 0.0, vec2(150.0, 70.0));
        assert_eq!((c.speed, c.nitro_fuel), (150.0, 0.0));
    }

    #[test]
    fn a_brake_stab_while_steering_flicks_the_tail_out() {
        let mut c = car_at(Vec2::ZERO, 0.0);
        c.speed = 180.0;
        c.flick(1.0);
        assert_eq!(c.spin, 0.0, "no brake, no flick");
        c.handbrake = true;
        c.flick(1.0);
        let kick = c.spin;
        assert!(kick > 0.0, "swings into the turn");
        c.flick(1.0);
        assert_eq!(c.spin, kick, "holding the brake does not flick again");
        // Too slow, or not steering: just a brake.
        let mut slow = car_at(Vec2::ZERO, 0.0);
        slow.speed = 40.0;
        slow.handbrake = true;
        slow.flick(-1.0);
        let mut straight = car_at(Vec2::ZERO, 0.0);
        straight.speed = 180.0;
        straight.handbrake = true;
        straight.flick(0.0);
        assert_eq!((slow.spin, straight.spin), (0.0, 0.0));
        // A loose car swings further.
        let mut loose = car_at(Vec2::ZERO, 0.0);
        drift_tune(3).apply(&mut loose);
        loose.speed = 180.0;
        loose.handbrake = true;
        loose.flick(-1.0);
        assert!(-loose.spin > kick);
    }

    #[test]
    fn braking_stops_at_zero() {
        let mut c = car_at(Vec2::ZERO, 0.0);
        c.speed = 50.0;
        c.brake(1.0);
        assert_eq!(c.speed, 0.0);
        c.air = true;
        c.speed = 50.0;
        c.brake(1.0);
        assert_eq!(c.speed, 50.0, "no braking in the air");
    }

    #[test]
    fn nitro_burns_down_and_runs_out() {
        let mut c = car_at(Vec2::ZERO, 0.0);
        let full = c.nitro_charges();
        assert!(full > 0.0);
        assert!(c.burn_nitro(0.5));
        assert!(c.nitro_charges() < full);
        while c.burn_nitro(1.0) {}
        assert_eq!(c.nitro_fuel, 0.0);
        assert!(!c.burn_nitro(0.1), "an empty tank gives no boost");
    }

    #[test]
    fn shove_from_behind_adds_speed() {
        let mut c = car_at(Vec2::ZERO, 0.0);
        c.speed = 10.0;
        c.shove(vec2(20.0, 0.0), c.pos);
        assert!((c.speed - 30.0).abs() < 1e-3);
        assert!(c.knock.length() < 1e-3);
        assert_eq!(
            c.spin, 0.0,
            "a hit through the centre does not spin the car"
        );
    }

    #[test]
    fn collide_pushes_overlapping_cars_apart() {
        let mut cars = vec![car_at(vec2(0.0, 0.0), 0.0), car_at(vec2(14.0, 0.0), 0.0)];
        cars[0].speed = 100.0; // rear car runs into the one in front
        let before = cars[0].pos.distance(cars[1].pos);
        let hits = collide(&mut cars);
        assert_eq!(hits.len(), 1);
        assert!(cars[0].pos.distance(cars[1].pos) > before);
        assert!(cars[1].speed > 0.0, "the car in front is shoved forwards");
        assert!(cars[0].speed < 100.0, "the car behind loses speed");
    }

    #[test]
    fn bounce_depends_on_design_parts_and_dials() {
        let springs = |kind: usize, tune: Tune| {
            let mut car = car_at(Vec2::ZERO, 0.0);
            car.kind = kind;
            tune.apply(&mut car);
            car.springs()
        };
        let stock = Tune::default();
        // Every design rides differently; the pickup heaves most and the open-wheeler least.
        let travel: Vec<f32> = (0..KINDS).map(|k| springs(k, stock).travel).collect();
        assert!(travel.iter().all(|&t| t <= travel[1] && t >= travel[3]));
        for a in 0..KINDS {
            for b in a + 1..KINDS {
                assert_ne!(travel[a], travel[b]);
            }
        }
        let with = |slot: usize, option: usize| {
            let mut t = stock;
            t.buy(slot, option);
            springs(0, t)
        };
        let plain = springs(0, stock);
        let (rally, sport) = (with(2, 1), with(2, 2));
        assert!(rally.travel > plain.travel && rally.rate < plain.rate);
        assert!(sport.travel < plain.travel && sport.rate > plain.rate);
        assert!(sport.damping > plain.damping);
        // Raising the ride height makes it bouncier.
        let mut high = stock;
        high.turn_dial(4, 3);
        assert!(springs(0, high).travel > plain.travel);
    }

    #[test]
    fn collide_ignores_distant_and_airborne_cars() {
        let mut far = vec![car_at(vec2(0.0, 0.0), 0.0), car_at(vec2(100.0, 0.0), 0.0)];
        assert!(collide(&mut far).is_empty());
        let mut above = vec![car_at(vec2(0.0, 0.0), 0.0), car_at(vec2(5.0, 0.0), 0.0)];
        above[1].z = 20.0;
        assert!(collide(&mut above).is_empty());
    }

    /// Run a full race of identical stock cars driven by AI of different skill, the same way the
    /// game does (traffic, knocks, nitro). Returns each car's finishing time.
    fn race(seed: u64, drivers: &[(f32, Personality)]) -> Vec<f32> {
        race_hits(seed, drivers).0
    }

    /// `race`, also counting the knocks between cars (hits harder than a nudge).
    fn race_hits(seed: u64, drivers: &[(f32, Personality)]) -> (Vec<f32>, usize) {
        rand::srand(seed);
        let track = Track::generate();
        let p0 = track.points[0];
        let dir = (track.points[1] - p0).normalize();
        let nrm = vec2(-dir.y, dir.x);
        let mut cars: Vec<Car> = drivers
            .iter()
            .enumerate()
            .map(|(i, &(skill, personality))| {
                let at = p0 - dir * (20.0 + 28.0 * (i / 2) as f32)
                    + nrm * if i % 2 == 0 { -16.0 } else { 16.0 };
                let mut c = car_at(at, dir.y.atan2(dir.x));
                c.skill = skill;
                c.personality = personality;
                c
            })
            .collect();
        let mut times = vec![f32::INFINITY; cars.len()];
        let mut hits = 0;
        let dt = 1.0 / 60.0;
        let mut t = 0.0;
        while t < 400.0 && times.iter().any(|t| t.is_infinite()) {
            for i in 0..cars.len() {
                let ai = cars[i].ai_controls(&track, &cars);
                let c = &mut cars[i];
                if ai.brake {
                    c.brake(dt);
                }
                if ai.nitro {
                    c.burn_nitro(dt);
                }
                c.update(dt, ai.throttle, ai.steer, &track);
                if c.lap >= LAPS && c.place.is_none() {
                    c.place = Some(1);
                    times[i] = t;
                }
            }
            hits += collide(&mut cars).iter().filter(|h| h.1 > 15.0).count();
            t += dt;
        }
        (times, hits)
    }

    /// Tuning aid: how often a pack of tidy drivers knocks into each other.
    /// `cargo test --release bench_knocks -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_knocks() {
        let _guard = rand::test_lock();
        use Personality::*;
        let mut hits = 0;
        let mut time = 0.0;
        for seed in 1..=8u64 {
            let grid = [
                (0.3, Steady),
                (0.6, Hurricane),
                (0.9, Steady),
                (0.6, Jammin),
            ];
            let (t, h) = race_hits(seed, &grid);
            hits += h;
            time += t.iter().sum::<f32>();
        }
        println!("knocks {hits}, total time {time:.0}");
    }

    #[test]
    fn ai_finishes_races_and_skill_decides_the_order() {
        let _guard = rand::test_lock();
        let mut total = [0.0; 3];
        for seed in [2u64, 5, 11] {
            let s = Personality::Steady;
            let times = race(seed, &[(0.0, s), (0.5, s), (1.0, s), (1.0, s)]);
            for (i, t) in times.iter().enumerate() {
                assert!(t.is_finite(), "seed {seed}: car {i} never finished");
            }
            for k in 0..3 {
                total[k] += times[k];
            }
        }
        assert!(
            total[0] > total[1] && total[1] > total[2],
            "better drivers should be faster in the same car: {total:?}"
        );
    }

    /// Every style of driver gets round, even in a pack (seed 7 once left a car stalled on a
    /// steep climb; seeds 3 and 8 make figure-8 tracks, so cars leap the crossing).
    #[test]
    fn every_personality_finishes_in_traffic() {
        let _guard = rand::test_lock();
        use Personality::*;
        for seed in [3u64, 7, 8] {
            let grid = [
                (0.9, Jammin),
                (0.9, Steady),
                (0.9, Madman),
                (0.9, Hurricane),
            ];
            let times = race(seed, &grid);
            for (t, (_, p)) in times.iter().zip(grid) {
                assert!(t.is_finite(), "seed {seed}: {p:?} never finished");
            }
        }
    }

    /// At a crossing the horizontal road jumps the other one: a car driving flat out over the
    /// ramps leaves the ground above the crossing and lands on the far side.
    #[test]
    fn cars_leap_the_crossing() {
        let _guard = rand::test_lock();
        let mut jumps = 0;
        for seed in 1..=80u64 {
            rand::srand(seed);
            let track = Track::generate();
            let pts = &track.points;
            let n = pts.len();
            // The crossing: two waypoints almost on top of each other, far apart round the lap.
            if track.bridge() {
                continue; // roads on different levels: no turning from one onto the other
            }
            let Some((a, b)) = (0..n)
                .flat_map(|i| (i + 20..n).map(move |j| (i, j)))
                .find(|&(i, j)| pts[i].distance(pts[j]) < 25.0 && n - j + i > 20)
            else {
                continue;
            };
            let horizontal = |k: usize| {
                (pts[(k + 1) % n] - pts[(k + n - 1) % n])
                    .normalize()
                    .x
                    .abs()
                    > 0.9
            };
            let k = if horizontal(a) { a } else { b };
            assert!(
                horizontal(k),
                "seed {seed}: neither road at the crossing is horizontal"
            );
            let cross = pts[k];
            let dir = (pts[(k + 1) % n] - pts[(k + n - 1) % n]).normalize();
            // (start on the straight cell just before the ramp, already at speed)
            let mut c = car_at(cross - dir * 175.0, dir.y.atan2(dir.x));
            c.speed = 280.0;
            let (mut flew, mut past) = (false, false);
            for _ in 0..60 * 8 {
                c.update(1.0 / 60.0, 1.0, 0.0, &track);
                let along = (c.pos - cross).dot(dir);
                flew |= c.air && along.abs() < 80.0;
                past |= along > 100.0;
            }
            assert!(past, "seed {seed}: car never got across the crossing");
            // At the crossing a car can turn onto the other road instead of being kept on its own.
            let mut t = car_at(cross, dir.y.atan2(dir.x));
            t.speed = 120.0;
            let mut ramp = false;
            for _ in 0..300 {
                let heading = vec2(t.angle.cos(), t.angle.sin());
                if heading.dot(dir) < 0.15 {
                    break;
                }
                t.update(1.0 / 60.0, 1.0, 1.0, &track);
                ramp |= t.air;
            }
            for _ in 0..90 {
                t.update(1.0 / 60.0, 1.0, 0.0, &track);
                ramp |= t.air;
            }
            let off = (t.pos - cross).dot(vec2(-dir.y, dir.x)).abs();
            // (a ramp crossing is exempt: the trench walls throw a car into the air if it turns)
            assert!(
                ramp || off > 100.0,
                "seed {seed}: car could not turn onto the other road ({off})"
            );
            jumps += usize::from(flew);
        }
        assert!(jumps > 0, "no car ever left the ground over a crossing");
    }

    /// Driving against the flow gets a warning, and never counts a lap, even over the line.
    #[test]
    fn wrong_way_warns_and_never_finishes_a_lap() {
        let _guard = rand::test_lock();
        rand::srand(2);
        let track = Track::generate();
        let p0 = track.points[0];
        let dir = (track.points[1] - p0).normalize();
        let mut c = car_at(p0 + dir * 60.0, (-dir).y.atan2((-dir).x));
        c.speed = 150.0;
        c.next_wp = 0; // as if about to finish the lap
        let mut warned = false;
        for _ in 0..90 {
            c.update(1.0 / 60.0, 1.0, 0.0, &track);
            warned |= c.wrong_way();
        }
        assert!(warned, "no wrong-way warning");
        assert_eq!(c.lap, 0, "a wrong-way car finished a lap");
        // Facing the right way, the same car does not warn.
        let mut ok = car_at(p0 - dir * 60.0, dir.y.atan2(dir.x));
        ok.speed = 150.0;
        for _ in 0..30 {
            ok.update(1.0 / 60.0, 1.0, 0.0, &track);
        }
        assert!(!ok.wrong_way());
    }

    /// Looking ahead to waypoints beyond the finish line must not count the lap early.
    #[test]
    fn lap_counts_only_once_past_the_line() {
        let _guard = rand::test_lock();
        rand::srand(2);
        let track = Track::generate();
        let n = track.points.len();
        let p0 = track.points[0];
        let dir = (track.points[1] - p0).normalize();
        let mut c = car_at(p0 - dir * 60.0, dir.y.atan2(dir.x));
        c.is_player = true;
        c.speed = 150.0;
        c.next_wp = n - 3;
        for _ in 0..60 {
            c.update(1.0 / 60.0, 1.0, 0.0, &track);
            if c.lap > 0 {
                break;
            }
        }
        assert_eq!(c.lap, 1, "crossing the line counts the lap");
        assert!((c.pos - p0).dot(dir) >= 0.0, "lap counted before the line");
    }

    #[test]
    fn jammin_saves_nitro_for_the_last_lap() {
        let _guard = rand::test_lock();
        rand::srand(4);
        let track = Track::generate();
        let p0 = track.points[0];
        let dir = (track.points[1] - p0).normalize();
        let mut c = car_at(p0 - dir * 20.0, dir.y.atan2(dir.x));
        c.personality = Personality::Jammin;
        let full = c.nitro_fuel;
        let dt = 1.0 / 60.0;
        for _ in 0..60 * 400 {
            if c.lap + 1 >= LAPS {
                break;
            }
            let ai = c.ai_controls(&track, &[]);
            if ai.nitro {
                c.burn_nitro(dt);
            }
            c.update(dt, ai.throttle, ai.steer, &track);
        }
        assert_eq!(c.lap + 1, LAPS, "reached the last lap");
        assert_eq!(c.nitro_fuel, full, "no nitro burnt before the last lap");
    }

    /// The autopilot drives the player's car as well as a rival drives theirs. (The player's lap
    /// counter ticks waypoints off early round sharp bends, which once made it turn in too soon.)
    #[test]
    fn autopilot_drives_the_player_car_like_a_rival() {
        let _guard = rand::test_lock();
        let mut times = [0.0; 2];
        for (slot, player) in [false, true].into_iter().enumerate() {
            for seed in [1u64, 3, 6] {
                rand::srand(seed);
                let track = Track::generate();
                let p0 = track.points[0];
                let dir = (track.points[1] - p0).normalize();
                let mut c = car_at(p0 - dir * 20.0, dir.y.atan2(dir.x));
                c.is_player = player;
                let dt = 1.0 / 60.0;
                let mut t = 0.0;
                while c.lap < 2 && t < 300.0 {
                    let ai = c.ai_controls(&track, &[]);
                    if ai.brake {
                        c.brake(dt);
                    }
                    c.update(dt, ai.throttle, ai.steer, &track);
                    t += dt;
                }
                times[slot] += t;
            }
        }
        assert!(
            times[1] < times[0] * 1.05,
            "player car on autopilot is much slower than a rival: {times:?}"
        );
    }

    /// Tuning aid: total race times per personality at the same skill, alone and in a pack.
    /// They should stay within a few percent of each other. `cargo test --release -- --ignored`
    #[test]
    #[ignore]
    fn bench_personalities() {
        let _guard = rand::test_lock();
        use Personality::*;
        let all = [Steady, Madman, Hurricane, Jammin];
        for skill in [0.3, 0.9] {
            // Each personality alone, then all four in one race (rotating grid slots).
            let mut alone = [0.0; 4];
            let mut together = [0.0; 4];
            for seed in 1..=8u64 {
                for (k, &p) in all.iter().enumerate() {
                    alone[k] += race(seed, &[(skill, p)])[0];
                }
                let r = seed as usize % 4;
                let grid: Vec<_> = (0..4).map(|i| (skill, all[(i + r) % 4])).collect();
                let t = race(seed, &grid);
                for i in 0..4 {
                    together[(i + r) % 4] += t[i];
                }
            }
            println!(
                "skill {skill}: alone {alone:?}
           together {together:?}"
            );
        }
    }

    #[test]
    fn ai_uses_its_nitro() {
        let _guard = rand::test_lock();
        rand::srand(3);
        let track = Track::generate();
        let p0 = track.points[0];
        let dir = (track.points[1] - p0).normalize();
        let mut c = car_at(p0 - dir * 20.0, dir.y.atan2(dir.x));
        let full = c.nitro_fuel;
        let dt = 1.0 / 60.0;
        for _ in 0..60 * 60 {
            let ai = c.ai_controls(&track, &[]);
            if ai.nitro {
                c.burn_nitro(dt);
            }
            c.update(dt, ai.throttle, ai.steer, &track);
        }
        assert!(
            c.nitro_fuel < full,
            "an expert should boost somewhere in a minute"
        );
    }
}
