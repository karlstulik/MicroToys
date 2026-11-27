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
    mut wet_before: Local<Vec<bool>>,
) {
    // Quiet behind the menu; silent in the shop and results screens. Options > Sound scales it all.
    let master = if game.menu.is_some() { 0.4 } else { 1.0 } * game.sfx_gain();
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
        let load = game.cars.get(e.0).map_or(1.0, |c| c.last_throttle);
        sfx::set_engine(&mut sink, frac, vol * car_loud, load);
    }
    // Upgrade loops: heard only on a car with the matching part.
    for (layer, mut sink) in &mut layers {
        let (frac, vol) = engine_of(layer.car).unwrap_or((0.0, 0.0));
        // How much of the layer is heard: 0 without the part; the turbo only while accelerating.
        let level = game.cars.get(layer.car).map_or(0.0, |c| match layer.kind {
            // Tyres are only heard on the surface the car is driving on, and not in the air.
            sfx::LayerKind::Roll(s) if !c.air && game.track.surface_at(c.pos) == s => 1.0,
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
        // How hard the car is cornering: steering at speed.
        let turn = game
            .cars
            .get(layer.car)
            .map_or(0.0, |c| c.steer.abs().min(1.0) * frac.min(1.0));
        sfx::set_layer(&mut sink, layer.kind, frac, turn, vol * level);
    }
    for mut sink in &mut scrapes {
        let level = if racing { game.scrape } else { 0.0 };
        sfx::set_scrape(&mut sink, level, level * 0.2 * master);
    }
    for mut sink in &mut wall_scrapes {
        let level = if racing { game.wall_scrape } else { 0.0 };
        sfx::set_wall_scrape(&mut sink, level, level * 0.25 * master);
    }
    let mut splashes = Vec::new();
    for (e, mut sink) in &mut puddles {
        let Some(car) = game.cars.get(e.0) else {
            sfx::set_splash(&mut sink, 0.0, 0.0);
            continue;
        };
        let wet = racing && !car.air && game.track.in_puddle(car.pos);
        let frac = car.speed / car.top_speed();
        // One-shots as the car goes into and comes out of the water.
        if wet_before.len() <= e.0 {
            wet_before.resize(e.0 + 1, false);
        }
        if wet != wet_before[e.0] && frac > 0.15 {
            // Speed matters a lot: a crawl barely ripples, full speed throws a big splash.
            let fast = frac.clamp(0.0, 1.2);
            let near = if e.0 == 0 { 1.0 } else { game.loudness(car.pos) };
            let vol = near * fast * fast * 1.6;
            let pitch = 0.65 + 0.6 * fast;
            splashes.push(if wet {
                sfx::Sfx::SplashIn { vol, pitch }
            } else {
                sfx::Sfx::SplashOut { vol, pitch }
            });
        }
        wet_before[e.0] = wet;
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
    if racing {
        sfx::play(&mut commands, &sounds, splashes, master);
    }
}
