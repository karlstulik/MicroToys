//! Small drawing helpers shared by the game code: a plain RGBA colour, a CPU-side triangle mesh
//! that is uploaded to Bevy, and a tiny random number generator.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::Mesh;
use std::sync::LazyLock;

/// Plain sRGB colour with components in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Color { r, g, b, a }
    }

    pub fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color::new(
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        )
    }

    /// As a Bevy colour, for UI and clear colours.
    pub fn bevy(self) -> bevy::prelude::Color {
        bevy::prelude::Color::srgba(self.r, self.g, self.b, self.a)
    }

    /// Vertex colours are linear in Bevy; ours are sRGB, so convert to keep the look unchanged.
    fn linear(self) -> [f32; 4] {
        // This runs for every vertex of every frame, where `powf` is far too slow for older
        // computers, so it reads a table and blends between the two nearest entries.
        static TABLE: LazyLock<[f32; LINEAR_STEPS + 2]> =
            LazyLock::new(|| std::array::from_fn(|i| srgb_to_linear(i as f32 / LINEAR_STEPS as f32)));
        let table = &*TABLE;
        let f = |c: f32| {
            if (0.0..=1.0).contains(&c) {
                let x = c * LINEAR_STEPS as f32;
                let i = x as usize;
                table[i] + (table[i + 1] - table[i]) * (x - i as f32)
            } else {
                srgb_to_linear(c)
            }
        };
        [f(self.r), f(self.g), f(self.b), self.a]
    }
}

/// Entries per unit of colour in `Color::linear`'s table.
const LINEAR_STEPS: usize = 1024;

/// The exact sRGB to linear curve.
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
pub const RED: Color = Color::new(0.90, 0.16, 0.22, 1.0);
pub const GREEN: Color = Color::new(0.0, 0.89, 0.19, 1.0);
pub const BLUE: Color = Color::new(0.0, 0.47, 0.95, 1.0);
pub const YELLOW: Color = Color::new(0.99, 0.98, 0.0, 1.0);
pub const ORANGE: Color = Color::new(1.0, 0.63, 0.0, 1.0);
pub const LIGHTGRAY: Color = Color::new(0.78, 0.78, 0.78, 1.0);

/// A triangle mesh built on the CPU. Positions are already in screen space (see `track::project3`).
#[derive(Default)]
pub struct GMesh {
    pub pos: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

impl GMesh {
    pub fn clear(&mut self) {
        self.pos.clear();
        self.uv.clear();
        self.col.clear();
        self.idx.clear();
    }

    /// Add one vertex; returns its index.
    pub fn push(&mut self, pos: [f32; 3], uv: [f32; 2], col: Color) -> u32 {
        self.pos.push(pos);
        self.uv.push(uv);
        self.col.push(col.linear());
        (self.pos.len() - 1) as u32
    }

    /// Triangulate the vertices from `first` to the end as a fan.
    pub fn fan_from(&mut self, first: u32) {
        let last = self.pos.len() as u32;
        for k in first + 1..last - 1 {
            self.idx.extend([first, k, k + 1]);
        }
    }

    pub fn to_bevy(&self) -> Mesh {
        let mut m = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        // Bevy warns about any mesh with no vertices, even one that is hidden. An empty mesh
        // gets one zero-area triangle instead: it draws nothing, and the warning goes away.
        if self.idx.is_empty() {
            let placeholder = GMesh {
                pos: vec![[0.0; 3]; 3],
                uv: vec![[0.0; 2]; 3],
                col: vec![[0.0; 4]; 3],
                idx: vec![0, 1, 2],
            };
            placeholder.write(&mut m);
        } else {
            self.write(&mut m);
        }
        m
    }

    /// Replace the contents of an existing Bevy mesh.
    pub fn write(&self, m: &mut Mesh) {
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos.clone());
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv.clone());
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.col.clone());
        m.insert_indices(Indices::U32(self.idx.clone()));
    }
}

/// Random numbers with a global seed, same shape as macroquad's `rand` module.
pub mod rng {
    use std::sync::atomic::{AtomicU64, Ordering};

    static STATE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

    pub fn srand(seed: u64) {
        STATE.store(
            seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x9E37_79B9_7F4A_7C15,
            Ordering::Relaxed,
        );
    }

    /// Serialises tests that seed the shared generator, so each sees its own sequence.
    #[cfg(test)]
    pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn step(mut x: u64) -> u64 {
        // xorshift64*
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        x
    }

    fn next() -> u64 {
        // Atomic read-modify-write, so systems on different threads never draw the same number.
        let prev = STATE
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |x| Some(step(x)))
            .unwrap_or_else(|x| x);
        step(prev).wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn unit() -> f32 {
        (next() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub trait RandomRange: Sized {
        fn gen_range(low: Self, high: Self) -> Self;
    }

    macro_rules! int_range {
        ($($t:ty),*) => {$(
            impl RandomRange for $t {
                fn gen_range(low: $t, high: $t) -> $t {
                    if high <= low {
                        return low;
                    }
                    let span = (high as i128 - low as i128) as u128;
                    (low as i128 + (next() as u128 % span) as i128) as $t
                }
            }
        )*};
    }
    int_range!(i32, u32, usize, u16, u8, i64);

    impl RandomRange for f32 {
        fn gen_range(low: f32, high: f32) -> f32 {
            low + (high - low) * unit()
        }
    }

    pub fn gen_range<T: RandomRange>(low: T, high: T) -> T {
        T::gen_range(low, high)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn same_seed_same_sequence() {
            let _guard = test_lock();
            srand(7);
            let a: Vec<u32> = (0..16).map(|_| gen_range(0, 1000)).collect();
            srand(7);
            let b: Vec<u32> = (0..16).map(|_| gen_range(0, 1000)).collect();
            assert_eq!(a, b);
        }

        #[test]
        fn ranges_stay_in_bounds() {
            let _guard = test_lock();
            srand(3);
            for _ in 0..1000 {
                let i = gen_range(-5i32, 5);
                assert!((-5..5).contains(&i));
                let f = gen_range(1.0f32, 2.0);
                assert!((1.0..=2.0).contains(&f));
            }
            assert_eq!(gen_range(4usize, 4), 4, "empty range returns the low end");
            assert_eq!(gen_range(9u8, 2), 9, "reversed range returns the low end");
        }
    }
}
