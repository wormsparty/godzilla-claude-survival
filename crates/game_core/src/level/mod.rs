//! Niveaux décrits par des données : murs, portes, meubles, objets, ennemis, salles sûres.

pub mod blocks;

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub use blocks::{Block, BlockBroken, BlockKind, BlockSpec};

use crate::{
    AppState, NetId,
    data::RonAssetPlugin,
    director::{Director, Zone},
    enemies::{self, EnemyKind},
    interaction::{Container, Interactable, NetIds, Pickup},
    inventory::{ItemKind, Stack},
    monster::{Encounter, EncounterSpec, MonsterPhase},
    navigation::{self, Navigation},
    player::{PlayerId, Vitals},
};

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<LevelData>::new("level.ron"))
            .add_message::<LevelCompleted>()
            .add_message::<BlockBroken>()
            .add_systems(
                OnEnter(AppState::InGame),
                populate
                    .in_set(LevelSystems::Populate)
                    .run_if(resource_exists::<LevelData>),
            )
            .add_systems(
                FixedUpdate,
                (
                    close_safe_doors,
                    sync_doors,
                    navigation::rebuild,
                    reach_exit,
                )
                    .chain()
                    .in_set(LevelSystems::Doors)
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<LevelData>),
            );
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LevelSystems {
    /// À l'entrée en jeu. La restauration d'une sauvegarde passe après.
    Populate,
    Doors,
}

/// Couches de collision. Un collider sans couche déclarée appartient au décor.
#[derive(PhysicsLayer, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameLayer {
    #[default]
    World,
    Player,
    /// Ennemis et cibles.
    Hostile,
    /// Limites invisibles d'un lieu en plein air : elles arrêtent les corps, pas les balles.
    Bounds,
}

const WALL_THICKNESS: f32 = 0.2;
const DOOR_HEIGHT: f32 = 2.15;
const WINDOW_SILL: f32 = 1.0;
/// Les fenêtres sont vitrées : invisibles ici, mais solides.
const WINDOW_TOP: f32 = 2.3;
/// Secondes avant que la porte d'une salle sûre se referme seule.
const SAFE_DOOR_DELAY: f32 = 2.5;

/// Rectangle au sol (x, z).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Area(pub Vec2, pub Vec2);

impl Area {
    pub fn contains(&self, at: Vec2) -> bool {
        at.cmpge(self.0).all() && at.cmple(self.1).all()
    }

    pub fn shrink(&self, margin: f32) -> Self {
        Self(self.0 + margin, self.1 - margin)
    }

    pub fn corners(&self) -> [Vec2; 4] {
        let (a, b) = (self.0, self.1);
        [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)]
    }

    pub fn center(&self) -> Vec2 {
        (self.0 + self.1) / 2.0
    }
}

/// Position au sol et orientation en degrés. 0 = face à -Z.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Placement {
    pub at: Vec2,
    #[serde(default)]
    pub yaw: f32,
}

impl Placement {
    pub fn transform(&self) -> Transform {
        Transform::from_xyz(self.at.x, 0.0, self.at.y)
            .with_rotation(Quat::from_rotation_y(self.yaw.to_radians()))
    }
}

