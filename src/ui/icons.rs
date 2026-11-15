//! The upgrade logos, drawn procedurally into small textures.

use crate::car::UPGRADE_COUNT;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// One logo per upgrade type (white on transparent, tinted when shown).
#[derive(Resource)]
pub struct Icons(pub [Handle<Image>; UPGRADE_COUNT]);

/// Distance from point `p` to the segment `a`-`b`.
fn dist_seg(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// Is `p` inside the polygon `pts` (even-odd rule)?
fn in_poly(p: (f32, f32), pts: &[(f32, f32)]) -> bool {
    let Some(mut j) = pts.len().checked_sub(1) else {
        return false;
    };
    let mut inside = false;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Is point `p` (0..1 square) covered by the logo of upgrade `kind`?
fn icon_covers(kind: usize, p: (f32, f32)) -> bool {
    let (x, y) = p;
    let r = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
    match kind {
        // Acceleration: two chevrons pointing forward.
        0 => [0.0f32, 0.3].iter().any(|dx| {
            in_poly(
                p,
                &[
                    (0.08 + dx, 0.2),
                    (0.34 + dx, 0.2),
                    (0.62 + dx, 0.5),
                    (0.34 + dx, 0.8),
                    (0.08 + dx, 0.8),
                    (0.36 + dx, 0.5),
                ],
            )
        }),
        // Top speed: dial with a needle.
        1 => {
            let rr = ((x - 0.5).powi(2) + (y - 0.58).powi(2)).sqrt();
            let ang = (y - 0.58).atan2(x - 0.5); // bottom is +pi/2
            let ring = (0.34..=0.42).contains(&rr) && !(ang > 0.8 && ang < 2.34);
            let needle = dist_seg(p, (0.5, 0.58), (0.74, 0.32)) <= 0.04;
            let hub = rr <= 0.08;
            let ticks = (0..5).any(|i| {
                let a = 2.4 + i as f32 * (std::f32::consts::PI * 1.5 / 4.0);
                let (c, s) = (a.cos(), a.sin());
                dist_seg(
                    p,
                    (0.5 + c * 0.25, 0.58 + s * 0.25),
                    (0.5 + c * 0.31, 0.58 + s * 0.31),
                ) <= 0.022
            });
            ring || needle || hub || ticks
        }
        // Tires: a wheel with spokes.
        2 => {
            let tire = (0.32..=0.46).contains(&r);
            let hub = r <= 0.1;
            let spokes = (0..5).any(|i| {
                let a = i as f32 * std::f32::consts::TAU / 5.0 + 0.3;
                dist_seg(p, (0.5, 0.5), (0.5 + a.cos() * 0.32, 0.5 + a.sin() * 0.32)) <= 0.04
            });
            tire || hub || spokes
        }
        // Suspension: a coil spring between two plates.
        4 => {
            let zig = [
                (0.5, 0.12),
                (0.72, 0.22),
                (0.28, 0.34),
                (0.72, 0.46),
                (0.28, 0.58),
                (0.72, 0.70),
                (0.5, 0.80),
                (0.5, 0.88),
            ];
            let coil = zig.windows(2).any(|w| dist_seg(p, w[0], w[1]) <= 0.035);
            let plates = dist_seg(p, (0.22, 0.10), (0.78, 0.10)) <= 0.045
                || dist_seg(p, (0.22, 0.90), (0.78, 0.90)) <= 0.045;
            coil || plates
        }
        // Armor: a shield with a hollow centre.
        5 => {
            let outer = in_poly(
                p,
                &[
                    (0.14, 0.12),
                    (0.86, 0.12),
                    (0.86, 0.5),
                    (0.5, 0.94),
                    (0.14, 0.5),
                ],
            );
            let inner = in_poly(
                p,
                &[
                    (0.27, 0.25),
                    (0.73, 0.25),
                    (0.73, 0.47),
                    (0.5, 0.76),
                    (0.27, 0.47),
                ],
            );
            let bar = dist_seg(p, (0.5, 0.3), (0.5, 0.62)) <= 0.04;
            (outer && !inner) || bar
        }
        // Boost: a lightning bolt.
        6 => in_poly(
            p,
            &[
                (0.62, 0.04),
                (0.22, 0.54),
                (0.46, 0.54),
                (0.36, 0.96),
                (0.80, 0.40),
                (0.54, 0.40),
                (0.72, 0.04),
            ],
        ),
        // Traction: a hill with a tread line through its base.
        7 => {
            in_poly(
                p,
                &[
                    (0.05, 0.88),
                    (0.38, 0.22),
                    (0.55, 0.52),
                    (0.68, 0.36),
                    (0.95, 0.88),
                ],
            ) && !(y > 0.70 && y < 0.78)
        }
        // Nitro: a flame with a hollow core.
        _ => {
            let body = ((x - 0.5).powi(2) + (y - 0.66).powi(2)).sqrt() <= 0.28
                || in_poly(p, &[(0.5, 0.04), (0.77, 0.6), (0.23, 0.6)]);
            let core = ((x - 0.5).powi(2) + (y - 0.74).powi(2)).sqrt() <= 0.11
                || in_poly(p, &[(0.5, 0.5), (0.58, 0.74), (0.42, 0.74)]);
            body && !core
        }
    }
}

pub fn icon_image(kind: usize) -> Image {
    const N: usize = 96;
    let mut bytes = vec![255u8; N * N * 4];
    for py in 0..N {
        for px in 0..N {
            let mut hit = 0;
            for sy in 0..3 {
                for sx in 0..3 {
                    let p = (
                        (px as f32 + (sx as f32 + 0.5) / 3.0) / N as f32,
                        (py as f32 + (sy as f32 + 0.5) / 3.0) / N as f32,
                    );
                    hit += icon_covers(kind, p) as u32;
                }
            }
            bytes[(py * N + px) * 4 + 3] = (hit * 255 / 9) as u8;
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::linear();
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_distance() {
        assert_eq!(dist_seg((0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)), 1.0);
        assert_eq!(dist_seg((3.0, 0.0), (-1.0, 0.0), (1.0, 0.0)), 2.0);
        assert_eq!(
            dist_seg((0.0, 2.0), (0.0, 0.0), (0.0, 0.0)),
            2.0,
            "degenerate segment"
        );
    }

    #[test]
    fn polygon_inside() {
        let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        assert!(in_poly((0.5, 0.5), &square));
        assert!(!in_poly((1.5, 0.5), &square));
        assert!(!in_poly((0.5, 0.5), &[]));
    }

    #[test]
    fn every_icon_draws_something_but_not_everything() {
        for kind in 0..UPGRADE_COUNT {
            let n = 32;
            let covered = (0..n * n)
                .filter(|i| {
                    let p = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
                    icon_covers(kind, (p.0 / n as f32, p.1 / n as f32))
                })
                .count();
            assert!(covered > n, "icon {kind} is (nearly) empty");
            assert!(covered < n * n * 3 / 4, "icon {kind} fills its square");
        }
    }
}
