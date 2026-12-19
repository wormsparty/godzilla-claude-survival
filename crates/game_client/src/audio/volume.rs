//! Volumes choisis par le joueur. Le gain du canal s'ajoute au mixage sans
//! remplacer le volume propre à chaque son, ce que ferait `AudioControl::set_volume`.

use bevy::prelude::*;
use bevy_kira_audio::prelude::*;

use crate::settings::{Settings, fraction};

pub struct VolumePlugin;

impl Plugin for VolumePlugin {
    fn build(&self, app: &mut App) {
        let mut effects = AudioTrack::new();
        app.insert_resource(Gains {
            effects: effects.add_effect(VolumeControlBuilder::new(Decibels::SILENCE)),
        })
        .add_audio_channel_with_track::<Effects>(effects)
        .add_systems(
            Update,
            apply_volumes.run_if(resource_exists_and_changed::<Settings>),
        );
    }
}

/// Effets, voix, ambiance, menus.
#[derive(Resource)]
pub struct Effects;

#[derive(Resource)]
struct Gains {
    effects: <VolumeControlBuilder as AudioEffect>::Handle,
}

fn apply_volumes(settings: Res<Settings>, mut gains: ResMut<Gains>) {
    let level = fraction(settings.master_volume) * fraction(settings.effects_volume);
    // Le fondu par défaut, de 10 ms, évite un claquement.
    gains.effects.set_volume(decibels(level), default());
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
