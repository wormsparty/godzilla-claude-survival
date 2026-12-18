//! Sauvegarde : un instantané sérialisable de la partie, derrière le trait `SaveStorage`.

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    AppState, NetId,
    combat::{Health, Weapon, WeaponKind},
    enemies::{self, Body, Brain, Climb, Enemy, EnemyState, SpawnIndex},
    interaction::{Container, NetIds, Pickup},
    inventory::{Inventory, Stash},
    level::{Door, LevelData, LevelSystems, Lock, Reinforcements},
    monster::MonsterPhase,
    player::{Facing, Lamp, PlayerId, PlayerTuning, Vitals},
    rng::GameRng,
};

/// À augmenter quand une ancienne sauvegarde ne doit plus être reprise.
const FORMAT: u32 = 2;

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveSlot>()
            .add_message::<SaveRequested>()
            .add_message::<SaveDone>()
            .add_systems(
                OnEnter(AppState::InGame),
                restore
                    .after(LevelSystems::Populate)
                    .run_if(resource_exists::<PendingRestore>),
            )
            .add_systems(
                FixedPostUpdate,
                save.run_if(resource_exists::<LevelData>)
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

/// Rien ne l'envoie encore dans le jeu : la façon de sauvegarder reste à choisir.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SaveRequested {
    pub player: PlayerId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveOutcome {
    Saved,
    /// Le monstre est là, ou le lieu n'est pas sûr.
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
    ids: NetIds,
    stash: Stash,
    players: Vec<PlayerRecord>,
    doors: Vec<(NetId, Lock, bool)>,
    pickups: Vec<(NetId, Pickup, Vec3)>,
    searched: Vec<NetId>,
    enemies: Vec<EnemyRecord>,
    reinforcements: Reinforcements,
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
    phase: Res<MonsterPhase>,
    rng: Res<GameRng>,
    ids: Res<NetIds>,
    stash: Res<Stash>,
    reinforcements: Res<Reinforcements>,
    mut slot: ResMut<SaveSlot>,
    players: Query<(
        &PlayerId,
        &Position,
        &Facing,
        &Health,
        &Inventory,
        &Weapon,
        &Lamp,
        &Vitals,
    )>,
    doors: Query<(&NetId, &Door)>,
    pickups: Query<(&NetId, &Pickup, &Transform)>,
    containers: Query<(&NetId, &Container)>,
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
        let safe = players
            .iter()
            .any(|(id, at, ..)| *id == request.player && level.is_safe(at.0));
        let outcome = if !safe || *phase != MonsterPhase::Dormant {
            SaveOutcome::Forbidden
        } else {
            let mut game = SaveGame {
                format: FORMAT,
                level: level.name.clone(),
                rng: rng.clone(),
                phase: *phase,
                ids: ids.clone(),
                stash: stash.clone(),
                players: players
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
                    .collect(),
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
            };
            // Un ordre fixe : deux sauvegardes du même instant sont identiques.
            game.players.sort_by_key(|p| p.id);
            game.doors.sort_by_key(|d| d.0.0);
            game.pickups.sort_by_key(|p| p.0.0);
            game.searched.sort_by_key(|id| id.0);
            game.enemies.sort_by_key(|e| e.index);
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
    mut doors: Query<(&NetId, &mut Door)>,
    mut containers: Query<(&NetId, &mut Container)>,
    pickups: Query<Entity, With<Pickup>>,
    old_enemies: Query<Entity, With<Enemy>>,
) {
    let game = &pending.0;
    *rng = game.rng.clone();
    *phase = game.phase;
    commands.insert_resource(game.ids.clone());
    commands.insert_resource(game.stash.clone());
    commands.insert_resource(game.reinforcements.clone());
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
    commands.remove_resource::<PendingRestore>();
}
