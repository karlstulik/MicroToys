//! The theme tune of the title screen and the menus.
//!
//! Unlike the sound effects this is not synthesised at start-up: it was composed in LMMS
//! (`music/menu.mmp`) and its render, `music/menu.wav`, is built into the binary. The file is
//! exactly 32 bars (150 bpm) and was cut from the second pass of a repeated render, so it already
//! carries the echoes of its own ending; its last 10 ms fade into the end of the first pass, which
//! runs straight into its first sample. Playing it end to end loops without a seam.

use super::Frame;
use crate::game::Game;
use bevy::audio::{AudioSinkPlayback, Volume};
use bevy::prelude::*;
use std::sync::Arc;

/// Loudness of the tune; the demo race's engines run quietly under it.
const VOLUME: f32 = 0.35;
/// Seconds the tune takes to fade away when the menu closes.
const FADE_OUT: f32 = 0.6;

pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, menu_music.in_set(Frame::Audio));
    }
}

#[derive(Resource)]
struct MenuTheme(Handle<AudioSource>);

/// The playing copy of the theme; it exists only while the tune can be heard.
#[derive(Component)]
struct Music;

fn setup(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>) {
    let bytes: &[u8] = include_bytes!("../../music/menu.wav");
    commands.insert_resource(MenuTheme(sources.add(AudioSource {
        bytes: Arc::from(bytes),
    })));
}

/// Play the theme while a menu is up and fade it out when the menu closes. Coming back starts it
/// from the top.
fn menu_music(
    mut commands: Commands,
    game: Res<Game>,
    theme: Res<MenuTheme>,
    time: Res<Time>,
    mut playing: Query<(Entity, Option<&mut AudioSink>), With<Music>>,
    mut level: Local<f32>,
) {
    let wanted = game.menu.is_some();
    *level = if wanted {
        1.0
    } else {
        (*level - time.delta_secs() / FADE_OUT).max(0.0)
    };
    if playing.is_empty() {
        if wanted {
            commands.spawn((
                Music,
                AudioPlayer::new(theme.0.clone()),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(VOLUME)),
            ));
        }
        return;
    }
    for (entity, sink) in &mut playing {
        if *level <= 0.0 {
            commands.entity(entity).despawn();
        } else if let Some(mut sink) = sink {
            // The sink appears a frame after the player is spawned.
            sink.set_volume(Volume::Linear(VOLUME * *level));
        }
    }
}