/// Fichier `assets/levels/*.level.ron`. Coordonnées au sol en mètres (x, z).
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct LevelData {
    pub name: String,
    /// Niveau suivant. Absent : la sortie termine la partie.
    #[serde(default)]
    pub next: Option<String>,
    /// Faux en plein air : ni plafond, ni étage au-dessus de la rue.
    #[serde(default = "yes")]
    pub roof: bool,
    pub bounds: Area,
    pub height: f32,
    pub start: Placement,
    pub exit: Area,
    pub safe_rooms: Vec<Area>,
    /// La partie s'enregistre au premier passage dans chacune de ces zones.
    #[serde(default)]
    pub checkpoints: Vec<Area>,
    /// Segments alignés sur un axe, percés par les ouvertures posées dessus.
    pub walls: Vec<(Vec2, Vec2)>,
    pub doors: Vec<DoorSpec>,
    /// Ouvertures sans porte : centre, largeur.
    pub passages: Vec<(Vec2, f32)>,
    pub windows: Vec<(Vec2, f32)>,
    pub props: Vec<PropSpec>,
    /// Grands volumes : immeubles, véhicules, abris.
    #[serde(default)]
    pub blocks: Vec<BlockSpec>,
    pub lamps: Vec<LampSpec>,
    pub items: Vec<ItemSpot>,
    pub containers: Vec<ContainerSpec>,
    pub enemies: Vec<EnemySpot>,
    /// Trous où les ennemis ordinaires se cachent quand le monstre approche.
    #[serde(default)]
    pub burrows: Vec<Vec2>,
    /// Apparition scriptée du monstre.
    #[serde(default)]
    pub encounter: Option<EncounterSpec>,
    /// Ce que le directeur peut y faire.
    #[serde(default)]
    pub director: Option<Zone>,
    /// En plein air, la mer reprend au-delà de ce point, au sud. Elle borde toujours le nord.
    #[serde(default)]
    pub south_shore: Option<f32>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize)]
pub struct DoorSpec {
    pub at: Vec2,
    #[serde(default = "door_width")]
    pub width: f32,
    #[serde(default)]
    pub lock: Lock,
}

