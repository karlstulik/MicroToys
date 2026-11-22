//! Turns the `Hud` list into Bevy UI nodes each frame.

use super::*;
use crate::career;
use crate::game::Game;
use crate::gfx::{Color, LIGHTGRAY, WHITE, YELLOW};
use crate::showroom::Showroom;
use crate::track::SCREEN_W;

#[derive(Component)]
pub struct HudItem;

/// The game icon as a texture, for the start-up splash.
#[derive(Resource)]
pub struct SplashImage(pub Handle<Image>);

/// Rebuild the on-screen text each frame; it is only a handful of items.
pub fn hud(
    mut commands: Commands,
    game: Res<Game>,
    show: Res<Showroom>,
    splash: Res<SplashImage>,
    old: Query<Entity, With<HudItem>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    #[cfg(feature = "bench")]
    if game.bench_preview {
        return;
    }
    // Boxes can overlap, and root nodes do not stack in spawn order, so each gets its own layer.
    let mut layer = 0;
    for item in game.hud() {
        match item {
            Hud::Dim(a) => {
                commands.spawn((
                    HudItem,
                    GlobalZIndex(-1),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::new(0.0, 0.0, 0.0, a).bevy()),
                ));
            }
            Hud::Splash => {
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                    ))
                    .with_child((
                        ImageNode::new(splash.0.clone()),
                        Node {
                            width: Val::Px(384.0),
                            height: Val::Px(384.0),
                            ..default()
                        },
                    ));
            }
            Hud::CenterAt { s, y, size, col } => {
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.0),
                            top: Val::Px(y - size * 0.8),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                    ))
                    .with_child((
                        Text::new(s),
                        TextFont {
                            font_size: size.into(),
                            ..default()
                        },
                        TextColor(col.bevy()),
                    ));
            }
            Hud::Text { s, x, y, size, col } => {
                commands.spawn((
                    HudItem,
                    Text::new(s),
                    TextFont {
                        font_size: size.into(),
                        ..default()
                    },
                    TextColor(col.bevy()),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(x),
                        top: Val::Px(y - size * 0.8),
                        ..default()
                    },
                ));
            }
            Hud::Button {
                dx,
                y,
                w,
                h,
                label,
                col,
                selected,
            } => {
                let k = if selected { 1.0 } else { 0.7 };
                let fill = Color::new(col.r * k, col.g * k, col.b * k, 1.0);
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(50.0),
                            margin: UiRect::left(Val::Px(dx - w / 2.0)),
                            top: Val::Px(y),
                            width: Val::Px(w),
                            height: Val::Px(h),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::all(Val::Px(if selected { 4.0 } else { 2.0 })),
                            border_radius: BorderRadius::all(Val::Px(h / 2.0)),
                            ..default()
                        },
                        BackgroundColor(fill.bevy()),
                        BorderColor::all(if selected { WHITE } else { LIGHTGRAY }.bevy()),
                    ))
                    .with_child((
                        Text::new(&label),
                        TextFont {
                            // Long labels shrink to fit inside the button.
                            font_size: (h * 0.55)
                                .min((w - 40.0) / (label.chars().count().max(1) as f32 * 0.55))
                                .into(),
                            ..default()
                        },
                        TextColor(if selected { YELLOW } else { WHITE }.bevy()),
                    ));
            }
            Hud::Banner {
                y,
                cup,
                open,
                best,
                selected,
            } => {
                let (w, h) = (CUP_ROW.1, CUP_ROW.2);
                let b = &CUPS[cup].banner;
                // Locked banners keep their layout but drain to grey.
                let tone = |c: [f32; 3], k: f32| {
                    let k = if open { k } else { k * 0.45 };
                    Color::new(c[0] * k, c[1] * k, c[2] * k, 1.0)
                };
                let bg = tone(b.bg, 1.0);
                let accent = tone(b.accent, 1.0);
                let text = tone(b.text, 1.0);
                let abs = |x: f32, y: f32, w: f32, h: f32, r: f32| Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(x),
                    top: Val::Px(y),
                    width: Val::Px(w),
                    height: Val::Px(h),
                    border_radius: BorderRadius::all(Val::Px(r)),
                    ..default()
                };
                let lbl = |s: String, x: f32, y: f32, size: f32, col: Color| {
                    (
                        Text::new(s),
                        TextFont {
                            font_size: size.into(),
                            ..default()
                        },
                        TextColor(col.bevy()),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            top: Val::Px(y),
                            ..default()
                        },
                    )
                };
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(50.0),
                            margin: UiRect::left(Val::Px(-w / 2.0)),
                            top: Val::Px(y),
                            width: Val::Px(w),
                            height: Val::Px(h),
                            overflow: Overflow::clip(),
                            border: UiRect::all(Val::Px(if selected { 5.0 } else { 2.0 })),
                            border_radius: BorderRadius::all(Val::Px(18.0)),
                            ..default()
                        },
                        BackgroundColor(
                            Color::new(
                                bg.r * if selected { 1.25 } else { 0.8 },
                                bg.g * if selected { 1.25 } else { 0.8 },
                                bg.b * if selected { 1.25 } else { 0.8 },
                                1.0,
                            )
                            .bevy(),
                        ),
                        BorderColor::all(if selected { WHITE } else { accent }.bevy()),
                    ))
                    .with_children(|c| {
                        let faint = Color::new(accent.r * 0.7, accent.g * 0.7, accent.b * 0.7, 1.0);
                        // Decoration block on the right edge, unique per cup.
                        let dx = w - 250.0;
                        match b.deco {
                            career::Deco::Bars => {
                                for i in 0..7 {
                                    let bh = 20.0 + 11.0 * i as f32;
                                    c.spawn((
                                        abs(
                                            dx + 30.0 + i as f32 * 28.0,
                                            h - 12.0 - bh,
                                            16.0,
                                            bh,
                                            3.0,
                                        ),
                                        BackgroundColor(faint.bevy()),
                                    ));
                                }
                            }
                            career::Deco::Checker => {
                                for r in 0..4 {
                                    for q in 0..8 {
                                        if (r + q) % 2 == 0 {
                                            c.spawn((
                                                abs(
                                                    dx + 20.0 + q as f32 * 26.0,
                                                    4.0 + r as f32 * 22.0,
                                                    26.0,
                                                    22.0,
                                                    0.0,
                                                ),
                                                BackgroundColor(faint.bevy()),
                                            ));
                                        }
                                    }
                                }
                            }
                            career::Deco::Dots => {
                                for r in 0..3 {
                                    for q in 0..8 {
                                        let s = 8.0 + 3.0 * ((q + r) % 3) as f32;
                                        c.spawn((
                                            abs(
                                                dx + 24.0 + q as f32 * 26.0 + (r % 2) as f32 * 13.0,
                                                14.0 + r as f32 * 28.0,
                                                s,
                                                s,
                                                s / 2.0,
                                            ),
                                            BackgroundColor(faint.bevy()),
                                        ));
                                    }
                                }
                            }
                            career::Deco::Stripes => {
                                for i in 0..5 {
                                    c.spawn((
                                        abs(
                                            dx + 30.0 + i as f32 * 40.0,
                                            0.0,
                                            20.0 + 4.0 * i as f32,
                                            h,
                                            0.0,
                                        ),
                                        BackgroundColor(faint.bevy()),
                                    ));
                                }
                            }
                        }
                        // Colour band along the left edge, then the emblem badge.
                        c.spawn((
                            abs(0.0, 0.0, 112.0, h, 0.0),
                            BackgroundColor(
                                Color::new(accent.r * 0.25, accent.g * 0.25, accent.b * 0.25, 1.0)
                                    .bevy(),
                            ),
                        ));
                        c.spawn((
                            Node {
                                border: UiRect::all(Val::Px(5.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..abs(16.0, 13.0, 76.0, 76.0, 38.0)
                            },
                            BackgroundColor(bg.bevy()),
                            BorderColor::all(accent.bevy()),
                        ))
                        .with_child((
                            Text::new(if open { b.emblem } else { "?" }),
                            TextFont {
                                font_size: 36.0.into(),
                                ..default()
                            },
                            TextColor(accent.bevy()),
                        ));
                        c.spawn(lbl(b.title.to_string(), 130.0, 2.0, 38.0, text));
                        c.spawn(lbl(
                            b.tagline.to_string(),
                            130.0,
                            45.0,
                            20.0,
                            Color::new(text.r * 0.85, text.g * 0.85, text.b * 0.85, 1.0),
                        ));
                        c.spawn(lbl(
                            format!("Presented by {}", b.sponsor),
                            130.0,
                            72.0,
                            15.0,
                            accent,
                        ));
                        // Right-hand badge: race count, or the lock / best result.
                        let (line1, line2) = if !open {
                            ("LOCKED".to_string(), "Top 2 in previous cup".to_string())
                        } else if best > 0 {
                            (
                                format!("{} RACES", CUPS[cup].races),
                                format!("Best: {}", career::ordinal(best)),
                            )
                        } else {
                            (
                                format!("{} RACES", CUPS[cup].races),
                                "Not yet raced".to_string(),
                            )
                        };
                        c.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                right: Val::Px(14.0),
                                top: Val::Px(14.0),
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::all(Val::Px(10.0)),
                                ..default()
                            },
                            BackgroundColor(Color::new(0.0, 0.0, 0.0, 0.65).bevy()),
                        ))
                        .with_children(|p| {
                            p.spawn((
                                Text::new(line1),
                                TextFont {
                                    font_size: 26.0.into(),
                                    ..default()
                                },
                                TextColor(if open { YELLOW } else { LIGHTGRAY }.bevy()),
                            ));
                            p.spawn((
                                Text::new(line2),
                                TextFont {
                                    font_size: 16.0.into(),
                                    ..default()
                                },
                                TextColor(LIGHTGRAY.bevy()),
                            ));
                        });
                    });
            }
            Hud::Preview { y, w, h, caption } => {
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(50.0),
                            margin: UiRect::left(Val::Px(-w / 2.0)),
                            top: Val::Px(y),
                            width: Val::Px(w),
                            height: Val::Px(h),
                            border: UiRect::all(Val::Px(3.0)),
                            border_radius: BorderRadius::all(Val::Px(14.0)),
                            ..default()
                        },
                        BackgroundColor(Color::new(0.06, 0.07, 0.10, 0.92).bevy()),
                        BorderColor::all(Color::new(0.3, 0.32, 0.4, 1.0).bevy()),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            ImageNode::new(show.image.clone()),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                        ));
                        let at = |top: f32| Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            right: Val::Px(0.0),
                            top: Val::Px(top),
                            justify_content: JustifyContent::Center,
                            ..default()
                        };
                        if let Some((s, col)) = caption {
                            p.spawn(at(h - 40.0)).with_child((
                                Text::new(s),
                                TextFont {
                                    font_size: 26.0.into(),
                                    ..default()
                                },
                                TextColor(col.bevy()),
                            ));
                        }
                    });
            }
            Hud::Rect {
                x,
                y,
                w,
                h,
                fill,
                border,
                radius,
                align,
                lines,
            } => {
                let (bcol, bw) = border.unwrap_or((fill, 0.0));
                layer += 1;
                commands
                    .spawn((
                        HudItem,
                        GlobalZIndex(layer),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(50.0),
                            margin: UiRect::left(Val::Px(x - SCREEN_W / 2.0)),
                            top: Val::Px(y),
                            width: Val::Px(w),
                            height: Val::Px(h),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::Center,
                            align_items: match align {
                                a if a < 0 => AlignItems::FlexStart,
                                0 => AlignItems::Center,
                                _ => AlignItems::FlexEnd,
                            },
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                            border: UiRect::all(Val::Px(bw)),
                            border_radius: BorderRadius::all(Val::Px(radius)),
                            ..default()
                        },
                        BackgroundColor(fill.bevy()),
                        BorderColor::all(bcol.bevy()),
                    ))
                    .with_children(|p| {
                        for (s, size, col) in lines {
                            p.spawn((
                                Text::new(s),
                                TextFont {
                                    font_size: size.into(),
                                    ..default()
                                },
                                TextColor(col.bevy()),
                            ));
                        }
                    });
            }
            Hud::Gauges {
                speed,
                red,
                gear,
                nitro,
                lines,
                half,
            } => {
                layer += 1;
                let r = 60.0;
                let line = |th: f32, l: f32, px: f32, py: f32, a: f32, col: Color| {
                    (
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(px - l / 2.0),
                            top: Val::Px(py - th / 2.0),
                            width: Val::Px(l),
                            height: Val::Px(th),
                            ..default()
                        },
                        UiTransform::from_rotation(Rot2::radians(a)),
                        BackgroundColor(col.bevy()),
                    )
                };
                // The whole unit hangs off the window's right edge (or the left half's).
                commands
                    .spawn((
                        HudItem,
                        GlobalZIndex(layer),
                        Node {
                            position_type: PositionType::Absolute,
                            right: if half { Val::Percent(50.0) } else { Val::Px(0.0) },
                            bottom: Val::Px(0.0),
                            margin: UiRect::all(Val::Px(10.0)),
                            width: Val::Px(2.0 * r),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::FlexStart,
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                    ))
                    .with_children(|u| {
                        let rim = 4.0;
                        let c = r - rim; // centre of the face, in the face's own coordinates
                        // Dial: silver rim around a dark face.
                        u.spawn((
                            Node {
                                width: Val::Px(2.0 * r),
                                height: Val::Px(2.0 * r),
                                padding: UiRect::all(Val::Px(rim)),
                                border_radius: BorderRadius::all(Val::Px(r)),
                                ..default()
                            },
                            BackgroundColor(Color::new(0.75, 0.75, 0.8, 0.7).bevy()),
                        ))
                        .with_children(|rim_p| {
                            rim_p
                                .spawn((
                                    Node {
                                        width: Val::Percent(100.0),
                                        height: Val::Percent(100.0),
                                        border_radius: BorderRadius::all(Val::Px(r)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::new(0.04, 0.04, 0.06, 0.6).bevy()),
                                ))
                                .with_children(|p| {
                                    let sweep = 270f32.to_radians();
                                    let start = 135f32.to_radians();
                                    // Ticks: a long one every 10%, short ones between.
                                    for i in 0..=20 {
                                        let f = i as f32 / 20.0;
                                        let a = start + sweep * f;
                                        let (l, th) = if i % 2 == 0 { (11.0, 3.0) } else { (6.0, 2.0) };
                                        let rad = c - 5.0 - l / 2.0;
                                        let col = if f >= red {
                                            Color::new(1.0, 0.2, 0.15, 1.0)
                                        } else {
                                            WHITE
                                        };
                                        p.spawn(line(th, l, c + a.cos() * rad, c + a.sin() * rad, a, col));
                                    }
                                    // Needle, with a hub over its root.
                                    let a = start + sweep * speed.clamp(0.0, 1.0);
                                    let len = c * 0.82;
                                    p.spawn(line(
                                        3.0,
                                        len,
                                        c + a.cos() * len / 2.0,
                                        c + a.sin() * len / 2.0,
                                        a,
                                        Color::new(1.0, 0.25, 0.15, 1.0),
                                    ));
                                    p.spawn((
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::Px(c - 6.0),
                                            top: Val::Px(c - 6.0),
                                            width: Val::Px(12.0),
                                            height: Val::Px(12.0),
                                            border_radius: BorderRadius::all(Val::Px(6.0)),
                                            ..default()
                                        },
                                        BackgroundColor(Color::new(0.7, 0.7, 0.75, 0.8).bevy()),
                                    ));
                                    // The gear, under the hub.
                                    p.spawn(Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(0.0),
                                        top: Val::Px(c + 8.0),
                                        width: Val::Px(2.0 * c),
                                        justify_content: JustifyContent::Center,
                                        ..default()
                                    })
                                    .with_child((
                                        Text::new(format!("{gear}")),
                                        TextFont {
                                            font_size: 26.0.into(),
                                            ..default()
                                        },
                                        TextColor(WHITE.bevy()),
                                    ));
                                });
                        });
                        // Nitro tank, as wide as the dial.
                        u.spawn((
                            Node {
                                width: Val::Px(2.0 * r),
                                height: Val::Px(14.0),
                                padding: UiRect::all(Val::Px(2.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(Color::new(0.0, 0.0, 0.0, 0.55).bevy()),
                            BorderColor::all(WHITE.bevy()),
                        ))
                        .with_child((
                            Node {
                                width: Val::Percent(100.0 * nitro.clamp(0.0, 1.0)),
                                height: Val::Percent(100.0),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(Color::new(0.3, 0.6, 1.0, 0.75).bevy()),
                        ));
                        for s in lines {
                            u.spawn((
                                Text::new(s),
                                TextFont {
                                    font_size: 20.0.into(),
                                    ..default()
                                },
                                TextColor(WHITE.bevy()),
                            ));
                        }
                    });
            }
            Hud::Center { s, size } => {
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.0),
                            top: Val::Px(200.0 - size * 0.8),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                    ))
                    .with_child((
                        Text::new(s),
                        TextFont {
                            font_size: size.into(),
                            ..default()
                        },
                        TextColor(WHITE.bevy()),
                    ));
            }
        }
    }
}
