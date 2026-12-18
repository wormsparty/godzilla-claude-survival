//! Voix de Ressac et bruits de son passage. Ils portent sur toute la rue.

use std::time::Duration;

use bevy::prelude::*;
use bevy_asset_loader::prelude::*;
use bevy_kira_audio::prelude::*;
use game_core::{
    AppState,
    level::{Block, BlockBroken, BlockKind},
    monster::{
        AttackKind, Encounter, Exploded, GiantStep, GiantStruck, MonsterPhase, MonsterPhaseChanged,
        Ressac, Stance, StrikeLanded,
    },
};

use super::{Speaker, volume::Effects};
use crate::{monster::Rumble, render::InkCamera};

pub struct GiantAudioPlugin;

impl Plugin for GiantAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (presence, announcements, impacts, car_alarm)
                .run_if(in_state(AppState::InGame))
                .run_if(resource_exists::<GiantSounds>),
        )
        .add_systems(OnExit(AppState::InGame), stop_alarm);
    }
}

#[derive(AssetCollection, Resource)]
pub struct GiantSounds {
    #[asset(path = "audio/ressac_arrival.ogg")]
    arrival: Handle<AudioSource>,
    #[asset(path = "audio/ressac_roar.ogg")]
    roar: Handle<AudioSource>,
    #[asset(path = "audio/ressac_hurt.ogg")]
    hurt: Handle<AudioSource>,
    #[asset(path = "audio/ressac_step.ogg")]
    step: Handle<AudioSource>,
    #[asset(path = "audio/ressac_slam.ogg")]
    slam: Handle<AudioSource>,
    #[asset(path = "audio/ressac_inhale.ogg")]
    inhale: Handle<AudioSource>,
    #[asset(path = "audio/ressac_blast.ogg")]
    blast: Handle<AudioSource>,
    #[asset(path = "audio/omen_rumble.ogg")]
    rumble: Handle<AudioSource>,
    #[asset(path = "audio/car_alarm.ogg")]
    alarm: Handle<AudioSource>,
    #[asset(path = "audio/debris_incoming.ogg")]
    incoming: Handle<AudioSource>,
    #[asset(path = "audio/debris_impact.ogg")]
    debris: Handle<AudioSource>,
    #[asset(path = "audio/collapse.ogg")]
    collapse: Handle<AudioSource>,
    #[asset(path = "audio/explosion.ogg")]
    explosion: Handle<AudioSource>,
    #[asset(path = "audio/ricochet.ogg")]
    ricochet: Handle<AudioSource>,
    #[asset(path = "audio/gill_hit.ogg")]
    gill: Handle<AudioSource>,
}

/// Distance où un son de cette taille garde tout son volume.
const REACH: f32 = 45.0;

fn presence(
    sounds: Res<GiantSounds>,
    giants: Query<&Stance, With<Ressac>>,
    mut speaker: Speaker,
    mut phases: MessageReader<MonsterPhaseChanged>,
    mut steps: MessageReader<GiantStep>,
    mut rumbles: MessageReader<Rumble>,
    mut arriving: Local<bool>,
) {
    for change in phases.read() {
        *arriving |= change.to == MonsterPhase::Arrival;
        if change.to == MonsterPhase::Retreat
            && let Some(stance) = giants.iter().next()
        {
            speaker.play_far(&sounds.hurt, stance.mouth(), -2.0, REACH);
        }
    }
    // Son corps n'apparaît qu'une image plus tard.
    if *arriving && let Some(stance) = giants.iter().next() {
        *arriving = false;
        let above = stance.at.with_y(20.0);
        speaker.play_far(&sounds.arrival, above, 0.0, REACH * 2.0);
    }
    for step in steps.read() {
        speaker.play_far(&sounds.step, step.at, -5.0, REACH);
    }
    for rumble in rumbles.read() {
        speaker.play_far(&sounds.rumble, rumble.at, -3.0, REACH);
    }
}

/// Chaque attaque a son cri ou son souffle avant de frapper.
fn announcements(
    sounds: Res<GiantSounds>,
    encounter: Res<Encounter>,
    giants: Query<&Stance, With<Ressac>>,
    mut speaker: Speaker,
    mut heard: Local<(usize, usize)>,
) {
    let (Some(attack), Some(stance)) = (&encounter.attack, giants.iter().next()) else {
        heard.0 = 0;
        return;
    };
    if heard.0 != encounter.count() {
        *heard = (encounter.count(), 0);
        let sound = match attack.kind {
            AttackKind::Blast => &sounds.inhale,
            AttackKind::Hurl | AttackKind::Slam => &sounds.roar,
        };
        speaker.play_far(sound, stance.mouth(), -1.0, REACH * 1.5);
    }
    for strike in attack.strikes.iter().skip(heard.1) {
        if attack.kind == AttackKind::Hurl {
            speaker.play_far(&sounds.incoming, strike.at + Vec3::Y * 6.0, -3.0, 14.0);
        }
    }
    heard.1 = attack.strikes.len();
}

