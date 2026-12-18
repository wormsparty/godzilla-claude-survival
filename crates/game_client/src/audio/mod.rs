//! Audio par `bevy_kira_audio`. La musique du monstre est dans `music`.

use bevy::prelude::*;
use bevy_asset_loader::prelude::*;
use bevy_kira_audio::prelude::*;
use game_core::{
    AppState, NetId,
    avian3d::prelude::*,
    combat::{
        DamageDealt, Died, DryFired, Impact, KnifeBroke, PlayerHurt, ReloadStarted, ShotFired,
        Slashed, WeaponKind,
    },
    enemies::{
        Brain, DoorStruck, Enemy, EnemyAlerted, EnemyAttacked, EnemyKind, EnemyRose, EnemyState,
    },
    interaction::{Interacted, Outcome},
    inventory::ItemUsed,
    level::GameLayer,
    monster::is_giant,
    player::{Lamp, PlayerDodged, PlayerId},
    save::{SaveDone, SaveOutcome},
};

use crate::{
    animation::Footstep, creatures::CreatureStep, input::LocalPlayer, render::InkCamera,
    ui::MenuSound,
};

mod giant;
mod music;

pub use giant::GiantSounds;
pub use music::{MusicAssets, MusicTuning};

pub struct ClientAudioPlugin;

impl Plugin for ClientAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Acoustics>();
        app.add_plugins((
            bevy_kira_audio::AudioPlugin,
            music::MusicPlugin,
            giant::GiantAudioPlugin,
        ))
        .add_systems(
            Update,
            (
                combat_sounds,
                movement_sounds,
                creature_voices,
                creature_events,
                object_sounds,
                body_sounds,
            )
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(Update, menu_sounds.run_if(resource_exists::<SoundAssets>))
        .add_systems(OnEnter(AppState::InGame), start_ambience)
        .add_systems(OnExit(AppState::InGame), stop_ambience);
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
    #[asset(paths("audio/shotgun_1.ogg", "audio/shotgun_2.ogg"), collection(typed))]
    shotgun_shots: Vec<Handle<AudioSource>>,
    #[asset(
        paths("audio/drowned_idle_1.ogg", "audio/drowned_idle_2.ogg"),
        collection(typed)
    )]
    drowned_idle: Vec<Handle<AudioSource>>,
    #[asset(
        paths("audio/crawler_idle_1.ogg", "audio/crawler_idle_2.ogg"),
        collection(typed)
    )]
    crawler_idle: Vec<Handle<AudioSource>>,
    #[asset(path = "audio/shotgun_reload.ogg")]
    shotgun_reload: Handle<AudioSource>,
    #[asset(path = "audio/drowned_alert.ogg")]
    drowned_alert: Handle<AudioSource>,
    #[asset(path = "audio/drowned_attack.ogg")]
    drowned_attack: Handle<AudioSource>,
    #[asset(path = "audio/drowned_hurt.ogg")]
    drowned_hurt: Handle<AudioSource>,
    #[asset(path = "audio/drowned_down.ogg")]
    drowned_down: Handle<AudioSource>,
    #[asset(path = "audio/crawler_alert.ogg")]
    crawler_alert: Handle<AudioSource>,
    #[asset(path = "audio/crawler_attack.ogg")]
    crawler_attack: Handle<AudioSource>,
    #[asset(path = "audio/crawler_hurt.ogg")]
    crawler_hurt: Handle<AudioSource>,
    #[asset(path = "audio/crawler_step.ogg")]
    crawler_step: Handle<AudioSource>,
    #[asset(path = "audio/door_open.ogg")]
    door_open: Handle<AudioSource>,
    #[asset(path = "audio/door_close.ogg")]
    door_close: Handle<AudioSource>,
    #[asset(path = "audio/door_locked.ogg")]
    door_locked: Handle<AudioSource>,
    #[asset(path = "audio/door_unlock.ogg")]
    door_unlock: Handle<AudioSource>,
    #[asset(path = "audio/door_strike.ogg")]
    door_strike: Handle<AudioSource>,
    #[asset(path = "audio/pickup.ogg")]
    pickup: Handle<AudioSource>,
    #[asset(path = "audio/container.ogg")]
    container: Handle<AudioSource>,
    #[asset(path = "audio/heal.ogg")]
    heal: Handle<AudioSource>,
    #[asset(path = "audio/knife_swing.ogg")]
    knife_swing: Handle<AudioSource>,
    #[asset(path = "audio/knife_hit.ogg")]
    knife_hit: Handle<AudioSource>,
    #[asset(path = "audio/knife_break.ogg")]
    knife_break: Handle<AudioSource>,
    #[asset(path = "audio/ines_hurt.ogg")]
    ines_hurt: Handle<AudioSource>,
    #[asset(path = "audio/lamp.ogg")]
    lamp: Handle<AudioSource>,
    #[asset(path = "audio/recorder.ogg")]
    recorder: Handle<AudioSource>,
    #[asset(path = "audio/ambience.ogg")]
    ambience: Handle<AudioSource>,
    #[asset(path = "audio/menu_move.ogg")]
    menu_move: Handle<AudioSource>,
    #[asset(path = "audio/menu_confirm.ogg")]
    menu_confirm: Handle<AudioSource>,
}

