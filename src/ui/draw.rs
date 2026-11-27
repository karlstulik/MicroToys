//! Turns the `Hud` list into Bevy UI nodes each frame.

use super::*;
use crate::game::Game;
use crate::gfx::{Color, LIGHTGRAY, WHITE, YELLOW};
use crate::showroom::Showroom;
use crate::track::UI_W;

#[derive(Component)]
pub struct HudItem;

/// The game icon as a texture, for the start-up splash.
#[derive(Resource)]
pub struct SplashImage(pub Handle<Image>);

/// One `Hud` item on screen: what it shows, the stacking layer before and after it, and its
/// root entity.
pub struct Shown {
    item: Hud,
    before: i32,
    after: i32,
    entity: Entity,
}

/// Bring the on-screen text up to date. Laying out text and boxes is slow on older computers, so
/// only the items that changed since the last frame are rebuilt.
pub fn hud(
    mut commands: Commands,
    game: Res<Game>,
    show: Res<Showroom>,
    splash: Res<SplashImage>,
    mut shown: Local<Vec<Shown>>,
) {
    #[cfg(feature = "bench")]
    if game.bench_preview {
        for s in shown.drain(..) {
            commands.entity(s.entity).despawn();
        }
        return;
    }
    // Boxes can overlap, and root nodes do not stack in spawn order, so each gets its own layer.
    let mut layer = 0;
    let items = game.hud();
    let keep = items.len().min(shown.len());
    for s in shown.drain(keep..) {
        commands.entity(s.entity).despawn();
    }
    for (i, item) in items.into_iter().enumerate() {
        if let Some(s) = shown.get(i) {
            if s.before == layer && s.item == item {
                layer = s.after;
                continue;
            }
            commands.entity(s.entity).despawn();
        }
        let (kept, before) = (item.clone(), layer);
        let entity = match item {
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
                ))
                    .id()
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
                    ))
                    .id()
            }
            Hud::CenterAt { s, y, size, col } => {
                // Stacked in push order too, so a title pushed after a panel is drawn above it.
                layer += 1;
                commands
                    .spawn((
                        HudItem,
                        GlobalZIndex(layer),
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
                    ))
                    .id()
            }
            Hud::Text { s, x, y, size, col } => {
                layer += 1;
                commands.spawn((
                    HudItem,
                    GlobalZIndex(layer),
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
                ))
                    .id()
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
                // A button colour with alpha below 1 is drawn faded (nothing to press).
                let a = col.a;
                let fill = Color::new(col.r * k, col.g * k, col.b * k, a);
                let fade = |c: Color| Color::new(c.r, c.g, c.b, c.a * a);
                // Stack in order with the rects, so a button pushed after a panel (a dialog's Join
                // and Close) is drawn on top of it instead of hiding behind it.
                layer += 1;
                commands
                    .spawn((
                        HudItem,
                        GlobalZIndex(layer),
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
                        BorderColor::all(fade(if selected { WHITE } else { LIGHTGRAY }).bevy()),
                    ))
                    .with_child((
                        Text::new(&label),
                        TextFont {
                            // Long labels shrink to fit inside the button.
                            font_size: (h * 0.55)
                                .min((w - 28.0) / (label.chars().count().max(1) as f32 * 0.6))
                                .into(),
                            ..default()
                        },
                        TextColor(fade(if selected { YELLOW } else { WHITE }).bevy()),
                    ))
                    .id()
            }
            Hud::PreviewSlice { x, y, w, h, src } => {
                let mut image = ImageNode::new(show.image.clone());
                image.rect = Some(Rect::new(src.0, src.1, src.2, src.3));
                layer += 1;
                commands.spawn((
                    HudItem,
                    GlobalZIndex(layer),
                    image,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.0),
                        margin: UiRect::left(Val::Px(x - UI_W / 2.0)),
                        top: Val::Px(y),
                        width: Val::Px(w),
                        height: Val::Px(h),
                        border_radius: BorderRadius::all(Val::Px(10.0)),
                        ..default()
                    },
                ))
                    .id()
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
                    })
                    .id()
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
                // A box gets an inner margin; plain text (no fill, no border) sits exactly in its
                // cell, so columns of labels line up with what they were placed against.
                let pad = if fill.a > 0.0 || bw > 0.0 { (8.0, 2.0) } else { (0.0, 0.0) };
                layer += 1;
                commands
                    .spawn((
                        HudItem,
                        GlobalZIndex(layer),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(50.0),
                            margin: UiRect::left(Val::Px(x - UI_W / 2.0)),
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
                            padding: UiRect::axes(Val::Px(pad.0), Val::Px(pad.1)),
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
                    })
                    .id()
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
                        // Lap and place on a dark card the width of the dial, so they read over
                        // any ground; the first line (the place) is the big one.
                        u.spawn((
                            Node {
                                width: Val::Px(2.0 * r),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                border_radius: BorderRadius::all(Val::Px(8.0)),
                                ..default()
                            },
                            BackgroundColor(Color::new(0.06, 0.07, 0.10, 0.85).bevy()),
                            BorderColor::all(Color::new(0.3, 0.32, 0.4, 1.0).bevy()),
                        ))
                        .with_children(|card| {
                            for (k, s) in lines.into_iter().enumerate() {
                                card.spawn((
                                    Text::new(s),
                                    TextFont {
                                        font_size: (if k == 0 { 30.0 } else { 18.0 }).into(),
                                        ..default()
                                    },
                                    TextColor(if k == 0 { YELLOW } else { WHITE }.bevy()),
                                ));
                            }
                        });
                    })
                    .id()
            }
        };
        let new = Shown {
            item: kept,
            before,
            after: layer,
            entity,
        };
        match shown.get_mut(i) {
            Some(s) => *s = new,
            None => shown.push(new),
        }
    }
}
