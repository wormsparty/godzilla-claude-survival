//! Audio par `bevy_kira_audio`. Musique en pistes synchronisées à partir de M4.

use bevy::prelude::*;
use bevy_asset_loader::prelude::*;
use bevy_kira_audio::prelude::*;
use game_core::{
    AppState,
    combat::{DryFired, ReloadStarted, ShotFired},
    player::{PlayerDodged, PlayerId},
};

use crate::{animation::Footstep, render::InkCamera};

pub struct ClientAudioPlugin;

impl Plugin for ClientAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Acoustics>();
        app.add_plugins(bevy_kira_audio::AudioPlugin).add_systems(
            Update,
            (combat_sounds, movement_sounds).run_if(in_state(AppState::InGame)),
        );
    }
}

/// Lieu où résonnent les tirs. Chaque niveau fixe le sien.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Acoustics {
    #[default]
    Indoor,
    Outdoor,
}

#[derive(AssetCollection, Resource)]
pub struct SoundAssets {
    #[asset(
        paths(
            "audio/pistol_indoor_1.ogg",
            "audio/pistol_indoor_2.ogg",
            "audio/pistol_indoor_3.ogg"
        ),
        collection(typed)
    )]
    indoor_shots: Vec<Handle<AudioSource>>,
    #[asset(
        paths(
            "audio/pistol_outdoor_1.ogg",
            "audio/pistol_outdoor_2.ogg",
            "audio/pistol_outdoor_3.ogg"
        ),
        collection(typed)
    )]
    outdoor_shots: Vec<Handle<AudioSource>>,
    #[asset(path = "audio/pistol_dry.ogg")]
    dry: Handle<AudioSource>,
    #[asset(path = "audio/pistol_reload.ogg")]
    reload: Handle<AudioSource>,
    #[asset(path = "audio/impact.ogg")]
    impact: Handle<AudioSource>,
    #[asset(path = "audio/hit.ogg")]
    hit: Handle<AudioSource>,
    #[asset(path = "audio/dodge.ogg")]
    dodge: Handle<AudioSource>,
    #[asset(
        paths(
            "audio/step_1.ogg",
            "audio/step_2.ogg",
            "audio/step_3.ogg",
            "audio/step_4.ogg"
        ),
        collection(typed)
    )]
    steps: Vec<Handle<AudioSource>>,
}

/// Sons brefs, placés une fois pour toutes par rapport à l'auditeur.
#[derive(bevy::ecs::system::SystemParam)]
struct Speaker<'w, 's> {
    audio: Res<'w, Audio>,
    listener: Query<'w, 's, &'static GlobalTransform, With<InkCamera>>,
    /// Varie la hauteur : deux sons identiques à la suite s'entendent.
    count: Local<'s, u32>,
}

impl Speaker<'_, '_> {
    fn play(&mut self, sound: &Handle<AudioSource>, at: Vec3, decibels: f32) {
        let Some(listener) = self.listener.iter().next() else {
            return;
        };
        let path = at - listener.translation();
        let distance = path.length();
        let falloff = -20.0 * (distance / 3.0).max(1.0).log10();
        let side = path.normalize_or_zero().dot(*listener.right());
        // Un son proche occupe les deux oreilles.
        let panning = side * 0.7 * (distance / 4.0).min(1.0);
        *self.count = self.count.wrapping_add(1);
        let rate = 1.0 + 0.03 * f64::from((*self.count as f32 * 2.4).sin());
        self.audio
            .play(sound.clone())
            .with_volume(decibels + falloff)
            .with_panning(panning)
            .with_playback_rate(rate);
    }
}

fn combat_sounds(
    sounds: Res<SoundAssets>,
    acoustics: Res<Acoustics>,
    players: Query<(&PlayerId, &GlobalTransform)>,
    mut speaker: Speaker,
    mut shots: MessageReader<ShotFired>,
    mut dry: MessageReader<DryFired>,
    mut reloads: MessageReader<ReloadStarted>,
    mut shot_index: Local<usize>,
) {
    let place = |player: PlayerId| {
        players
            .iter()
            .find(|(id, _)| **id == player)
            .map(|(_, transform)| transform.translation())
    };
    for shot in shots.read() {
        *shot_index += 1;
        let takes = match *acoustics {
            Acoustics::Indoor => &sounds.indoor_shots,
            Acoustics::Outdoor => &sounds.outdoor_shots,
        };
        if let Some(sound) = takes.get(*shot_index % takes.len().max(1)) {
            speaker.play(sound, shot.origin, -1.0);
        }
        if let Some(impact) = shot.impact {
            let sound = if impact.target.is_some() {
                &sounds.hit
            } else {
                &sounds.impact
            };
            speaker.play(sound, impact.point, -4.0);
        }
    }
    for at in dry.read().filter_map(|event| place(event.player)) {
        speaker.play(&sounds.dry, at, -6.0);
    }
    for at in reloads.read().filter_map(|event| place(event.player)) {
        speaker.play(&sounds.reload, at, -6.0);
    }
}

fn movement_sounds(
    sounds: Res<SoundAssets>,
    players: Query<(&PlayerId, &GlobalTransform)>,
    mut speaker: Speaker,
    mut steps: MessageReader<Footstep>,
    mut dodges: MessageReader<PlayerDodged>,
    mut step_index: Local<usize>,
) {
    for step in steps.read() {
        *step_index += 1;
        let volume = -17.0 + 2.2 * step.speed;
        if let Some(sound) = sounds.steps.get(*step_index % sounds.steps.len().max(1)) {
            speaker.play(sound, step.at, volume);
        }
    }
    for dodge in dodges.read() {
        for (_, transform) in players.iter().filter(|(id, _)| **id == dodge.player) {
            speaker.play(&sounds.dodge, transform.translation(), -8.0);
        }
    }
}