/// Sons brefs, placés une fois pour toutes par rapport à l'auditeur.
#[derive(bevy::ecs::system::SystemParam)]
struct Speaker<'w, 's> {
    audio: Res<'w, Audio>,
    listener: Query<'w, 's, &'static GlobalTransform, With<InkCamera>>,
    space: SpatialQuery<'w, 's>,
    /// Varie la hauteur : deux sons identiques à la suite s'entendent.
    count: Local<'s, u32>,
}

impl Speaker<'_, '_> {
    fn play(&mut self, sound: &Handle<AudioSource>, at: Vec3, decibels: f32) {
        self.emit(sound, at, decibels, 3.0, true);
    }

    /// Son assez puissant pour que les murs n'y changent rien. `reach` : distance où il garde
    /// tout son volume.
    fn play_far(&mut self, sound: &Handle<AudioSource>, at: Vec3, decibels: f32, reach: f32) {
        self.emit(sound, at, decibels, reach, false);
    }

    fn emit(
        &mut self,
        sound: &Handle<AudioSource>,
        at: Vec3,
        decibels: f32,
        reach: f32,
        muffled: bool,
    ) {
        let Some(listener) = self.listener.iter().next() else {
            return;
        };
        let path = at - listener.translation();
        let distance = path.length();
        let falloff = -20.0 * (distance / reach).max(1.0).log10();
        // Un mur entre la source et l'oreille étouffe le son sans le cacher.
        let blocked = muffled
            && distance > 2.0
            && Dir3::new(-path).is_ok_and(|direction| {
                self.space
                    .cast_ray(
                        at,
                        direction,
                        distance,
                        true,
                        &SpatialQueryFilter::from_mask(GameLayer::World),
                    )
                    .is_some()
            });
        let falloff = if blocked { falloff - 7.0 } else { falloff };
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
        let takes = match (shot.weapon, *acoustics) {
            (WeaponKind::Shotgun, _) => &sounds.shotgun_shots,
            (_, Acoustics::Indoor) => &sounds.indoor_shots,
            (_, Acoustics::Outdoor) => &sounds.outdoor_shots,
        };
        if let Some(sound) = takes.get(*shot_index % takes.len().max(1)) {
            speaker.play(sound, shot.origin, -1.0);
        }
        // Une gerbe n'a qu'un son d'impact, celui d'un corps touché de préférence.
        let impacts = || shot.traces.iter().filter_map(|trace| trace.impact);
        let loudest = impacts()
            .find(|impact| impact.target.is_some())
            .or_else(|| impacts().next());
        // Ressac répond avec ses propres sons, voir `giant`.
        let giant = |impact: &Impact| impact.target.is_some_and(is_giant);
        if let Some(impact) = loudest.filter(|impact| !giant(impact)) {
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
    for event in reloads.read() {
        let sound = match event.weapon {
            WeaponKind::Pistol => &sounds.reload,
            WeaponKind::Shotgun => &sounds.shotgun_reload,
        };
        if let Some(at) = place(event.player) {
            speaker.play(sound, at, -6.0);
        }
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

/// Au repos, chacun a sa voix : on repère un ennemi à l'oreille avant de le voir.
fn creature_voices(
    time: Res<Time>,
    sounds: Res<SoundAssets>,
    enemies: Query<(&NetId, &Enemy, &Brain, &GlobalTransform)>,
    mut speaker: Speaker,
) {
    let (now, before) = (time.elapsed_secs(), time.elapsed_secs() - time.delta_secs());
    for (id, enemy, brain, at) in &enemies {
        if !Enemy::is_alive(&brain.state) {
            continue;
        }
        let (period, voices, volume) = match enemy.0 {
            EnemyKind::Drowned => (6.5, &sounds.drowned_idle, -7.0),
            EnemyKind::Crawler => (3.4, &sounds.crawler_idle, -6.0),
        };
        let hunting = matches!(brain.state, EnemyState::Chase { .. });
        let period = if hunting { period * 0.55 } else { period };
        // Décalage propre à chacun, pour qu'ils ne parlent pas d'une seule voix.
        let offset = id.0 as f32 * 2.39;
        let turn = ((now + offset) / period).floor();
        if turn > ((before + offset) / period).floor() {
            let pick = (turn as usize + id.0 as usize) % voices.len().max(1);
            if let Some(voice) = voices.get(pick) {
                speaker.play(voice, at.translation() + Vec3::Y, volume);
            }
        }
    }
}

fn creature_events(
    sounds: Res<SoundAssets>,
    enemies: Query<(&NetId, &Enemy, &Brain, &GlobalTransform)>,
    mut speaker: Speaker,
    mut alerts: MessageReader<EnemyAlerted>,
    mut attacks: MessageReader<EnemyAttacked>,
    mut rises: MessageReader<EnemyRose>,
    mut damage: MessageReader<DamageDealt>,
    mut deaths: MessageReader<Died>,
    mut steps: MessageReader<CreatureStep>,
) {
    let find = |id: NetId| {
        enemies
            .iter()
            .find(|enemy| *enemy.0 == id)
            .map(|(_, enemy, brain, at)| (enemy.0, brain.state, at.translation() + Vec3::Y))
    };
    for (kind, _, at) in alerts.read().filter_map(|event| find(event.enemy)) {
        let sound = match kind {
            EnemyKind::Drowned => &sounds.drowned_alert,
            EnemyKind::Crawler => &sounds.crawler_alert,
        };
        speaker.play(sound, at, -2.0);
    }
    for (kind, _, at) in attacks.read().filter_map(|event| find(event.enemy)) {
        let sound = match kind {
            EnemyKind::Drowned => &sounds.drowned_attack,
            EnemyKind::Crawler => &sounds.crawler_attack,
        };
        speaker.play(sound, at, 0.0);
    }
    for (_, _, at) in rises.read().filter_map(|event| find(event.enemy)) {
        speaker.play(&sounds.drowned_alert, at, -3.0);
    }
    // Une gerbe blesse plusieurs fois à la fois : une seule plainte par corps.
    let mut hurt: Vec<NetId> = damage.read().map(|hit| hit.target).collect();
    hurt.extend(deaths.read().map(|event| event.target));
    hurt.sort_by_key(|id| id.0);
    hurt.dedup();
    for (kind, state, at) in hurt.into_iter().filter_map(find) {
        let sound = match (kind, state) {
            (EnemyKind::Drowned, EnemyState::Down { .. }) => &sounds.drowned_down,
            (EnemyKind::Drowned, _) => &sounds.drowned_hurt,
            (EnemyKind::Crawler, _) => &sounds.crawler_hurt,
        };
        speaker.play(sound, at, -4.0);
    }
    for step in steps.read() {
        match step.kind {
            EnemyKind::Crawler => speaker.play(&sounds.crawler_step, step.at, -8.0),
            EnemyKind::Drowned => {
                if let Some(sound) = sounds.steps.first() {
                    speaker.play(sound, step.at, -11.0);
                }
            }
        }
    }
}

fn object_sounds(
    sounds: Res<SoundAssets>,
    players: Query<(&PlayerId, &GlobalTransform)>,
    mut speaker: Speaker,
    mut interactions: MessageReader<Interacted>,
    mut strikes: MessageReader<DoorStruck>,
    mut saves: MessageReader<SaveDone>,
) {
    for event in interactions.read() {
        let (sound, volume) = match event.outcome {
            Outcome::Took(_) => (&sounds.pickup, -5.0),
            Outcome::Full(_) | Outcome::Locked(_) | Outcome::Bolted => (&sounds.door_locked, -5.0),
            Outcome::Searched(_) | Outcome::ChestOpened => (&sounds.container, -5.0),
            Outcome::DoorOpened => (&sounds.door_open, -5.0),
            Outcome::DoorClosed => (&sounds.door_close, -5.0),
            Outcome::Unlocked(_) | Outcome::Unbolted => (&sounds.door_unlock, -3.0),
        };
        speaker.play(sound, event.at + Vec3::Y, volume);
    }
    for strike in strikes.read() {
        let sound = if strike.opened {
            &sounds.door_open
        } else {
            &sounds.door_strike
        };
        speaker.play(sound, strike.at + Vec3::Y, 0.0);
    }
    for done in saves
        .read()
        .filter(|done| done.outcome == SaveOutcome::Saved)
    {
        if let Some((_, at)) = players.iter().find(|(id, _)| **id == done.player) {
            speaker.play(&sounds.recorder, at.translation(), -4.0);
        }
    }
}

fn body_sounds(
    sounds: Res<SoundAssets>,
    players: Query<(&PlayerId, &GlobalTransform)>,
    lamps: Query<(Ref<Lamp>, &GlobalTransform), With<LocalPlayer>>,
    mut speaker: Speaker,
    mut hits: MessageReader<PlayerHurt>,
    mut slashes: MessageReader<Slashed>,
    mut breaks: MessageReader<KnifeBroke>,
    mut uses: MessageReader<ItemUsed>,
) {
    let place = |player: PlayerId| {
        players
            .iter()
            .find(|(id, _)| **id == player)
            .map_or(Vec3::ZERO, |(_, at)| at.translation())
    };
    for hit in hits.read() {
        speaker.play(&sounds.ines_hurt, place(hit.player), -2.0);
    }
    for slash in slashes.read() {
        speaker.play(&sounds.knife_swing, place(slash.player), -5.0);
        if let Some(at) = slash.hit {
            speaker.play(&sounds.knife_hit, at, -3.0);
        }
    }
    for event in breaks.read() {
        speaker.play(&sounds.knife_break, place(event.player), -3.0);
    }
    for event in uses.read() {
        speaker.play(&sounds.heal, place(event.player), -5.0);
    }
    for (lamp, at) in &lamps {
        if lamp.is_changed() && !lamp.is_added() {
            speaker.play(&sounds.lamp, at.translation(), -6.0);
        }
    }
}

fn menu_sounds(sounds: Res<SoundAssets>, audio: Res<Audio>, mut events: MessageReader<MenuSound>) {
    for event in events.read() {
        let sound = match event {
            MenuSound::Move => &sounds.menu_move,
            MenuSound::Confirm => &sounds.menu_confirm,
        };
        audio.play(sound.clone());
    }
}

#[derive(Resource)]
struct Ambience(Handle<AudioInstance>);

fn start_ambience(mut commands: Commands, sounds: Res<SoundAssets>, audio: Res<Audio>) {
    let fade = AudioTween::linear(std::time::Duration::from_secs(3));
    let instance = audio
        .play(sounds.ambience.clone())
        .looped()
        .with_volume(-6.0)
        .fade_in(fade)
        .handle();
    commands.insert_resource(Ambience(instance));
}

fn stop_ambience(
    mut commands: Commands,
    ambience: Option<Res<Ambience>>,
    mut instances: ResMut<Assets<AudioInstance>>,
) {
    if let Some(mut instance) = ambience.and_then(|a| instances.get_mut(&a.0)) {
        instance.stop(AudioTween::linear(std::time::Duration::from_secs(1)));
    }
    commands.remove_resource::<Ambience>();
}