fn impacts(
    sounds: Res<GiantSounds>,
    cameras: Query<&GlobalTransform, With<InkCamera>>,
    mut speaker: Speaker,
    mut strikes: MessageReader<StrikeLanded>,
    mut blocks: MessageReader<BlockBroken>,
    mut explosions: MessageReader<Exploded>,
    mut struck: MessageReader<GiantStruck>,
) {
    for strike in strikes.read() {
        let (sound, volume) = match strike.kind {
            AttackKind::Hurl => (&sounds.debris, 0.0),
            AttackKind::Slam => (&sounds.slam, 1.0),
            AttackKind::Blast => (&sounds.blast, 1.0),
        };
        speaker.play_far(sound, strike.at, volume, REACH);
    }
    for block in blocks.read() {
        match block.kind {
            BlockKind::Building => speaker.play_far(&sounds.collapse, block.at, 1.0, REACH * 2.0),
            _ => speaker.play_far(&sounds.debris, block.at, -5.0, 20.0),
        }
    }
    for explosion in explosions.read() {
        speaker.play_far(&sounds.explosion, explosion.at, 1.0, REACH);
    }
    let Some(ear) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for hit in struck.read() {
        if hit.by.is_none() {
            speaker.play_far(&sounds.hurt, hit.at, 1.0, REACH * 2.0);
            continue;
        }
        // Rapproché de l'oreille : le joueur doit savoir si sa balle a compté.
        let near = ear + (hit.at - ear).clamp_length_max(8.0);
        if hit.kept > 0.0 {
            speaker.play_far(&sounds.gill, near, -2.0, 12.0);
        } else {
            speaker.play_far(&sounds.ricochet, near, -9.0, 12.0);
        }
    }
}

#[derive(Resource)]
struct Alarm(Handle<AudioInstance>);

/// Le présage déclenche une voiture. L'arrivée la fait taire.
fn car_alarm(
    mut commands: Commands,
    sounds: Res<GiantSounds>,
    phase: Res<MonsterPhase>,
    encounter: Res<Encounter>,
    audio: Res<AudioChannel<Effects>>,
    alarm: Option<Res<Alarm>>,
    mut instances: ResMut<Assets<AudioInstance>>,
    cameras: Query<&GlobalTransform, With<InkCamera>>,
    blocks: Query<(&Block, &GlobalTransform)>,
) {
    let wanted = *phase == MonsterPhase::Omen && encounter.elapsed > 1.6;
    if !wanted {
        if let Some(alarm) = alarm {
            if let Some(mut instance) = instances.get_mut(&alarm.0) {
                instance.stop(AudioTween::linear(Duration::from_millis(120)));
            }
            commands.remove_resource::<Alarm>();
        }
        return;
    }
    let Some(ear) = cameras.iter().next() else {
        return;
    };
    let car = blocks
        .iter()
        .filter(|(block, _)| block.kind == BlockKind::Car)
        .map(|(_, at)| at.translation())
        .min_by(|a, b| {
            let distance = |at: &Vec3| at.distance_squared(ear.translation());
            distance(a).total_cmp(&distance(b))
        });
    let Some(path) = car.map(|car| car - ear.translation()) else {
        return;
    };
    let volume = -13.0 - 20.0 * (path.length() / 6.0).max(1.0).log10();
    let panning = 0.6 * path.normalize_or_zero().dot(*ear.right());
    match alarm {
        None => {
            let instance = audio
                .play(sounds.alarm.clone())
                .looped()
                .with_volume(volume)
                .with_panning(panning)
                .handle();
            commands.insert_resource(Alarm(instance));
        }
        Some(alarm) => {
            if let Some(mut instance) = instances.get_mut(&alarm.0) {
                let soon = AudioTween::linear(Duration::from_millis(60));
                instance.set_decibels(volume, soon);
                instance.set_panning(panning, AudioTween::linear(Duration::from_millis(60)));
            }
        }
    }
}

fn stop_alarm(
    mut commands: Commands,
    alarm: Option<Res<Alarm>>,
    mut instances: ResMut<Assets<AudioInstance>>,
) {
    if let Some(mut instance) = alarm.and_then(|alarm| instances.get_mut(&alarm.0)) {
        instance.stop(AudioTween::default());
    }
    commands.remove_resource::<Alarm>();
}
