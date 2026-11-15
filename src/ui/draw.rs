//! Turns the `Hud` list into Bevy UI nodes each frame.

use super::*;
use crate::car::MAX_LEVEL;
use crate::career;
use crate::game::Game;
use crate::gfx::{Color, LIGHTGRAY, WHITE, YELLOW};
use crate::showroom::Showroom;
use crate::track::SCREEN_W;

#[derive(Component)]
pub struct HudItem;

/// Rebuild the on-screen text each frame; it is only a handful of items.
pub fn hud(
    mut commands: Commands,
    game: Res<Game>,
    icons: Res<Icons>,
    show: Res<Showroom>,
    old: Query<Entity, With<HudItem>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    for item in game.hud() {
        match item {
            Hud::Dim(a) => {
                commands.spawn((
                    HudItem,
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::new(0.0, 0.0, 0.0, a).bevy()),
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
                            margin: UiRect::left(Val::Px(-w / 2.0)),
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
                        Text::new(label),
                        TextFont {
                            font_size: (h * 0.55).into(),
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
                        p.spawn(Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(16.0),
                            top: Val::Px(8.0),
                            ..default()
                        })
                        .with_child((
                            Text::new("SHOP"),
                            TextFont {
                                font_size: 30.0.into(),
                                ..default()
                            },
                            TextColor(WHITE.bevy()),
                        ));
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
            Hud::Card {
                x,
                y,
                icon,
                key,
                title,
                level,
                price,
                col,
                can_buy,
                selected,
            } => {
                let dim = if can_buy || price == "MAX" { 1.0 } else { 0.45 };
                let tint = Color::new(col.r * dim, col.g * dim, col.b * dim, 1.0);
                let text_col = Color::new(dim, dim, dim, 1.0);
                commands
                    .spawn((
                        HudItem,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(50.0),
                            margin: UiRect::left(Val::Px(x - SCREEN_W / 2.0)),
                            top: Val::Px(y),
                            width: Val::Px(CARD_W),
                            height: Val::Px(CARD_H),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceEvenly,
                            border: UiRect::all(Val::Px(3.0)),
                            border_radius: BorderRadius::all(Val::Px(14.0)),
                            ..default()
                        },
                        BackgroundColor(
                            if selected {
                                Color::new(0.20, 0.22, 0.30, 0.95)
                            } else {
                                Color::new(0.08, 0.09, 0.12, 0.92)
                            }
                            .bevy(),
                        ),
                        BorderColor::all(if selected { WHITE } else { tint }.bevy()),
                    ))
                    .with_children(|c| {
                        c.spawn((
                            Text::new(format!("[{}]", key)),
                            TextFont {
                                font_size: 22.0.into(),
                                ..default()
                            },
                            TextColor(text_col.bevy()),
                        ));
                        c.spawn((
                            ImageNode::new(icons.0[icon].clone()).with_color(tint.bevy()),
                            Node {
                                width: Val::Px(80.0),
                                height: Val::Px(80.0),
                                ..default()
                            },
                        ));
                        c.spawn((
                            Text::new(title),
                            TextFont {
                                font_size: 30.0.into(),
                                ..default()
                            },
                            TextColor(WHITE.bevy()),
                        ));
                        c.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|p| {
                            for i in 0..MAX_LEVEL {
                                let c = if i < level {
                                    tint
                                } else {
                                    Color::new(0.25, 0.26, 0.3, 1.0)
                                };
                                p.spawn((
                                    Node {
                                        width: Val::Px(26.0),
                                        height: Val::Px(12.0),
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                    BackgroundColor(c.bevy()),
                                ));
                            }
                        });
                        c.spawn((
                            Text::new(price),
                            TextFont {
                                font_size: 32.0.into(),
                                ..default()
                            },
                            TextColor(if can_buy {
                                YELLOW.bevy()
                            } else {
                                text_col.bevy()
                            }),
                        ));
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
