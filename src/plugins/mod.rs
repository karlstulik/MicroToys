//! Bevy glue split into small plugins, one per concern. `main.rs` only adds [`MicroToysPlugins`].
//!
//! Systems run in a fixed order each frame, expressed with [`Frame`] sets so plugins stay
//! independent of each other: logic → view → track upload → dynamic mesh → showroom → HUD →
//! minimap → audio → debug.

mod audio;
mod debug;
mod hud;
mod logic;
mod minimap;
mod scene;
mod showroom;
mod touch;
#[cfg(feature = "tuner")]
mod tuner;
mod window;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

pub use debug::{apply_debug_start, env};
pub use window::window_plugin;

/// Seed of the map the game started with (the tuner window rebuilds from it).
#[cfg(feature = "tuner")]
pub use tuner::MapSeed;

/// Per-frame ordering of the game's systems (chained in this order).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Frame {
    Logic,
    View,
    Track,
    Dynamic,
    Showroom,
    Hud,
    Minimap,
    Audio,
    Debug,
}

/// Every MicroToys plugin; add after `DefaultPlugins` and after inserting the `Game` resource.
pub struct MicroToysPlugins;

impl PluginGroup for MicroToysPlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(FrameOrderPlugin)
            .add(window::WindowIconPlugin)
            .add(logic::LogicPlugin)
            .add(scene::ScenePlugin)
            .add(showroom::ShowroomPlugin)
            .add(hud::HudPlugin)
            .add(minimap::MinimapPlugin)
            .add(touch::TouchPlugin)
            .add(audio::AudioPlugin)
            .add(debug::DebugPlugin);
        // Second window with live tuning sliders (`cargo tune`).
        #[cfg(feature = "tuner")]
        let group = group.add(tuner::TunerPlugin);
        group
    }
}

/// Configures the [`Frame`] set order.
struct FrameOrderPlugin;

impl Plugin for FrameOrderPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            (
                Frame::Logic,
                Frame::View,
                Frame::Track,
                Frame::Dynamic,
                Frame::Showroom,
                Frame::Hud,
                Frame::Minimap,
                Frame::Audio,
                Frame::Debug,
            )
                .chain(),
        );
    }
}
