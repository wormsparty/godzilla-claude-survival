//! Volumes choisis par le joueur. Chaque canal a sa piste, dont le gain s'ajoute au mixage sans
//! remplacer le volume propre à chaque son, ce que ferait `AudioControl::set_volume`.

use bevy::prelude::*;
use bevy_kira_audio::prelude::*;

use crate::settings::{Settings, fraction};

pub struct VolumePlugin;

impl Plugin for VolumePlugin {
    fn build(&self, app: &mut App) {
        let silent = || VolumeControlBuilder::new(Decibels::SILENCE);
        let (mut music, mut effects) = (AudioTrack::new(), AudioTrack::new());
        app.insert_resource(Gains {
            music: music.add_effect(silent()),
            effects: effects.add_effect(silent()),
        })
        .add_audio_channel_with_track::<Music>(music)
        .add_audio_channel_with_track::<Effects>(effects)
        .add_systems(
            Update,
            apply_volumes.run_if(resource_exists_and_changed::<Settings>),
        );
    }
}

/// Canal réservé aux pistes de musique : l'arrêter ne coupe aucun effet.
#[derive(Resource)]
pub struct Music;

/// Tout le reste : effets, voix, ambiance, menus.
#[derive(Resource)]
pub struct Effects;

#[derive(Resource)]
struct Gains {
    music: <VolumeControlBuilder as AudioEffect>::Handle,
    effects: <VolumeControlBuilder as AudioEffect>::Handle,
}

fn apply_volumes(settings: Res<Settings>, mut gains: ResMut<Gains>) {
    let gain = |volume: i32| decibels(fraction(settings.master_volume) * fraction(volume));
    let (music, effects) = (gain(settings.music_volume), gain(settings.effects_volume));
    // Le fondu par défaut, de 10 ms, évite un claquement.
    gains.music.set_volume(music, default());
    gains.effects.set_volume(effects, default());
}

/// L'oreille juge le volume sur une échelle courbe : à 50 %, -12 dB et non -6.
fn decibels(level: f32) -> f32 {
    if level <= 0.0 {
        Decibels::SILENCE.0
    } else {
        40.0 * level.log10()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_volume_keeps_the_mix_and_zero_is_silent() {
        assert_eq!(decibels(1.0), 0.0);
        assert_eq!(decibels(0.0), Decibels::SILENCE.0);
        assert!((decibels(0.5) + 12.04).abs() < 0.01);
    }
}
