//! Musique du monstre : cinq pistes de même longueur, mixées selon `MonsterPhase`.

use std::time::Duration;

use bevy::prelude::*;
use bevy_asset_loader::prelude::*;
use bevy_kira_audio::prelude::*;
use game_core::{
    AppState,
    data::RonAssetPlugin,
    monster::{Encounter, MonsterPhase, Mood},
};
use serde::Deserialize;

use super::Ambience;

const STEMS: usize = 5;
const SILENCE: f32 = -60.0;
/// Écart toléré entre deux pistes, en secondes.
const TIGHT: f64 = 0.0005;
/// Images identiques avant de croire un écart mesuré : l'une d'elles a pu être lue pendant que le
/// fil audio publiait les positions.
const STEADY_FRAMES: u32 = 10;

pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<MusicTuning>::new("music.ron"))
            .init_resource::<Score>()
            .add_audio_channel::<Music>()
            .add_systems(
                Update,
                (conduct, align)
                    .chain()
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<MusicTuning>)
                    .run_if(resource_exists::<MusicAssets>),
            )
            .add_systems(OnExit(AppState::InGame), silence);
    }
}

/// Canal réservé aux pistes : l'arrêter ne coupe aucun effet.
#[derive(Resource)]
struct Music;

#[derive(AssetCollection, Resource)]
pub struct MusicAssets {
    /// Dans l'ordre de `Mix::levels`.
    #[asset(
        paths(
            "audio/music_drums.ogg",
            "audio/music_bass.ogg",
            "audio/music_arp.ogg",
            "audio/music_lead.ogg",
            "audio/music_tension.ogg"
        ),
        collection(typed)
    )]
    stems: Vec<Handle<AudioSource>>,
    #[asset(path = "audio/music_impact.ogg")]
    impact: Handle<AudioSource>,
}

/// Réglages chargés depuis `assets/data/main.music.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct MusicTuning {
    beats_per_minute: f64,
    beats_per_bar: u32,
    bars: u32,
    impact: f32,
    cut: f32,
    dormant: Cue,
    omen: Cue,
    arrival: Cue,
    rampage: Cue,
    shelter: Cue,
    opening: Cue,
    retreat: Cue,
}

#[derive(Clone, Debug, Deserialize)]
struct Cue {
    mix: Mix,
    ambience: f32,
    fade: f32,
    on_bar: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct Mix {
    drums: f32,
    bass: f32,
    arp: f32,
    lead: f32,
    tension: f32,
}

impl Mix {
    fn levels(&self) -> [f32; STEMS] {
        [self.drums, self.bass, self.arp, self.lead, self.tension]
    }
}

impl MusicTuning {
    fn cue(&self, (phase, mood): Moment) -> &Cue {
        match phase {
            MonsterPhase::Rampage if mood == Mood::Shelter => &self.shelter,
            MonsterPhase::Rampage if mood == Mood::Opening => &self.opening,
            MonsterPhase::Dormant => &self.dormant,
            MonsterPhase::Omen => &self.omen,
            MonsterPhase::Arrival => &self.arrival,
            MonsterPhase::Rampage => &self.rampage,
            MonsterPhase::Retreat => &self.retreat,
        }
    }

    fn bar_seconds(&self) -> f64 {
        60.0 / self.beats_per_minute * f64::from(self.beats_per_bar)
    }

    fn loop_seconds(&self) -> f64 {
        self.bar_seconds() * f64::from(self.bars)
    }

