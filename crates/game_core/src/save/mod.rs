//! Sauvegarde : un instantané sérialisable de la partie, derrière le trait `SaveStorage`.
//! Elle est automatique : des points de contrôle, déclarés dans les niveaux.
//! Le passage d'un niveau au suivant réutilise les mêmes enregistrements.

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    AppState, NetId,
    combat::{Health, Weapon, WeaponKind},
    director::Director,
    enemies::{self, Body, Brain, Climb, Enemy, EnemyState, SpawnIndex},
    interaction::{Container, NetIds, Pickup},
    inventory::Inventory,
    level::{Block, Door, LevelCompleted, LevelData, LevelSystems, Lock, Reinforcements},
    monster::{Encounter, MonsterPhase, Wounds},
    player::{Facing, Lamp, PlayerId, PlayerTuning, Vitals},
    rng::GameRng,
};

/// À augmenter quand une ancienne sauvegarde ne doit plus être reprise.
const FORMAT: u32 = 6;

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveSlot>()
            .init_resource::<Checkpoints>()
            .add_message::<SaveRequested>()
            .add_message::<SaveDone>()
            .add_systems(
                OnEnter(AppState::InGame),
                forget_checkpoints.in_set(LevelSystems::Populate),
            )
            .add_systems(
                OnEnter(AppState::InGame),
                restore
                    .after(LevelSystems::Populate)
                    .run_if(resource_exists::<PendingRestore>),
            )
            .add_systems(
                OnEnter(AppState::InGame),
                arrive
                    .after(LevelSystems::Populate)
                    .run_if(resource_exists::<Passage>)
                    .run_if(resource_exists::<PlayerTuning>),
            )
            .add_systems(
                FixedPostUpdate,
                leave
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<LevelData>),
            )
            .add_systems(
                FixedPostUpdate,
                (reach_checkpoint.run_if(in_state(AppState::InGame)), save)
                    .chain()
                    .run_if(resource_exists::<LevelData>)
                    .run_if(resource_exists::<PlayerTuning>),
            );
    }
}

/// Là où dorment les sauvegardes : fichiers sur desktop, stockage du navigateur plus tard.
pub trait SaveStorage: Send + Sync + 'static {
    fn read(&self) -> Option<String>;
    fn write(&mut self, text: &str) -> Result<(), String>;
}

#[derive(Default)]
struct Memory(Option<String>);

impl SaveStorage for Memory {
    fn read(&self) -> Option<String> {
        self.0.clone()
    }

    fn write(&mut self, text: &str) -> Result<(), String> {
        self.0 = Some(text.to_owned());
        Ok(())
    }
}

#[derive(Resource)]
pub struct SaveSlot(Box<dyn SaveStorage>);

impl Default for SaveSlot {
    fn default() -> Self {
        Self(Box::new(Memory::default()))
    }
}

impl SaveSlot {
    pub fn new(storage: impl SaveStorage) -> Self {
        Self(Box::new(storage))
    }

    /// Dernière partie enregistrée, si elle est lisible.
    pub fn load(&self) -> Option<SaveGame> {
        let text = self.0.read()?;
        match ron::from_str::<SaveGame>(&text) {
            Ok(game) if game.format == FORMAT => Some(game),
            Ok(game) => {
                warn!("sauvegarde d'un autre format : {}", game.format);
                None
            }
            Err(error) => {
                warn!("sauvegarde illisible : {error}");
                None
            }
        }
    }
}

/// À poser avant d'entrer en jeu pour reprendre cette partie.
#[derive(Resource, Clone, Debug)]
pub struct PendingRestore(pub SaveGame);

/// Points de contrôle déjà atteints dans ce niveau : chacun ne sert qu'une fois.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Checkpoints {
    /// Rangs dans `LevelData::checkpoints`.
    areas: Vec<usize>,
    /// Le monstre est reparti.
    encounter: bool,
}

fn forget_checkpoints(mut checkpoints: ResMut<Checkpoints>) {
    *checkpoints = Checkpoints::default();
}

