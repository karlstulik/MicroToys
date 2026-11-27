//! Music: a theme for the title screen and menus, one for each of the screens between races, and a
//! playlist for the races themselves.
//!
//! Unlike the sound effects these are not synthesised at start-up: they were composed in LMMS
//! (`music/<name>.mmp`) and their renders, `music/<name>.wav`, are built into the binary. Each file
//! is a whole number of bars, cut from the second pass of a repeated render, so it already carries
//! the echoes of its own ending; its last 10 ms fade into the end of the first pass, which runs
//! straight into its first sample. Playing it end to end loops without a seam.

use super::Frame;
use crate::game::{Game, State};
use bevy::audio::{AudioSinkPlayback, Volume};
use bevy::prelude::*;
use std::sync::Arc;

/// Loudness of the menu theme; the demo race's engines run quietly under it.
const MENU_VOLUME: f32 = 0.35;
/// Loudness of the songs of the screens between races, where there is nothing else to hear.
const SCREEN_VOLUME: f32 = 0.3;
/// Loudness of a race song, kept lower so the engines and crashes stay clear over it.
const RACE_VOLUME: f32 = 0.22;
/// Seconds a tune takes to fade away when it is no longer wanted, and the next one to come in.
const FADE_OUT: f32 = 0.6;
const FADE_IN: f32 = 0.3;

/// The songs of the menus and screens, in the order of `Tune`.
const SCREEN_SONGS: [&[u8]; 5] = [
    include_bytes!("../../music/menu.wav"),
    include_bytes!("../../music/garage.wav"),
    include_bytes!("../../music/career.wav"),
    include_bytes!("../../music/results.wav"),
    include_bytes!("../../music/champion.wav"),
];

/// The race songs in the order they play: each race takes the next one. The order is fixed rather
/// than drawn from `gfx::rng`, so music never changes what a seeded run does.
const RACE_SONGS: [&[u8]; 7] = [
    include_bytes!("../../music/green-flag.wav"),
    include_bytes!("../../music/outlaw-run.wav"),
    include_bytes!("../../music/pit-lane.wav"),
    include_bytes!("../../music/victory-lap.wav"),
    include_bytes!("../../music/thunder-oval.wav"),
    include_bytes!("../../music/last-lap.wav"),
    include_bytes!("../../music/iron-mile.wav"),
];

pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, play_music.in_set(Frame::Audio));
    }
}

#[derive(Resource)]
struct Songs {
    screens: [Handle<AudioSource>; SCREEN_SONGS.len()],
    races: [Handle<AudioSource>; RACE_SONGS.len()],
}

/// Which kind of music goes with what is on screen. All but `Race` index `SCREEN_SONGS`.
#[derive(Clone, Copy, PartialEq)]
enum Tune {
    /// Title screen and menus.
    Menu,
    /// The garage, and choosing cars for split screen.
    Garage,
    /// The career calendar, and the online lobby.
    Career,
    /// A race's results.
    Results,
    /// The final standings of a cup.
    Champion,
    /// A race from its countdown to its results: the next song of the playlist.
    Race,
}

impl Tune {
    fn volume(self) -> f32 {
        match self {
            Tune::Menu => MENU_VOLUME,
            Tune::Race => RACE_VOLUME,
            _ => SCREEN_VOLUME,
        }
    }
}

/// A playing tune; it exists only while it can be heard (or is on hold).
#[derive(Component)]
struct Music {
    tune: Tune,
    /// Fade level, 0 (silent) to 1.
    level: f32,
    /// No longer wanted: fading away. It never comes back; a fresh one starts from the top.
    leaving: bool,
}

fn setup(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>) {
    let mut load = |bytes: &[u8]| {
        sources.add(AudioSource {
            bytes: Arc::from(bytes),
        })
    };
    commands.insert_resource(Songs {
        screens: SCREEN_SONGS.map(&mut load),
        races: RACE_SONGS.map(&mut load),
    });
}

/// The music that goes with the screen being shown, if any.
fn wanted(game: &Game) -> Option<Tune> {
    if game.menu.is_some() {
        return Some(Tune::Menu);
    }
    if game.solo {
        return None; // the feature bench and the map tuner stay quiet
    }
    Some(match game.state {
        State::Countdown(_) | State::Race => Tune::Race,
        State::Results => Tune::Results,
        State::Shop | State::SplitSelect => Tune::Garage,
        State::CupSelect | State::Lobby => Tune::Career,
        State::CupResults => Tune::Champion,
    })
}

/// Start, hold and fade the tunes to match the game. `next` is the race song that plays next.
fn play_music(
    mut commands: Commands,
    game: Res<Game>,
    songs: Res<Songs>,
    time: Res<Time>,
    mut playing: Query<(Entity, &mut Music, Option<&mut AudioSink>)>,
    mut next: Local<usize>,
) {
    let wanted = wanted(&game);
    // While the game is paused (Esc) the music stands still: nothing starts, stops or changes.
    let paused = game.paused && game.menu.is_none();
    // A race set aside for the garage (Tab) keeps its song, silent, to pick up where it was.
    let race_aside = game.menu.is_none() && game.saved_race.is_some();
    let gain = game.music_gain();
    let dt = time.delta_secs();
    let mut found = false;
    for (entity, mut music, sink) in &mut playing {
        let mut hold = paused && !music.leaving;
        if !paused && !music.leaving {
            if wanted == Some(music.tune) {
                found = true;
            } else if race_aside && music.tune == Tune::Race {
                hold = true;
            } else {
                music.leaving = true;
            }
        }
        if music.leaving {
            music.level = (music.level - dt / FADE_OUT).max(0.0);
            // A tune that was on hold is already silent: drop it rather than letting it be heard.
            let held = sink.as_ref().is_some_and(|s| s.is_paused());
            if music.level <= 0.0 || held {
                commands.entity(entity).despawn();
                continue;
            }
        } else if !hold {
            music.level = (music.level + dt / FADE_IN).min(1.0);
        }
        // The sink appears a frame after the player is spawned.
        let Some(mut sink) = sink else { continue };
        sink.set_volume(Volume::Linear(music.tune.volume() * music.level * gain));
        if hold {
            sink.pause();
        } else if sink.is_paused() {
            sink.play();
        }
    }
    let Some(tune) = wanted.filter(|_| !found && !paused) else {
        return;
    };
    let source = if tune == Tune::Race {
        let song = songs.races[*next].clone();
        *next = (*next + 1) % songs.races.len();
        song
    } else {
        songs.screens[tune as usize].clone()
    };
    commands.spawn((
        Music {
            tune,
            level: 0.0,
            leaving: false,
        },
        AudioPlayer::new(source),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
}