    fn bar_at(&self, position: f64) -> u32 {
        (position / self.bar_seconds()) as u32
    }
}

/// Phase du monstre, puis situation du joueur dans cette phase.
type Moment = (MonsterPhase, Mood);

/// Ce qui joue en ce moment.
#[derive(Resource, Default)]
struct Score {
    /// Vide quand la musique est arrêtée.
    stems: Vec<Handle<AudioInstance>>,
    /// Phase dont le mixage est en place. Elle suit `MonsterPhase`, parfois une mesure plus tard.
    mixed: Moment,
    bar: u32,
    aligned: bool,
    /// Retards mesurés sur la première piste, et nombre d'images où ils n'ont pas changé.
    late: [f64; STEMS],
    steady: u32,
}

fn tween(seconds: f32) -> AudioTween {
    AudioTween::linear(Duration::from_secs_f32(seconds.max(0.0)))
}

/// Positions de toutes les pistes, ou rien si l'une d'elles n'a pas encore démarré.
fn positions(
    stems: &[Handle<AudioInstance>],
    instances: &Assets<AudioInstance>,
) -> Option<[f64; STEMS]> {
    let mut found = [0.0; STEMS];
    if stems.len() != STEMS {
        return None;
    }
    for (slot, stem) in found.iter_mut().zip(stems) {
        *slot = instances
            .state(stem)
            .position()
            .filter(|position| *position > 0.0)?;
    }
    Some(found)
}

fn conduct(
    phase: Res<MonsterPhase>,
    encounter: Res<Encounter>,
    tuning: Res<MusicTuning>,
    assets: Res<MusicAssets>,
    music: Res<AudioChannel<Music>>,
    audio: Res<Audio>,
    ambience: Option<Res<Ambience>>,
    mut score: ResMut<Score>,
    mut instances: ResMut<Assets<AudioInstance>>,
) {
    let heard = positions(&score.stems, &instances);
    let bar = heard.map(|heard| tuning.bar_at(heard[0]));
    let on_downbeat = bar.is_some_and(|bar| bar != score.bar);
    score.bar = bar.unwrap_or_default();
    let moment = (*phase, encounter.mood);
    if moment == score.mixed {
        return;
    }

    let cue = tuning.cue(moment);
    let fade = tween(cue.fade);
    let same_phase = score.mixed.0 == *phase;
    match *phase {
        _ if same_phase && *phase != MonsterPhase::Rampage => {}
        MonsterPhase::Dormant => {
            music.stop().fade_out(fade);
            *score = Score::default();
        }
        // L'arrivée n'attend pas la mesure : c'est elle qui donne le premier temps.
        MonsterPhase::Arrival => {
            music.stop().fade_out(tween(tuning.cut));
            *score = start(&music, &assets, &tuning, cue);
            audio.play(assets.impact.clone()).with_volume(tuning.impact);
        }
        _ if score.stems.is_empty() => *score = start(&music, &assets, &tuning, cue),
        _ if heard.is_none() || (cue.on_bar && !on_downbeat) => return,
        _ => {
            for (stem, level) in score.stems.iter().zip(cue.mix.levels()) {
                if let Some(mut instance) = instances.get_mut(stem) {
                    instance.set_decibels(level, fade);
                }
            }
        }
    }
    score.mixed = moment;
    if let Some(mut instance) = ambience.and_then(|ambience| instances.get_mut(&ambience.0)) {
        instance.set_decibels(cue.ambience, fade);
    }
}

/// Lance toutes les pistes, même muettes : elles entreront plus tard sans se chercher.
fn start(
    music: &AudioChannel<Music>,
    assets: &MusicAssets,
    tuning: &MusicTuning,
    cue: &Cue,
) -> Score {
    let stems = assets
        .stems
        .iter()
        .zip(cue.mix.levels())
        .map(|(stem, level)| {
            let mut command = music.play(stem.clone());
            command
                .loop_from(0.0)
                .loop_until(tuning.loop_seconds())
                .with_volume(level);
            if level > SILENCE {
                command.fade_in(tween(cue.fade));
            }
            command.handle()
        })
        .collect();
    Score { stems, ..default() }
}

/// Kira peut lancer deux pistes dans deux blocs audio différents : on rattrape l'écart une fois.
fn align(mut score: ResMut<Score>, mut instances: ResMut<Assets<AudioInstance>>) {
    if score.aligned {
        return;
    }
    let Some(heard) = positions(&score.stems, &instances) else {
        return;
    };
    let late = heard.map(|position| heard[0] - position);
    if late
        .iter()
        .zip(score.late)
        .any(|(now, before)| (now - before).abs() > TIGHT)
    {
        score.late = late;
        score.steady = 0;
        return;
    }
    score.steady += 1;
    if score.steady < STEADY_FRAMES {
        return;
    }
    score.steady = 0;
    score.aligned = true;
    for (stem, late) in score.stems.clone().iter().zip(late) {
        if late.abs() > TIGHT {
            // On mesurera encore après le saut.
            score.aligned = false;
            debug!("piste décalée de {:.1} ms, rattrapée", late * 1000.0);
            if let Some(mut instance) = instances.get_mut(stem) {
                instance.seek_by(late);
            }
        }
    }
    if score.aligned {
        debug!("pistes de musique alignées");
    }
}

fn silence(music: Res<AudioChannel<Music>>, mut score: ResMut<Score>) {
    music.stop().fade_out(tween(1.0));
    *score = Score::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning() -> MusicTuning {
        ron::from_str(include_str!("../../../../assets/data/main.music.ron")).unwrap()
    }

    #[test]
    fn bars_follow_the_generated_files() {
        let tuning = tuning();
        // 16 mesures de 90 000 échantillons à 44,1 kHz, voir `tools/audio/music.py`.
        assert!((tuning.loop_seconds() - 1_440_000.0 / 44_100.0).abs() < 1e-6);
        assert_eq!(tuning.bar_at(0.0), 0);
        assert_eq!(tuning.bar_at(tuning.bar_seconds() * 3.5), 3);
    }

    #[test]
    fn only_the_monster_brings_the_beat() {
        let tuning = tuning();
        let drums = |phase| tuning.cue((phase, Mood::Chase)).mix.drums > SILENCE;
        assert!(!drums(MonsterPhase::Omen) && !drums(MonsterPhase::Retreat));
        assert!(drums(MonsterPhase::Arrival) && drums(MonsterPhase::Rampage));
        let calm = &tuning.cue((MonsterPhase::Dormant, Mood::Chase)).mix;
        assert!(calm.levels().iter().all(|level| *level <= SILENCE));
    }
}
