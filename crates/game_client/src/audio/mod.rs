//! Audio par `bevy_kira_audio`. Musique en pistes synchronisées à partir de M4.

use bevy::prelude::*;

pub struct ClientAudioPlugin;

impl Plugin for ClientAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy_kira_audio::AudioPlugin);
    }
}