/// Demande une sauvegarde au premier passage d'un point de contrôle. Tant qu'un danger est là,
/// il attend : on ne doit jamais reprendre dans les bras d'un ennemi.
fn reach_checkpoint(
    level: Res<LevelData>,
    phase: Res<MonsterPhase>,
    encounter: Res<Encounter>,
    players: Query<(&PlayerId, &Position, &Vitals)>,
    enemies: Query<&Brain, With<Enemy>>,
    mut checkpoints: ResMut<Checkpoints>,
    mut requests: MessageWriter<SaveRequested>,
) {
    let hunted = enemies.iter().any(|brain| {
        matches!(
            brain.state,
            EnemyState::Chase { .. } | EnemyState::Attack { .. }
        )
    });
    if *phase != MonsterPhase::Dormant || hunted {
        return;
    }
    let alive = || players.iter().filter(|(.., vitals)| !vitals.is_dead());
    let mut by = None;
    for (index, area) in level.checkpoints.iter().enumerate() {
        if checkpoints.areas.contains(&index) {
            continue;
        }
        let first = alive()
            .filter(|(_, at, _)| area.contains(at.0.xz()))
            .map(|(id, ..)| *id)
            .min();
        if first.is_some() {
            checkpoints.areas.push(index);
            by = by.or(first);
        }
    }
    // Sur la sortie, le niveau se termine : reprendre là ramènerait droit à la fin.
    let leaving = alive().any(|(_, at, _)| level.exit.contains(at.0.xz()));
    if encounter.is_over() && !checkpoints.encounter && !leaving {
        let first = alive().map(|(id, ..)| *id).min();
        checkpoints.encounter = first.is_some();
        by = by.or(first);
    }
    if let Some(player) = by {
        requests.write(SaveRequested { player });
    }
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SaveRequested {
    pub player: PlayerId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveOutcome {
    Saved,
    /// Le monstre est là.
    Forbidden,
    Failed,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SaveDone {
    pub player: PlayerId,
    pub outcome: SaveOutcome,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveGame {
    format: u32,
    pub level: String,
    rng: GameRng,
    phase: MonsterPhase,
    wounds: Wounds,
    encounter: Encounter,
    director: Director,
    ids: NetIds,
    players: Vec<PlayerRecord>,
    doors: Vec<(NetId, Lock, bool)>,
    pickups: Vec<(NetId, Pickup, Vec3)>,
    searched: Vec<NetId>,
    enemies: Vec<EnemyRecord>,
    reinforcements: Reinforcements,
    checkpoints: Checkpoints,
    /// Volumes du décor réduits en carcasse.
    broken: Vec<NetId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct PlayerRecord {
    id: PlayerId,
    at: Vec3,
    facing: Facing,
    health: Health,
    inventory: Inventory,
    weapon: WeaponKind,
    lamp: Lamp,
}

type PlayerState<'a> = (
    &'a PlayerId,
    &'a Position,
    &'a Facing,
    &'a Health,
    &'a Inventory,
    &'a Weapon,
    &'a Lamp,
    &'a Vitals,
);

/// Joueurs debout, dans un ordre fixe.
fn record(players: &Query<PlayerState>) -> Vec<PlayerRecord> {
    let mut records: Vec<_> = players
        .iter()
        .filter(|player| !player.7.is_dead())
        .map(
            |(id, at, facing, health, inventory, weapon, lamp, _)| PlayerRecord {
                id: *id,
                at: at.0,
                facing: *facing,
                health: *health,
                inventory: inventory.clone(),
                weapon: weapon.kind,
                lamp: *lamp,
            },
        )
        .collect();
    records.sort_by_key(|player| player.id);
    records
}

fn revive(commands: &mut Commands, player: &PlayerRecord) {
    let loaded = player
        .inventory
        .find(player.weapon.item())
        .map_or(0, |stack| stack.charge);
    commands.spawn((
        player.id,
        Transform::from_translation(player.at),
        player.facing,
        player.health,
        player.inventory.clone(),
        Weapon::new(player.weapon, loaded),
        player.lamp,
        DespawnOnExit(AppState::InGame),
    ));
}

/// Ce que l'on emporte d'un niveau au suivant. Présente de la sortie à l'entrée en jeu.
#[derive(Resource, Clone, Debug)]
pub struct Passage {
    pub level: String,
    players: Vec<PlayerRecord>,
    wounds: Wounds,
    director: Director,
}

/// Sortie atteinte : niveau suivant, ou fin de la partie.
fn leave(
    mut commands: Commands,
    mut done: MessageReader<LevelCompleted>,
    level: Res<LevelData>,
    (wounds, director): (Res<Wounds>, Res<Director>),
    players: Query<PlayerState>,
    mut next: ResMut<NextState<AppState>>,
) {
    if done.read().count() == 0 {
        return;
    }
    let Some(following) = &level.next else {
        next.set(AppState::Ending);
        return;
    };
    commands.insert_resource(Passage {
        level: following.clone(),
        players: record(&players),
        wounds: wounds.clone(),
        director: director.clone(),
    });
    next.set(AppState::Loading);
}

fn arrive(
    mut commands: Commands,
    passage: Res<Passage>,
    level: Res<LevelData>,
    tuning: Res<PlayerTuning>,
    mut wounds: ResMut<Wounds>,
    mut director: ResMut<Director>,
) {
    *wounds = passage.wounds.clone();
    *director = passage.director.clone();
    director.change_zone();
    for (rank, player) in passage.players.iter().enumerate() {
        // Côte à côte, pour ne pas naître l'un dans l'autre.
        let start = level.start.at + Vec2::X * rank as f32;
        revive(
            &mut commands,
            &PlayerRecord {
                at: Vec3::new(start.x, tuning.body.center_height(), start.y),
                facing: Facing(level.start.yaw.to_radians()),
                ..player.clone()
            },
        );
    }
    commands.remove_resource::<Passage>();
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct EnemyRecord {
    index: usize,
    at: Vec3,
    facing: Facing,
    health: Health,
    body: Body,
    climb: f32,
    dead: bool,
}

fn save(
    mut requests: MessageReader<SaveRequested>,
    level: Res<LevelData>,
    (phase, wounds, encounter, director): (
        Res<MonsterPhase>,
        Res<Wounds>,
        Res<Encounter>,
        Res<Director>,
    ),
    rng: Res<GameRng>,
    ids: Res<NetIds>,
    (reinforcements, checkpoints): (Res<Reinforcements>, Res<Checkpoints>),
    mut slot: ResMut<SaveSlot>,
    players: Query<PlayerState>,
    doors: Query<(&NetId, &Door)>,
    pickups: Query<(&NetId, &Pickup, &Transform)>,
    containers: Query<(&NetId, &Container)>,
    blocks: Query<(&NetId, &Block)>,
    enemies: Query<(
        &SpawnIndex,
        &Position,
        &Facing,
        &Health,
        &Body,
        &Climb,
        &Brain,
    )>,
    mut done: MessageWriter<SaveDone>,
) {
    for request in requests.read() {
        let outcome = if *phase != MonsterPhase::Dormant {
            SaveOutcome::Forbidden
        } else {
            let mut game = SaveGame {
                format: FORMAT,
                level: level.name.clone(),
                rng: rng.clone(),
                phase: *phase,
                wounds: wounds.clone(),
                encounter: encounter.clone(),
                director: director.clone(),
                ids: ids.clone(),
                players: record(&players),
                doors: doors.iter().map(|(id, d)| (*id, d.lock, d.open)).collect(),
                pickups: pickups
                    .iter()
                    .map(|(id, pickup, at)| (*id, *pickup, at.translation))
                    .collect(),
                searched: containers
                    .iter()
                    .filter(|(_, container)| container.opened)
                    .map(|(id, _)| *id)
                    .collect(),
                enemies: enemies
                    .iter()
                    .map(
                        |(index, at, facing, health, body, climb, brain)| EnemyRecord {
                            index: index.0,
                            at: at.0,
                            facing: *facing,
                            health: *health,
                            body: *body,
                            climb: climb.0.round(),
                            // Un corps à terre au moment de sauver y reste.
                            dead: !Enemy::is_alive(&brain.state),
                        },
                    )
                    .collect(),
                reinforcements: reinforcements.clone(),
                checkpoints: checkpoints.clone(),
                broken: blocks
                    .iter()
                    .filter(|(_, block)| block.broken)
                    .map(|(id, _)| *id)
                    .collect(),
            };
            // Un ordre fixe : deux sauvegardes du même instant sont identiques.
            game.doors.sort_by_key(|d| d.0.0);
            game.pickups.sort_by_key(|p| p.0.0);
            game.searched.sort_by_key(|id| id.0);
            game.enemies.sort_by_key(|e| e.index);
            game.broken.sort_by_key(|id| id.0);
            match ron::to_string(&game)
                .map_err(|error| error.to_string())
                .and_then(|text| slot.0.write(&text))
            {
                Ok(()) => SaveOutcome::Saved,
                Err(error) => {
                    error!("sauvegarde impossible : {error}");
                    SaveOutcome::Failed
                }
            }
        };
        done.write(SaveDone {
            player: request.player,
            outcome,
        });
    }
}

/// Remplace l'état d'un niveau tout juste peuplé par celui de la sauvegarde.
fn restore(
    mut commands: Commands,
    pending: Res<PendingRestore>,
    level: Res<LevelData>,
    mut rng: ResMut<GameRng>,
    mut phase: ResMut<MonsterPhase>,
    mut wounds: ResMut<Wounds>,
    mut encounter: ResMut<Encounter>,
    mut director: ResMut<Director>,
    mut doors: Query<(&NetId, &mut Door)>,
    mut containers: Query<(&NetId, &mut Container)>,
    mut blocks: Query<(Entity, &NetId, &mut Block)>,
    pickups: Query<Entity, With<Pickup>>,
    old_enemies: Query<Entity, With<Enemy>>,
) {
    let game = &pending.0;
    *rng = game.rng.clone();
    *phase = game.phase;
    *wounds = game.wounds.clone();
    *encounter = game.encounter.clone();
    *director = game.director.clone();
    commands.insert_resource(game.ids.clone());
    commands.insert_resource(game.reinforcements.clone());
    commands.insert_resource(game.checkpoints.clone());
    for (entity, id, mut block) in &mut blocks {
        if game.broken.contains(id) {
            block.wreck(entity, &mut commands);
        }
    }
    for (id, mut door) in &mut doors {
        if let Some((_, lock, open)) = game.doors.iter().find(|door| door.0 == *id) {
            door.lock = *lock;
            door.open = *open;
        }
    }
    for (id, mut container) in &mut containers {
        container.opened = game.searched.contains(id);
    }
    for entity in pickups.iter().chain(&old_enemies) {
        commands.entity(entity).despawn();
    }
    for (id, pickup, at) in &game.pickups {
        commands.spawn((
            *pickup,
            *id,
            Transform::from_translation(*at),
            DespawnOnExit(AppState::InGame),
        ));
    }
    for record in &game.enemies {
        let Some(spot) = level.enemies.get(record.index) else {
            continue;
        };
        let entity = enemies::spawn(&mut commands, record.index, spot, level.height);
        let mut entity = commands.entity(entity);
        entity.insert((
            Transform::from_translation(record.at),
            record.facing,
            record.health,
            record.body,
            Climb(record.climb),
        ));
        if record.dead {
            entity.insert((Brain::new(EnemyState::Dead), ColliderDisabled));
        }
    }
    for player in &game.players {
        revive(&mut commands, player);
    }
    commands.remove_resource::<PendingRestore>();
}