fn door_width() -> f32 {
    1.2
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Lock {
    #[default]
    Free,
    Key(ItemKind),
    /// Verrou qui ne s'ouvre que depuis le côté où se trouve ce point.
    BoltedFrom(Vec2),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum PropKind {
    Bed,
    Table,
    Shelf,
    Locker,
    Counter,
    Gurney,
    Rubble,
    Chair,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PropSpec {
    pub kind: PropKind,
    pub at: Vec2,
    pub size: Vec3,
    #[serde(default)]
    pub yaw: f32,
}

/// Présentation seulement : la simulation ignore la lumière du décor.
#[derive(Clone, Debug, Deserialize)]
pub struct LampSpec {
    pub at: Vec2,
    pub power: f32,
    #[serde(default)]
    pub shadows: bool,
    #[serde(default)]
    pub flicker: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ItemSpot {
    pub stack: Stack,
    /// Hauteur comprise (y).
    pub at: Vec3,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ContainerSpec {
    pub place: Placement,
    pub table: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EnemySpot {
    pub kind: EnemyKind,
    pub place: Placement,
    /// Accroché au plafond (Rampant).
    #[serde(default)]
    pub perched: bool,
    /// N'arrive qu'une fois cet objet ramassé, et hors de vue.
    #[serde(default)]
    pub after: Option<ItemKind>,
}

/// Volume solide du décor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub center: Vec3,
    pub size: Vec3,
    pub yaw: f32,
}

impl LevelData {
    /// Pans de murs, une fois les ouvertures percées.
    pub fn wall_shapes(&self) -> Vec<Shape> {
        let mut shapes = Vec::new();
        for (from, to) in &self.walls {
            let length = from.distance(*to);
            let along = (*to - *from) / length;
            let across = along.perp();
            // (position le long du mur, largeur, bas et haut du vide)
            let mut holes: Vec<(f32, f32, f32, f32)> = self
                .doors
                .iter()
                .map(|door| (door.at, door.width, 0.0, DOOR_HEIGHT))
                .chain(
                    self.passages
                        .iter()
                        .map(|(at, width)| (*at, *width, 0.0, DOOR_HEIGHT + 0.25)),
                )
                .chain(
                    self.windows
                        .iter()
                        .map(|(at, width)| (*at, *width, WINDOW_SILL, WINDOW_TOP)),
                )
                .filter(|(at, ..)| {
                    let offset = *at - *from;
                    offset.dot(across).abs() < 0.05 && (0.0..=length).contains(&offset.dot(along))
                })
                .map(|(at, width, low, high)| ((at - *from).dot(along), width, low, high))
                .collect();
            holes.sort_by(|a, b| a.0.total_cmp(&b.0));

            let mut piece = |start: f32, end: f32, low: f32, high: f32| {
                if end - start < 0.01 || high - low < 0.01 {
                    return;
                }
                let middle = *from + along * (start + end) / 2.0;
                let flat = along.abs() * (end - start) + across.abs() * WALL_THICKNESS;
                shapes.push(Shape {
                    center: Vec3::new(middle.x, (low + high) / 2.0, middle.y),
                    size: Vec3::new(flat.x, high - low, flat.y),
                    yaw: 0.0,
                });
            };
            // Les murs débordent d'une demi-épaisseur pour fermer les angles.
            let mut cursor = -WALL_THICKNESS / 2.0;
            for (at, width, low, high) in holes {
                let (start, end) = (at - width / 2.0, at + width / 2.0);
                piece(cursor, start, 0.0, self.height);
                piece(start, end, 0.0, low);
                piece(start, end, high, self.height);
                cursor = end;
            }
            piece(cursor, length + WALL_THICKNESS / 2.0, 0.0, self.height);
        }
        shapes
    }

    pub fn prop_shapes(&self) -> impl Iterator<Item = Shape> + '_ {
        self.props.iter().map(|prop| Shape {
            center: Vec3::new(prop.at.x, prop.size.y / 2.0, prop.at.y),
            size: prop.size,
            yaw: prop.yaw.to_radians(),
        })
    }

    /// Tout ce qui gêne le passage, portes exceptées.
    pub fn shapes(&self) -> Vec<Shape> {
        let furniture = self
            .containers
            .iter()
            .map(|c| (&c.place, Container::SIZE))
            .map(|(place, size)| Shape {
                center: Vec3::new(place.at.x, size.y / 2.0, place.at.y),
                size,
                yaw: place.yaw.to_radians(),
            });
        let mut shapes = self.wall_shapes();
        shapes.extend(self.prop_shapes());
        shapes.extend(self.blocks.iter().map(BlockSpec::shape));
        shapes.extend(furniture);
        shapes
    }

    pub fn is_safe(&self, at: Vec3) -> bool {
        self.safe_rooms.iter().any(|room| room.contains(at.xz()))
    }

    /// Distance au seuil le plus proche, où le plafond descend.
    pub fn distance_to_opening(&self, at: Vec2) -> f32 {
        self.doors
            .iter()
            .map(|door| door.at)
            .chain(self.passages.iter().map(|(at, _)| *at))
            .map(|opening| opening.distance(at))
            .fold(f32::MAX, f32::min)
    }

    /// Orientation de la porte posée sur ce point : 0 si son mur suit X, un quart de tour sinon.
    pub fn wall_yaw(&self, at: Vec2) -> f32 {
        let along_x = self.walls.iter().any(|(a, b)| {
            (a.y - b.y).abs() < 0.01
                && (a.y - at.y).abs() < 0.05
                && (a.x.min(b.x)..=a.x.max(b.x)).contains(&at.x)
        });
        if along_x { 0.0 } else { FRAC_PI_2 }
    }
}

/// Vrai si cette porte donne sur une salle sûre : aucun ennemi ne la franchit.
pub fn safe_door(level: &LevelData, at: Vec3) -> bool {
    level
        .safe_rooms
        .iter()
        .any(|room| room.shrink(-0.3).contains(at.xz()) && !room.shrink(0.3).contains(at.xz()))
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[require(Interactable)]
pub struct Door {
    pub open: bool,
    pub lock: Lock,
    pub width: f32,
    /// Côté vers lequel le battant s'écarte : 1 ou -1 sur l'axe local Z.
    pub swing: f32,
    /// Secondes depuis l'ouverture.
    pub idle: f32,
}

impl Door {
    pub fn is_barred(&self) -> bool {
        self.lock != Lock::Free
    }

    /// Le battant s'écarte de celui qui pousse.
    pub fn push_from(&mut self, door: &Transform, from: Vec3) {
        let local = door.rotation.inverse() * (from - door.translation);
        self.swing = if local.z > 0.0 { -1.0 } else { 1.0 };
        self.open = true;
        self.idle = 0.0;
    }
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct LevelCompleted;

/// Ennemis qui n'arriveront qu'après un ramassage (indices dans `LevelData::enemies`).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reinforcements(pub Vec<Reinforcement>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reinforcement {
    pub index: usize,
    /// L'objet a été ramassé : il entrera dès qu'il sera hors de vue.
    pub called: bool,
}

/// Identifiants stables : ils dépendent seulement de l'ordre dans le fichier du niveau.
pub fn level_id(category: u32, index: usize) -> NetId {
    NetId(category * 1000 + index as u32)
}

const DOORS: u32 = 1;
const ITEMS: u32 = 2;
const CONTAINERS: u32 = 3;
const BLOCKS: u32 = 5;
const ENEMIES: u32 = 6;

pub fn enemy_id(index: usize) -> NetId {
    level_id(ENEMIES, index)
}

fn populate(mut commands: Commands, level: Res<LevelData>) {
    let solid = |commands: &mut Commands, shape: Shape| {
        commands.spawn((
            RigidBody::Static,
            Collider::cuboid(shape.size.x, shape.size.y, shape.size.z),
            Transform::from_translation(shape.center)
                .with_rotation(Quat::from_rotation_y(shape.yaw)),
            DespawnOnExit(AppState::InGame),
        ));
    };
    for shape in level.wall_shapes().into_iter().chain(level.prop_shapes()) {
        solid(&mut commands, shape);
    }
    let (middle, extent) = (level.bounds.center(), level.bounds.1 - level.bounds.0);
    let slabs: &[f32] = if level.roof {
        &[-0.5, level.height + 0.5]
    } else {
        &[-0.5]
    };
    for y in slabs.iter().copied() {
        solid(
            &mut commands,
            Shape {
                center: Vec3::new(middle.x, y, middle.y),
                size: Vec3::new(extent.x + 1.0, 1.0, extent.y + 1.0),
                yaw: 0.0,
            },
        );
    }
    for (at, width) in &level.windows {
        let turn = level.wall_yaw(*at);
        solid(
            &mut commands,
            Shape {
                center: Vec3::new(at.x, (WINDOW_SILL + WINDOW_TOP) / 2.0, at.y),
                size: Vec3::new(*width, WINDOW_TOP - WINDOW_SILL, 0.04),
                yaw: turn,
            },
        );
    }

    if !level.roof {
        const TALL: f32 = 6.0;
        for (side, size) in [
            (Vec2::X, Vec3::new(1.0, TALL, extent.y)),
            (Vec2::Y, Vec3::new(extent.x, TALL, 1.0)),
        ] {
            for sign in [-1.0, 1.0] {
                let at = middle + side * sign * (extent / 2.0 + 0.5);
                commands.spawn((
                    RigidBody::Static,
                    Collider::cuboid(size.x, size.y, size.z),
                    CollisionLayers::new(GameLayer::Bounds, LayerMask::ALL),
                    Transform::from_xyz(at.x, TALL / 2.0, at.y),
                    DespawnOnExit(AppState::InGame),
                ));
            }
        }
    }
    for (index, spec) in level.blocks.iter().enumerate() {
        blocks::spawn(&mut commands, level_id(BLOCKS, index), spec);
    }

    let mut doors = Vec::new();
    for (index, spec) in level.doors.iter().enumerate() {
        let door = Door {
            open: false,
            lock: spec.lock,
            width: spec.width,
            swing: 1.0,
            idle: 0.0,
        };
        let transform = Transform::from_xyz(spec.at.x, 0.0, spec.at.y)
            .with_rotation(Quat::from_rotation_y(level.wall_yaw(spec.at)));
        doors.push((transform, door));
        commands.spawn((
            door,
            level_id(DOORS, index),
            transform,
            RigidBody::Static,
            Collider::compound(vec![(
                Vec3::Y * DOOR_HEIGHT / 2.0,
                Quat::IDENTITY,
                Collider::cuboid(spec.width, DOOR_HEIGHT, 0.1),
            )]),
            DespawnOnExit(AppState::InGame),
        ));
    }
    for (index, spot) in level.items.iter().enumerate() {
        commands.spawn((
            Pickup(spot.stack),
            level_id(ITEMS, index),
            Transform::from_translation(spot.at),
            DespawnOnExit(AppState::InGame),
        ));
    }
    let furniture = |place: &Placement, size: Vec3| {
        (
            place.transform(),
            RigidBody::Static,
            Collider::compound(vec![(
                Vec3::Y * size.y / 2.0,
                Quat::IDENTITY,
                Collider::cuboid(size.x, size.y, size.z),
            )]),
            DespawnOnExit(AppState::InGame),
        )
    };
    for (index, spec) in level.containers.iter().enumerate() {
        commands.spawn((
            Container {
                table: spec.table.clone(),
                opened: false,
            },
            level_id(CONTAINERS, index),
            furniture(&spec.place, Container::SIZE),
        ));
    }
    let mut waiting = Vec::new();
    for (index, spot) in level.enemies.iter().enumerate() {
        if spot.after.is_some() {
            waiting.push(Reinforcement {
                index,
                called: false,
            });
        } else {
            enemies::spawn(&mut commands, index, spot, level.height);
        }
    }
    commands.insert_resource(Reinforcements(waiting));
    commands.insert_resource(Navigation::new(&level, doors.iter().map(|(t, d)| (t, d))));
    commands.insert_resource(NetIds::default());
}

/// Une salle sûre se referme seule : elle ne doit pas rester ouverte par oubli.
fn close_safe_doors(
    time: Res<Time>,
    level: Res<LevelData>,
    players: Query<&Transform, With<PlayerId>>,
    mut doors: Query<(&Transform, &mut Door)>,
) {
    for (transform, mut door) in &mut doors {
        if !door.open || !safe_door(&level, transform.translation) {
            continue;
        }
        let busy = players
            .iter()
            .any(|p| p.translation.xz().distance(transform.translation.xz()) < 1.5);
        let idle = if busy {
            0.0
        } else {
            door.idle + time.delta_secs()
        };
        // Ne pas signaler un changement à chaque pas : la navigation serait refaite.
        door.bypass_change_detection().idle = idle;
        if idle > SAFE_DOOR_DELAY {
            door.open = false;
        }
    }
}

/// Une porte ouverte ne gêne plus personne : seul son battant reste affiché, sur le côté.
fn sync_doors(mut commands: Commands, doors: Query<(Entity, &Door), Changed<Door>>) {
    for (entity, door) in &doors {
        if door.open {
            commands.entity(entity).insert(ColliderDisabled);
        } else {
            commands.entity(entity).remove::<ColliderDisabled>();
        }
    }
}

/// La sortie n'ouvre qu'une fois passées les apparitions obligatoires, et le calme revenu.
fn reach_exit(
    level: Res<LevelData>,
    encounter: Res<Encounter>,
    director: Res<Director>,
    phase: Res<MonsterPhase>,
    players: Query<(&Transform, &Vitals), With<PlayerId>>,
    mut done: MessageWriter<LevelCompleted>,
) {
    let scripted = level.encounter.is_some() && !encounter.is_over();
    let owed = level.director.as_ref().is_some_and(|z| director.owes(z));
    let present = *phase != MonsterPhase::Dormant && !encounter.is_hoax();
    if scripted || owed || present {
        return;
    }
    let mut alive = players.iter().filter(|(_, v)| !v.is_dead()).peekable();
    if alive.peek().is_some() && alive.all(|(t, _)| level.exit.contains(t.translation.xz())) {
        done.write(LevelCompleted);
    }
}
