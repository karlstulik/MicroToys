//! Synthesised sound effects and per-car engine loops.

use super::Frame;
use crate::game::{Game, State};
use crate::sfx;
use bevy::prelude::*;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, play_sfx.in_set(Frame::Audio));
    }
}

fn setup(commands: Commands, game: Res<Game>, audio: ResMut<Assets<AudioSource>>) {
    // Always four engine loops: cars can be added after start-up (the feature tuner).
    sfx::setup(commands, audio, game.cars.len().max(4));
}

/// Queued one-shots and the per-car engine loops.
fn play_sfx(
    mut commands: Commands,
    mut game: ResMut<Game>,
    sounds: Res<sfx::Sounds>,
    mut engines: Query<
        (&sfx::Engine, &mut AudioSink),
        (
            Without<sfx::Puddle>,
            Without<sfx::Scrape>,
            Without<sfx::WallScrape>,
            Without<sfx::Layer>,
        ),
    >,
    mut puddles: Query<
        (&sfx::Puddle, &mut AudioSink),
        (
            Without<sfx::Engine>,
            Without<sfx::Scrape>,
            Without<sfx::WallScrape>,
            Without<sfx::Layer>,
        ),
    >,
    mut layers: Query<
        (&sfx::Layer, &mut AudioSink),
        (
            Without<sfx::Engine>,
            Without<sfx::Puddle>,
            Without<sfx::Scrape>,
            Without<sfx::WallScrape>,
        ),
    >,
    mut scrapes: Query<
        &mut AudioSink,
        (With<sfx::Scrape>, Without<sfx::WallScrape>, Without<sfx::Layer>),
    >,
    mut wall_scrapes: Query<
        &mut AudioSink,
        (With<sfx::WallScrape>, Without<sfx::Scrape>, Without<sfx::Layer>),
    >,
) {
    // Quiet behind the menu; silent in the shop and results screens.
    let master = if game.menu.is_some() { 0.4 } else { 1.0 };
    let racing = matches!(game.state, State::Countdown(_) | State::Race) && !game.paused;
    let events = std::mem::take(&mut game.sfx);
    if racing {
        sfx::play(&mut commands, &sounds, events, master);
    }
    // Revs (speed fraction) and loudness of car `i`'s engine, or None when there is no such car.
    let engine_of = |i: usize| -> Option<(f32, f32)> {
        let car = game.cars.get(i)?;
        let revving = matches!(game.state, State::Countdown(_));
        let (frac, loud) = if !racing || car.place.is_some() && car.speed < 1.0 {
            (0.0, 0.0)
        } else if revving {
            (if i == 0 { 0.15 } else { 0.1 }, 0.5)
        } else {
            (car.speed / car.top_speed(), 1.0)
        };
        let base = if car.is_player && game.menu.is_none() {
            0.35
        } else {
            0.12
        };
        let near = if car.is_player {
            1.0
        } else {
            game.loudness(car.pos)
        };
        Some((frac, base * loud * master * near))
    };
    for (e, mut sink) in &mut engines {
        // No such car (the tuner removed it): silence the loop, or it keeps its last revs.
        let (frac, vol) = engine_of(e.0).unwrap_or((0.0, 0.0));
        let car_loud = game.cars.get(e.0).map_or(1.0, |c| c.engine_loudness());
        sfx::set_engine(&mut sink, frac, vol * car_loud);
    }
    // Upgrade loops: heard only on a car with the matching part.
    for (layer, mut sink) in &mut layers {
        let (frac, vol) = engine_of(layer.car).unwrap_or((0.0, 0.0));
        // How much of the layer is heard: 0 without the part; the turbo only while accelerating.
        let level = game.cars.get(layer.car).map_or(0.0, |c| match layer.kind {
            sfx::LayerKind::Whine if c.look.engine == 1 => c.spool,
            sfx::LayerKind::Growl if c.look.engine == 2 => 1.0,
            sfx::LayerKind::Tread if c.look.traction > 0 && !c.air => 1.0,
            _ => 0.0,
        });
        // The turbo's note also winds up with the spool instead of starting at full pitch.
        let frac = match layer.kind {
            sfx::LayerKind::Whine => frac * (0.75 + 0.25 * level),
            _ => frac,
        };
        sfx::set_layer(&mut sink, layer.kind, frac, vol * level);
    }
    for mut sink in &mut scrapes {
        let level = if racing { game.scrape } else { 0.0 };
        sfx::set_scrape(&mut sink, level, level * 0.2 * master);
    }
    for mut sink in &mut wall_scrapes {
        let level = if racing { game.wall_scrape } else { 0.0 };
        sfx::set_wall_scrape(&mut sink, level, level * 0.25 * master);
    }
    for (e, mut sink) in &mut puddles {
        let Some(car) = game.cars.get(e.0) else {
            sfx::set_splash(&mut sink, 0.0, 0.0);
            continue;
        };
        let wet = racing && !car.air && game.track.in_puddle(car.pos);
        let frac = car.speed / car.top_speed();
        let loud = if wet {
            (frac * 0.25).min(0.2)
                * if e.0 == 0 {
                    1.0
                } else {
                    0.5 * game.loudness(car.pos)
                }
                * master
        } else {
            0.0
        };
        sfx::set_splash(&mut sink, frac, loud);
    }
}
