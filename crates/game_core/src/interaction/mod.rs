//! Interagir : ramasser, fouiller, ouvrir, déverrouiller, sauvegarder.

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    AppState, NetId,
    combat::Health,
    enemies::{Enemy, Noise},
    inventory::{Inventory, ItemCatalog, ItemKind, Stack, roll_loot},
    level::{Door, GameLayer, Lock},
    player::{Dodge, PlayerId, PlayerIntent, PlayerSystems, PlayerTuning, Vitals},
    rng::GameRng,
    save::SaveRequested,
};

pub struct InteractionPlugin;

impl Plugin for InteractionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetIds>()
            .add_message::<Interacted>()
            .add_systems(
                FixedUpdate,
                (find_focus, interact)
                    .chain()
                    .in_set(PlayerSystems::Act)
                    .run_if(resource_exists::<ItemCatalog>),
            );
    }
}

/// Donne un `NetId` aux objets créés en cours de partie.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetIds(u32);

impl Default for NetIds {
    fn default() -> Self {
        Self(100_000)
    }
}

impl NetIds {
    pub fn allocate(&mut self) -> NetId {
        self.0 += 1;
        NetId(self.0)
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Interactable;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[require(Interactable)]
pub struct Pickup(pub Stack);

/// Meuble à fouiller, contenu tiré au sort à l'ouverture.
#[derive(Component, Clone, Debug)]
#[require(Interactable)]
pub struct Container {
    pub table: String,
    pub opened: bool,
}

impl Container {
    pub const SIZE: Vec3 = Vec3::new(0.7, 1.0, 0.5);
}

#[derive(Component, Clone, Copy, Debug)]
#[require(Interactable)]
pub struct Chest;

impl Chest {
    pub const SIZE: Vec3 = Vec3::new(1.2, 0.7, 0.6);
}

/// Dictaphone : Inès y laisse un rapport, et la partie est sauvegardée.
#[derive(Component, Clone, Copy, Debug)]
#[require(Interactable)]
pub struct Recorder;

impl Recorder {
    pub const SIZE: Vec3 = Vec3::new(0.9, 0.8, 0.55);
}

/// Objet que ce joueur toucherait en appuyant sur « interagir ».
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Focus(pub Option<Entity>);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Took(Stack),
    /// Plus de place : l'objet, ou ce qu'il en reste, n'a pas bougé.
    Full(ItemKind),
    Searched(Option<Stack>),
    DoorOpened,
    DoorClosed,
    Unlocked(ItemKind),
    Locked(ItemKind),
    /// Verrou posé de l'autre côté.
    Bolted,
    Unbolted,
    ChestOpened,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Interacted {
    pub player: PlayerId,
    pub target: NetId,
    pub at: Vec3,
    pub outcome: Outcome,
}

pub fn within_reach(feet: Vec3, at: Vec3, reach: f32) -> bool {
    feet.xz().distance(at.xz()) < reach
}

fn find_focus(
    tuning: Res<PlayerTuning>,
    space: SpatialQuery,
    targets: Query<
        (Entity, &Transform, Option<&Container>, Option<&Door>),
        (With<Interactable>, With<NetId>),
    >,
    mut players: Query<(&PlayerIntent, &Position, &Vitals, &Dodge, &mut Focus)>,
) {
    let filter = SpatialQueryFilter::from_mask(GameLayer::World);
    for (intent, position, vitals, dodge, mut focus) in &mut players {
        let feet = tuning.body.feet(position.0);
        let eye = tuning.body.eye(position.0);
        let sight = intent.aim_direction.xz().normalize_or(Vec2::NEG_Y);
        let mut best: Option<(f32, Entity)> = None;
        if !vitals.is_dead() && !dodge.is_active() {
            for (entity, transform, container, door) in &targets {
                if container.is_some_and(|container| container.opened) {
                    continue;
                }
                let offset = transform.translation - feet;
                let distance = offset.xz().length();
                if distance > tuning.reach || offset.y.abs() > 2.0 {
                    continue;
                }
                // Tout près, l'angle ne veut plus rien dire.
                let facing = offset.xz().normalize_or(sight).dot(sight);
                if facing < 0.35 && distance > 0.6 {
                    continue;
                }
                let height = if door.is_some() { 1.1 } else { 0.12 };
                let path = transform.translation + Vec3::Y * height - eye;
                let blocked = Dir3::new_and_length(path).is_ok_and(|(direction, length)| {
                    let filter = filter.clone().with_excluded_entities([entity]);
                    space
                        .cast_ray(eye, direction, length - 0.05, true, &filter)
                        .is_some()
                });
                let score = distance + (1.0 - facing);
                if !blocked && best.is_none_or(|(lowest, _)| score < lowest) {
                    best = Some((score, entity));
                }
            }
        }
        focus.set_if_neq(Focus(best.map(|(_, entity)| entity)));
    }
}

fn interact(
    mut commands: Commands,
    catalog: Res<ItemCatalog>,
    state: Res<State<AppState>>,
    mut ids: ResMut<NetIds>,
    mut rng: ResMut<GameRng>,
    mut players: Query<
        (
            &PlayerId,
            &PlayerIntent,
            &Focus,
            &Position,
            &mut Inventory,
            &Health,
        ),
        Without<Enemy>,
    >,
    ids_of: Query<(&NetId, &Transform)>,
    mut pickups: Query<&mut Pickup>,
    mut containers: Query<&mut Container>,
    mut doors: Query<&mut Door>,
    chests: Query<(), With<Chest>>,
    recorders: Query<(), With<Recorder>>,
    bodies: Query<&Position, Or<(With<Enemy>, With<PlayerId>)>>,
    mut done: MessageWriter<Interacted>,
    mut noises: MessageWriter<Noise>,
    mut saves: MessageWriter<SaveRequested>,
) {
    let mut ordered: Vec<_> = players.iter_mut().collect();
    ordered.sort_by_key(|player| *player.0);
    let mut taken = Vec::new();
    for (id, intent, focus, position, mut inventory, health) in ordered {
        let Some(target) = focus.0.filter(|t| intent.interact && !taken.contains(t)) else {
            continue;
        };
        let Ok((net_id, transform)) = ids_of.get(target) else {
            continue;
        };
        let at = transform.translation;
        let outcome = if let Ok(mut pickup) = pickups.get_mut(target) {
            let stack = pickup.0;
            if stack.item == ItemKind::Satchel {
                let grown = (inventory.slots.len() + catalog.satchel_slots).min(catalog.max_slots);
                inventory.slots.resize(grown, None);
                commands.entity(target).despawn();
                taken.push(target);
                Outcome::Took(stack)
            } else {
                match inventory.add(stack, &catalog) {
                    None => {
                        commands.entity(target).despawn();
                        taken.push(target);
                        Outcome::Took(stack)
                    }
                    Some(rest) if rest.count < stack.count => {
                        pickup.0 = rest;
                        Outcome::Took(Stack {
                            count: stack.count - rest.count,
                            ..stack
                        })
                    }
                    Some(rest) => Outcome::Full(rest.item),
                }
            }
        } else if let Ok(mut container) = containers.get_mut(target) {
            container.opened = true;
            let found = catalog
                .loot
                .get(&container.table)
                .and_then(|table| roll_loot(table, &inventory, health, &catalog, &mut *rng));
            if let Some(rest) = found.and_then(|stack| inventory.add(stack, &catalog)) {
                // Sac plein : l'objet attend sur le meuble.
                commands.spawn((
                    Pickup(rest),
                    ids.allocate(),
                    Transform::from_translation(at + Vec3::Y * Container::SIZE.y),
                    DespawnOnExit(*state.get()),
                ));
            }
            Outcome::Searched(found)
        } else if let Ok(mut door) = doors.get_mut(target) {
            let blocked = bodies
                .iter()
                .any(|body| body.0.xz().distance(at.xz()) < 0.55);
            match door.lock {
                _ if door.open && blocked => continue,
                Lock::Free if door.open => {
                    door.open = false;
                    Outcome::DoorClosed
                }
                Lock::Free => {
                    door.push_from(transform, position.0);
                    noises.write(Noise { at, radius: 5.0 });
                    Outcome::DoorOpened
                }
                Lock::Key(key) if inventory.count(key) > 0 => {
                    door.lock = Lock::Free;
                    // Une clé qui ne sert plus libère son emplacement.
                    let still_needed = doors.iter().any(|other| other.lock == Lock::Key(key));
                    if !still_needed {
                        inventory.take(key, 1);
                    }
                    Outcome::Unlocked(key)
                }
                Lock::Key(key) => Outcome::Locked(key),
                Lock::BoltedFrom(side) => {
                    let normal = (transform.rotation * Vec3::Z).xz();
                    let here = (position.0.xz() - at.xz()).dot(normal);
                    let there = (side - at.xz()).dot(normal);
                    if here * there > 0.0 {
                        door.lock = Lock::Free;
                        Outcome::Unbolted
                    } else {
                        Outcome::Bolted
                    }
                }
            }
        } else if chests.contains(target) {
            Outcome::ChestOpened
        } else {
            if recorders.contains(target) {
                saves.write(SaveRequested { player: *id });
            }
            continue;
        };
        done.write(Interacted {
            player: *id,
            target: *net_id,
            at,
            outcome,
        });
    }
}
