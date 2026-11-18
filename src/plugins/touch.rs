//! Touch controls on screen: the joystick, brake, nitro and pause buttons are drawn as UI nodes,
//! and the fingers are fed through `touch::TouchControls` into the game's input.

use super::Frame;
use crate::touch::{Finger, Layout, TouchControls};
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TouchInput>()
            .add_systems(Startup, spawn_controls)
            // Read fingers before the game logic runs, draw the controls after it.
            .add_systems(Update, read_touches.before(Frame::Logic))
            .add_systems(Update, show_controls.in_set(Frame::Hud));
    }
}

/// What the touch controls ask for this frame; read by `logic::game_update`.
#[derive(Resource, Default)]
pub struct TouchInput {
    pub controls: TouchControls,
    pub held: HashSet<KeyCode>,
    pub taps: Vec<KeyCode>,
    /// Pinch zoom multiplier for this frame.
    pub zoom: f32,
    /// A tap in window pixels, to act as a menu click.
    pub tap: Option<Vec2>,
    /// Whether the player's car is being driven (controls show).
    pub racing: bool,
    /// The joystick is fixed in its corner (Options > Controls).
    pub fixed: bool,
}

/// Is the player driving a race right now (not in a menu or paused)?
fn driving(game: &crate::game::Game) -> (bool, bool) {
    use crate::game::State;
    let live = game.menu.is_none()
        && !game.paused
        && matches!(game.state, State::Race | State::Countdown(_));
    (live, live && matches!(game.state, State::Race))
}

fn read_touches(
    touches: Res<Touches>,
    windows: Query<&Window, With<PrimaryWindow>>,
    game: Res<crate::game::Game>,
    mut input: ResMut<TouchInput>,
) {
    let Ok(w) = windows.single() else { return };
    let layout = Layout {
        w: w.width(),
        h: w.height(),
    };
    let fingers: Vec<Finger> = touches
        .iter()
        .map(|t| Finger {
            id: t.id(),
            pos: t.position(),
            started: touches.just_pressed(t.id()),
        })
        .collect();
    let (racing, gas) = driving(&game);
    let fixed = game.touch_stick == 1;
    input.controls.direction = game.touch_steer == 1;
    input.controls.heading = game.cars.first().map_or(0.0, |c| c.angle);
    let out = input.controls.update(layout, &fingers, racing, gas, fixed);
    input.held = out.held;
    input.taps = out.taps;
    input.zoom = out.zoom;
    input.tap = out.tap;
    input.racing = racing;
    input.fixed = fixed;
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    StickBase,
    StickKnob,
    Brake,
    Boost,
    Pause,
}

fn spawn_controls(mut commands: Commands) {
    let fill = bevy::color::Color::srgba(1.0, 1.0, 1.0, 0.18);
    let ring = bevy::color::Color::srgba(1.0, 1.0, 1.0, 0.55);
    let node = || Node {
        position_type: PositionType::Absolute,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(Val::Px(3.0)),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    for (part, label) in [
        (Part::StickBase, ""),
        (Part::StickKnob, ""),
        (Part::Brake, "BRAKE"),
        (Part::Boost, "NITRO"),
        (Part::Pause, "II"),
    ] {
        let mut e = commands.spawn((
            part,
            node(),
            BackgroundColor(if part == Part::StickKnob { ring } else { fill }),
            BorderColor::all(ring),
            Visibility::Hidden,
            GlobalZIndex(100),
        ));
        if !label.is_empty() {
            e.with_child((
                Text::new(label),
                TextFont {
                    font_size: 16.0.into(),
                    ..default()
                },
                TextColor(bevy::color::Color::WHITE),
            ));
        }
    }
}

/// Place and show the controls: the buttons while racing (once a finger was seen), the pause /
/// back button on every screen.
fn show_controls(
    input: Res<TouchInput>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    mut parts: Query<(&Part, &mut Node, &mut Visibility)>,
) {
    let Ok(w) = windows.single() else { return };
    let layout = Layout {
        w: w.width(),
        h: w.height(),
    };
    let k = ui_scale.0.max(0.01);
    let c = &input.controls;
    for (part, mut node, mut vis) in &mut parts {
        // (centre, radius) in window pixels, and whether to show it.
        let (centre, r, show) = match part {
            Part::Brake => (layout.brake().0, layout.brake().1, input.racing && c.seen),
            Part::Boost => (layout.boost().0, layout.boost().1, input.racing && c.seen),
            Part::Pause => (layout.pause().0, layout.pause().1, c.seen),
            Part::StickBase => {
                let r = layout.stick_radius();
                let show = c.stick.is_some() || (input.fixed && input.racing && c.seen);
                (stick_centre(c, &layout, input.fixed), r, show)
            }
            Part::StickKnob => {
                let r = layout.r() * 0.55;
                let show = c.stick.is_some() || (input.fixed && input.racing && c.seen);
                let at = stick_centre(c, &layout, input.fixed) + c.lean * layout.stick_radius();
                (at, r, show)
            }
        };
        let pressed = match part {
            Part::Brake => c.brake.is_some(),
            Part::Boost => c.boost.is_some(),
            _ => false,
        };
        let r = if pressed { r * 0.92 } else { r };
        node.left = Val::Px((centre.x - r) / k);
        node.top = Val::Px((centre.y - r) / k);
        node.width = Val::Px(2.0 * r / k);
        node.height = Val::Px(2.0 * r / k);
        *vis = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Where the joystick base is: under the thumb, or in its corner when fixed and not held.
fn stick_centre(c: &crate::touch::TouchControls, layout: &Layout, fixed: bool) -> Vec2 {
    match c.stick {
        Some((_, origin)) => origin,
        None if fixed => layout.fixed_stick(),
        None => Vec2::ZERO,
    }
}
