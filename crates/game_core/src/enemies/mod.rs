//! Ennemis ordinaires : perception, états, déplacement, attaques, blessures.

use avian3d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};
use rand::Rng;
use serde::{Deserialize, Serialize};
use vleue_navigator::NavMesh;

use crate::{
    AppState, NetId,
    combat::{DamageDealt, Died, Health, PlayerHurt},
    data::RonAssetPlugin,
    interaction::{Interacted, Outcome},
    level::{Door, EnemySpot, GameLayer, LevelData, Reinforcements, enemy_id, safe_door},
    monster::{MonsterPhase, MonsterPhaseChanged},
    navigation::{self, Navigation},
    player::{Dodge, Facing, Lamp, Momentum, PlayerId, PlayerSystems, PlayerTuning, Vitals},
    rng::GameRng,
};

pub struct EnemiesPlugin;

impl Plugin for EnemiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<EnemyCatalog>::new("enemies.ron"))
            .add_message::<Noise>()
            .add_message::<EnemyAlerted>()
            .add_message::<EnemyAttacked>()
            .add_message::<EnemyStunned>()
            .add_message::<EnemyRose>()
            .add_message::<DoorStruck>()
            .add_systems(
                FixedUpdate,
                (
                    equip, take_hits, scatter, perceive, decide, advance, reinforce,
                )
                    .chain()
                    .after(PlayerSystems::Act)
                    .before(PlayerSystems::Move)
                    .run_if(resource_exists::<EnemyCatalog>)
                    .run_if(resource_exists::<PlayerTuning>)
                    .run_if(resource_exists::<LevelData>)
                    .run_if(resource_exists::<Navigation>),
            );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EnemyKind {
    /// Noyé : lent, encaisse, se relève parfois.
    Drowned,
    /// Rampant : rapide, fragile, court au plafond, réagit surtout au bruit.
    Crawler,
}

/// Réglages chargés depuis `assets/data/main.enemies.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct EnemyCatalog {
    pub kinds: HashMap<EnemyKind, EnemySpec>,
    /// Secondes de poursuite sans voir ni entendre personne.
    pub forget_seconds: f32,
    pub investigate_seconds: f32,
    /// Temps passé à pousser une porte fermée.
    pub door_seconds: f32,
    /// Part du bruit qui traverse un mur.
    pub muffled: f32,
    pub lamp_sight_bonus: f32,
    /// Distance minimale des joueurs pour un renfort.
    pub reinforcement_distance: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EnemySpec {
    pub health: f32,
    pub radius: f32,
    pub height: f32,
    pub wander_speed: f32,
    pub chase_speed: f32,
    /// Vitesse quand le monstre approche.
    pub flee_speed: f32,
    /// Vitesse une fois les jambes brisées.
    pub crippled_speed: f32,
    pub turn_speed: f32,
    pub sight: f32,
    /// Demi-angle du champ de vision, en degrés.
    pub sight_angle: f32,
    /// Multiplie la portée de chaque bruit.
    pub hearing: f32,
    pub attack: AttackSpec,
    pub stagger: StaggerSpec,
    /// Dégâts aux jambes qui le mettent à ramper. Absent : pas de jambes à viser.
    pub leg_health: Option<f32>,
    pub zones: ZoneSpec,
    pub rise: RiseSpec,
    pub climbs: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AttackSpec {
    /// Distance à laquelle il déclenche, puis portée du coup.
    pub range: f32,
    pub reach: f32,
    pub damage: f32,
    pub windup: f32,
    pub lunge_seconds: f32,
    pub lunge_speed: f32,
    pub recovery: f32,
}

impl AttackSpec {
    pub fn total(&self) -> f32 {
        self.windup + self.lunge_seconds + self.recovery
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct StaggerSpec {
    /// Dégâts cumulés qui l'étourdissent.
    pub threshold: f32,
    pub seconds: f32,
}

/// Hauteurs des zones au-dessus des pieds, puis multiplicateurs de dégâts.
#[derive(Clone, Debug, Deserialize)]
pub struct ZoneSpec {
    pub head_above: f32,
    pub head_damage: f32,
    pub legs_below: f32,
    pub legs_damage: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RiseSpec {
    pub chance: f32,
    pub seconds: f32,
    pub health: f32,
    /// Santé tant qu'il est à terre : de quoi l'achever d'une balle.
    pub downed_health: f32,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[require(Brain, Facing, Route, Climb, Body)]
pub struct Enemy(pub EnemyKind);

/// Indice dans `LevelData::enemies`, pour la sauvegarde.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnIndex(pub usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum EnemyState {
    #[default]
    Idle,
    Investigate {
        to: Vec3,
        left: f32,
    },
    Chase {
        to: Vec3,
        /// Secondes depuis le dernier contact.
        lost: f32,
    },
    Attack {
        elapsed: f32,
        landed: bool,
    },
    Stunned {
        left: f32,
    },
    /// Le monstre arrive : il court se terrer, sans plus penser à personne.
    Flee {
        to: Vec2,
    },
    /// À terre. `rises` a été tiré au sort à la chute.
    Down {
        left: f32,
        rises: bool,
    },
    Dead,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Brain {
    pub state: EnemyState,
    pub target: Option<PlayerId>,
    /// Temps passé à pousser une porte.
    pushing: f32,
}

impl Brain {
    pub fn new(state: EnemyState) -> Self {
        Self { state, ..default() }
    }
}

/// État physique qui survit aux changements d'humeur.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Body {
    pub crippled: bool,
    leg_damage: f32,
    /// Dégâts reçus depuis le dernier étourdissement.
    shaken: f32,
    /// Il ne se relève qu'une fois.
    risen: bool,
}

/// 0 = au sol, 1 = au plafond.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Climb(pub f32);

#[derive(Component, Clone, Debug, Default)]
struct Route {
    points: Vec<Vec2>,
    age: f32,
    to: Vec2,
}

impl Enemy {
    pub fn is_alive(state: &EnemyState) -> bool {
        !matches!(state, EnemyState::Down { .. } | EnemyState::Dead)
    }
}

/// Bruit fait dans le monde. `radius` est sa portée à l'air libre.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Noise {
    pub at: Vec3,
    pub radius: f32,
}

/// Il vient de repérer un joueur.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct EnemyAlerted {
    pub enemy: NetId,
}

/// Début d'une attaque : le son et la pose l'annoncent avant le coup.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct EnemyAttacked {
    pub enemy: NetId,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct EnemyStunned {
    pub enemy: NetId,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct EnemyRose {
    pub enemy: NetId,
}

/// Coup porté contre une porte fermée.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DoorStruck {
    pub at: Vec3,
    pub opened: bool,
}

/// Pose un ennemi du niveau. `equip` lui donne un corps.
pub fn spawn(commands: &mut Commands, index: usize, spot: &EnemySpot, ceiling: f32) -> Entity {
    let mut transform = spot.place.transform();
    let climb = f32::from(u8::from(spot.perched));
    transform.translation.y = climb * ceiling;
    transform.rotation = Quat::IDENTITY;
    commands
        .spawn((
            Enemy(spot.kind),
            SpawnIndex(index),
            enemy_id(index),
            Facing(spot.place.yaw.to_radians()),
            Climb(climb),
            transform,
            DespawnOnExit(AppState::InGame),
        ))
        .id()
}

/// Seuls les joueurs le heurtent ; le maillage de navigation l'écarte déjà des murs.
fn equip(
    mut commands: Commands,
    catalog: Res<EnemyCatalog>,
    enemies: Query<(Entity, &Enemy, &Climb, Option<&Health>), Without<Collider>>,
) {
    for (entity, enemy, climb, health) in &enemies {
        let Some(spec) = catalog.kinds.get(&enemy.0) else {
            error!("ennemi absent du catalogue : {:?}", enemy.0);
            commands.entity(entity).despawn();
            continue;
        };
        commands.entity(entity).insert((
            health.copied().unwrap_or(Health::full(spec.health)),
            RigidBody::Kinematic,
            standing_body(spec, climb.0),
            CollisionLayers::new(GameLayer::Hostile, GameLayer::Player),
            TransformInterpolation,
        ));
    }
}

/// Au plafond, le corps pend sous le point d'accroche.
fn standing_body(spec: &EnemySpec, climb: f32) -> Collider {
    let side = if climb > 0.5 { -1.0 } else { 1.0 };
    let length = spec.height - 2.0 * spec.radius;
    let shape = if length > 0.0 {
        Collider::capsule(spec.radius, length)
    } else {
        Collider::cuboid(spec.radius * 2.0, spec.height, spec.radius * 2.6)
    };
    Collider::compound(vec![(
        Vec3::Y * side * spec.height / 2.0,
        Quat::IDENTITY,
        shape,
    )])
}

fn lying_body() -> Collider {
    Collider::compound(vec![(
        Vec3::Y * 0.2,
        Quat::IDENTITY,
        Collider::cuboid(0.8, 0.4, 1.5),
    )])
}

fn take_hits(
    mut commands: Commands,
    catalog: Res<EnemyCatalog>,
    mut rng: ResMut<GameRng>,
    mut damage: MessageReader<DamageDealt>,
    mut enemies: Query<(
        Entity,
        &NetId,
        &Enemy,
        &Position,
        &mut Health,
        &mut Brain,
        &mut Body,
        &mut Climb,
    )>,
    players: Query<(&PlayerId, &Position), Without<Enemy>>,
    mut died: MessageWriter<Died>,
    mut stunned: MessageWriter<EnemyStunned>,
) {
    for hit in damage.read() {
        let Some((entity, id, enemy, position, mut health, mut brain, mut body, mut climb)) =
            enemies.iter_mut().find(|enemy| *enemy.1 == hit.target)
        else {
            continue;
        };
        let Some(spec) = catalog.kinds.get(&enemy.0) else {
            continue;
        };
        if brain.state == EnemyState::Dead {
            continue;
        }
        let standing = Enemy::is_alive(&brain.state) && !body.crippled && climb.0 < 0.5;
        let height = hit.point.y - position.0.y;
        let mut amount = hit.amount;
        if standing && height > spec.zones.head_above {
            amount *= spec.zones.head_damage;
        } else if standing && height < spec.zones.legs_below {
            amount *= spec.zones.legs_damage;
            body.leg_damage += hit.amount;
        }
        health.current = (health.current - amount).max(0.0);
        body.shaken += hit.amount;
        // Être touché suffit à savoir d'où vient le coup.
        let shooter = players.iter().find(|(player, _)| **player == hit.by);
        brain.target = Some(hit.by);

        if let EnemyState::Down { .. } = brain.state {
            if health.current <= 0.0 {
                brain.state = EnemyState::Dead;
                commands.entity(entity).insert(ColliderDisabled);
                died.write(Died { target: *id });
            }
            continue;
        }
        if health.current <= 0.0 {
            climb.0 = 0.0;
            let rises = !body.risen && !body.crippled && rng.random::<f32>() < spec.rise.chance;
            if spec.rise.chance <= 0.0 {
                brain.state = EnemyState::Dead;
                commands.entity(entity).insert(ColliderDisabled);
                died.write(Died { target: *id });
            } else {
                health.current = spec.rise.downed_health;
                brain.state = EnemyState::Down {
                    left: spec.rise.seconds * rng.random_range(0.7..1.3),
                    rises,
                };
                // On l'enjambe, mais les balles le touchent encore.
                commands.entity(entity).insert((
                    lying_body(),
                    CollisionLayers::new(GameLayer::Hostile, LayerMask::NONE),
                ));
            }
            continue;
        }
        let legs_gone = spec
            .leg_health
            .is_some_and(|limit| body.leg_damage >= limit && !body.crippled);
        if legs_gone {
            body.crippled = true;
            commands.entity(entity).insert(lying_body());
        }
        if body.shaken >= spec.stagger.threshold || legs_gone {
            body.shaken = 0.0;
            climb.0 = 0.0;
            brain.state = EnemyState::Stunned {
                left: spec.stagger.seconds,
            };
            stunned.write(EnemyStunned { enemy: *id });
        } else if !matches!(
            brain.state,
            EnemyState::Attack { .. } | EnemyState::Flee { .. }
        ) && let Some((_, shooter)) = shooter
        {
            brain.state = EnemyState::Chase {
                to: shooter.0,
                lost: 0.0,
            };
        }
    }
}

/// Dès le présage, les ennemis ordinaires fuient vers un trou loin des joueurs.
fn scatter(
    level: Res<LevelData>,
    navigation: Res<Navigation>,
    players: Query<&Position, (With<PlayerId>, Without<Enemy>)>,
    mut changes: MessageReader<MonsterPhaseChanged>,
    mut enemies: Query<(&Position, &mut Brain), With<Enemy>>,
) {
    let warned = changes
        .read()
        .any(|change| !matches!(change.to, MonsterPhase::Dormant | MonsterPhase::Retreat));
    if !warned {
        return;
    }
    for (position, mut brain) in &mut enemies {
        if !Enemy::is_alive(&brain.state) || matches!(brain.state, EnemyState::Flee { .. }) {
            continue;
        }
        let here = position.0.xz();
        // Un trou voisin, sauf s'il faut passer tout près d'un joueur.
        let cost = |burrow: &Vec2| {
            let nearest = players
                .iter()
                .map(|player| player.0.xz().distance(*burrow))
                .fold(f32::MAX, f32::min);
            here.distance(*burrow) + if nearest < 8.0 { 30.0 } else { 0.0 }
        };
        let burrow = level
            .burrows
            .iter()
            .filter(|burrow| navigation::path(&navigation.pusher, here, **burrow).is_some())
            .min_by(|a, b| cost(a).total_cmp(&cost(b)));
        if let Some(to) = burrow {
            brain.state = EnemyState::Flee { to: *to };
            brain.target = None;
        }
    }
}

/// Joueur vu par les ennemis.
struct Prey {
    id: PlayerId,
    center: Vec3,
    /// Portée du bruit de ses pas.
    steps: f32,
    lamp: bool,
}

type PlayerState<'a> = (
    &'a PlayerId,
    &'a Position,
    &'a Momentum,
    &'a Vitals,
    &'a Lamp,
);

/// Les joueurs à l'abri ou à terre n'intéressent plus personne.
fn prey(
    level: &LevelData,
    tuning: &PlayerTuning,
    players: &Query<PlayerState, Without<Enemy>>,
) -> Vec<Prey> {
    let mut found: Vec<Prey> = players
        .iter()
        .filter(|(_, position, _, vitals, _)| !vitals.is_dead() && !level.is_safe(position.0))
        .map(|(id, position, momentum, _, lamp)| Prey {
            id: *id,
            center: position.0,
            steps: tuning.footstep_noise(momentum.0.length()),
            lamp: lamp.0,
        })
        .collect();
    found.sort_by_key(|prey| prey.id);
    found
}

fn clear_line(space: &SpatialQuery, from: Vec3, to: Vec3) -> bool {
    Dir3::new_and_length(to - from).map_or(true, |(direction, length)| {
        space
            .cast_ray(
                from,
                direction,
                length,
                true,
                &SpatialQueryFilter::from_mask(GameLayer::World),
            )
            .is_none()
    })
}

fn perceive(
    level: Res<LevelData>,
    tuning: Res<PlayerTuning>,
    catalog: Res<EnemyCatalog>,
    space: SpatialQuery,
    players: Query<PlayerState, Without<Enemy>>,
    mut tick: Local<u32>,
    mut noises: MessageReader<Noise>,
    mut heard: Local<Vec<Noise>>,
    mut enemies: Query<(
        &NetId,
        &Enemy,
        &Position,
        &Facing,
        &Climb,
        &Body,
        &mut Brain,
    )>,
    mut alerted: MessageWriter<EnemyAlerted>,
) {
    // Chacun regarde dix fois par seconde, à tour de rôle.
    const PERIOD: u32 = 6;
    *tick = tick.wrapping_add(1);
    heard.clear();
    heard.extend(noises.read().copied());
    let prey = prey(&level, &tuning, &players);
    for (id, enemy, position, facing, climb, body, mut brain) in &mut enemies {
        let calm = matches!(
            brain.state,
            EnemyState::Idle | EnemyState::Investigate { .. }
        );
        if !calm && !matches!(brain.state, EnemyState::Chase { .. }) {
            continue;
        }
        let Some(spec) = catalog.kinds.get(&enemy.0) else {
            continue;
        };
        let height = if body.crippled {
            0.4
        } else {
            spec.height * 0.85
        };
        let side = if climb.0 > 0.5 { -1.0 } else { 1.0 };
        let eye = position.0 + Vec3::Y * height * side;
        let loud_enough = |at: Vec3, radius: f32| {
            let distance = at.distance(eye);
            let reach = radius * spec.hearing;
            distance < reach * catalog.muffled
                || distance < reach && clear_line(&space, eye, at + Vec3::Y * 0.2)
        };

        let mut seen = None;
        if tick.wrapping_add(id.0).is_multiple_of(PERIOD) {
            let forward = facing.rotation() * Vec3::NEG_Z;
            seen = prey
                .iter()
                .filter(|prey| {
                    let path = prey.center - eye;
                    let bonus = if prey.lamp {
                        catalog.lamp_sight_bonus
                    } else {
                        1.0
                    };
                    // Une fois en chasse, il ne perd plus sa proie en tournant la tête.
                    let angle = if calm { spec.sight_angle } else { 180.0 };
                    let aligned = path.xz().length() < 1.0
                        || forward.xz().angle_to(path.xz()).abs() < angle.to_radians();
                    path.length() < spec.sight * bonus
                        && aligned
                        && clear_line(&space, eye, prey.center + Vec3::Y * 0.4)
                        || loud_enough(prey.center, prey.steps)
                })
                .min_by(|a, b| {
                    a.center
                        .distance_squared(eye)
                        .total_cmp(&b.center.distance_squared(eye))
                });
        }
        if let Some(prey) = seen {
            if calm {
                alerted.write(EnemyAlerted { enemy: *id });
            }
            brain.target = Some(prey.id);
            brain.state = EnemyState::Chase {
                to: prey.center,
                lost: 0.0,
            };
            continue;
        }
        let nearest = heard
            .iter()
            .filter(|noise| loud_enough(noise.at, noise.radius))
            .min_by(|a, b| {
                a.at.distance_squared(eye)
                    .total_cmp(&b.at.distance_squared(eye))
            });
        if let Some(noise) = nearest {
            match &mut brain.state {
                EnemyState::Chase { to, lost } => {
                    *to = noise.at;
                    *lost = 0.0;
                }
                state => {
                    *state = EnemyState::Investigate {
                        to: noise.at,
                        left: catalog.investigate_seconds,
                    }
                }
            }
        }
    }
}

/// Fait avancer les états et porte les coups.
fn decide(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<LevelData>,
    tuning: Res<PlayerTuning>,
    catalog: Res<EnemyCatalog>,
    space: SpatialQuery,
    players: Query<PlayerState, Without<Enemy>>,
    dodges: Query<(&PlayerId, &Dodge)>,
    mut enemies: Query<(
        Entity,
        &NetId,
        &Enemy,
        &Position,
        &Facing,
        &Climb,
        &mut Brain,
        &mut Body,
        &mut Health,
    )>,
    mut attacks: MessageWriter<EnemyAttacked>,
    mut hurt: MessageWriter<PlayerHurt>,
    mut rose: MessageWriter<EnemyRose>,
    mut died: MessageWriter<Died>,
) {
    let dt = time.delta_secs();
    let prey = prey(&level, &tuning, &players);
    for (entity, id, enemy, position, facing, climb, mut brain, mut body, mut health) in
        &mut enemies
    {
        let Some(spec) = catalog.kinds.get(&enemy.0) else {
            continue;
        };
        let brain = &mut *brain;
        let target = prey.iter().find(|prey| Some(prey.id) == brain.target);
        let chest = position.0 + Vec3::Y * 0.5;
        match &mut brain.state {
            EnemyState::Idle | EnemyState::Dead => {}
            EnemyState::Flee { to } => {
                if position.0.xz().distance(*to) < 0.5 {
                    commands.entity(entity).despawn();
                }
            }
            EnemyState::Investigate { to, left } => {
                if position.0.xz().distance(to.xz()) < 1.0 {
                    *left -= dt;
                }
                // Une fouille sans fin signifie que le bruit est inaccessible.
                *left -= dt * 0.2;
                if *left <= 0.0 {
                    brain.state = EnemyState::Idle;
                }
            }
            EnemyState::Chase { lost, .. } => {
                *lost += dt;
                let close = target.is_some_and(|prey| {
                    prey.center.xz().distance(position.0.xz()) < spec.attack.range
                        && climb.0 < 0.05
                        && clear_line(&space, chest, prey.center)
                });
                if close {
                    brain.state = EnemyState::Attack {
                        elapsed: 0.0,
                        landed: false,
                    };
                    attacks.write(EnemyAttacked { enemy: *id });
                } else if *lost > catalog.forget_seconds {
                    brain.state = EnemyState::Idle;
                    brain.target = None;
                }
            }
            EnemyState::Attack { elapsed, landed } => {
                *elapsed += dt;
                let attack = &spec.attack;
                let striking =
                    *elapsed > attack.windup && *elapsed < attack.windup + attack.lunge_seconds;
                if striking && !*landed {
                    let forward = (facing.rotation() * Vec3::NEG_Z).xz();
                    for prey in &prey {
                        let offset = prey.center.xz() - position.0.xz();
                        let ahead = offset.normalize_or(forward).dot(forward) > 0.4;
                        if offset.length() > attack.reach
                            || !ahead
                            || !clear_line(&space, chest, prey.center)
                        {
                            continue;
                        }
                        *landed = true;
                        let evaded = dodges.iter().any(|(player, dodge)| {
                            *player == prey.id && dodge.is_evading(&tuning.dodge)
                        });
                        if !evaded {
                            hurt.write(PlayerHurt {
                                player: prey.id,
                                by: *id,
                                amount: attack.damage,
                                from: position.0,
                            });
                        }
                        break;
                    }
                }
                if *elapsed > attack.total() {
                    brain.state = match target {
                        Some(prey) => EnemyState::Chase {
                            to: prey.center,
                            lost: 0.0,
                        },
                        None => EnemyState::Idle,
                    };
                }
            }
            EnemyState::Stunned { left } => {
                *left -= dt;
                if *left <= 0.0 {
                    brain.state = match target {
                        Some(prey) => EnemyState::Chase {
                            to: prey.center,
                            lost: 0.0,
                        },
                        None => EnemyState::Idle,
                    };
                }
            }
            EnemyState::Down { left, rises } => {
                *left -= dt;
                if *left > 0.0 {
                    continue;
                }
                if *rises {
                    body.risen = true;
                    body.shaken = 0.0;
                    health.current = spec.rise.health;
                    brain.state = EnemyState::Stunned { left: 1.2 };
                    commands.entity(entity).insert((
                        standing_body(spec, 0.0),
                        CollisionLayers::new(GameLayer::Hostile, GameLayer::Player),
                    ));
                    rose.write(EnemyRose { enemy: *id });
                } else {
                    brain.state = EnemyState::Dead;
                    commands.entity(entity).insert(ColliderDisabled);
                    died.write(Died { target: *id });
                }
            }
        }
    }
}

fn advance(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<LevelData>,
    catalog: Res<EnemyCatalog>,
    navigation: Res<Navigation>,
    mut doors: Query<(&Transform, &mut Door)>,
    mut enemies: Query<(
        Entity,
        &Enemy,
        &Position,
        &mut LinearVelocity,
        &mut Facing,
        &mut Climb,
        &mut Brain,
        &mut Route,
        &Body,
    )>,
    mut struck: MessageWriter<DoorStruck>,
) {
    let dt = time.delta_secs();
    let crowd: Vec<(Entity, Vec2)> = enemies
        .iter()
        .filter(|enemy| Enemy::is_alive(&enemy.6.state))
        .map(|enemy| (enemy.0, enemy.2.0.xz()))
        .collect();
    for (
        entity,
        enemy,
        position,
        mut velocity,
        mut facing,
        mut climb,
        mut brain,
        mut route,
        body,
    ) in &mut enemies
    {
        let Some(spec) = catalog.kinds.get(&enemy.0) else {
            continue;
        };
        let here = position.0.xz();
        let mesh = match enemy.0 {
            EnemyKind::Drowned => &navigation.pusher,
            EnemyKind::Crawler => &navigation.crawler,
        };
        let (goal, speed) = match brain.state {
            EnemyState::Investigate { to, .. } => (Some(to.xz()), spec.wander_speed),
            EnemyState::Chase { to, .. } => (Some(to.xz()), spec.chase_speed),
            EnemyState::Flee { to } => (Some(to), spec.flee_speed),
            _ => (None, 0.0),
        };
        let speed = if body.crippled {
            spec.crippled_speed
        } else {
            speed
        };
        let mut wanted = Vec2::ZERO;
        let mut look = None;
        if let Some(goal) = goal {
            wanted = follow_route(&mut route, mesh, here, goal, dt) * speed;
            look = (wanted.length_squared() > 0.01).then_some(wanted);

            // Une porte fermée sur le chemin : il pousse jusqu'à ce qu'elle cède.
            let ahead = here + wanted.normalize_or_zero() * 0.7;
            let closed = doors.iter_mut().find(|(at, door)| {
                !door.open
                    && at.translation.xz().distance(ahead) < door.width / 2.0
                    && !door.is_barred()
                    && !safe_door(&level, at.translation)
            });
            if let Some((at, mut door)) = closed {
                wanted = Vec2::ZERO;
                let before = brain.pushing;
                brain.pushing += dt;
                // Un coup par seconde, que le joueur entend de l'autre côté.
                let opened = brain.pushing >= catalog.door_seconds;
                if opened {
                    door.push_from(at, position.0);
                    brain.pushing = 0.0;
                }
                if opened || before == 0.0 || before.floor() != brain.pushing.floor() {
                    struck.write(DoorStruck {
                        at: at.translation,
                        opened,
                    });
                }
            } else {
                brain.pushing = 0.0;
            }
        } else {
            route.points.clear();
        }

        if let EnemyState::Attack { elapsed, .. } = brain.state {
            let attack = &spec.attack;
            let forward = (facing.rotation() * Vec3::NEG_Z).xz();
            if elapsed < attack.windup * 0.7 {
                // Il se tourne vers sa proie, puis s'engage : l'esquive devient possible.
                let path = route.to - here;
                look = (path.length_squared() > 0.01).then_some(path);
            } else if (attack.windup..attack.windup + attack.lunge_seconds).contains(&elapsed) {
                wanted = forward * attack.lunge_speed;
            }
        }

        // Ils s'écartent les uns des autres plutôt que de se superposer.
        if wanted != Vec2::ZERO {
            for (_, other) in crowd.iter().filter(|(other, _)| *other != entity) {
                let gap = here - *other;
                let room = spec.radius * 2.6;
                if gap.length() < room {
                    wanted += gap.normalize_or(Vec2::X) * (1.0 - gap.length() / room) * speed;
                }
            }
            let next = here + wanted * dt;
            if navigation::is_free(mesh, here) && !navigation::is_free(mesh, next) {
                wanted = slide(mesh, here, wanted, dt);
            }
        }

        // Le plafond descend aux seuils, et il faut être au sol pour mordre.
        let high = spec.climbs
            && match brain.state {
                EnemyState::Idle => climb.0 > 0.5,
                EnemyState::Chase { to, .. } => {
                    here.distance(to.xz()) > spec.attack.range + 1.5
                        && level.distance_to_opening(here) > 1.7
                }
                _ => false,
            };
        let before = climb.0;
        climb.0 = before.move_towards(f32::from(u8::from(high)), dt / 0.35);
        if (before > 0.5) != (climb.0 > 0.5) {
            commands.entity(entity).insert(standing_body(spec, climb.0));
        }
        let lift = (climb.0 * level.height - position.0.y) / dt;
        velocity.0 = Vec3::new(wanted.x, lift, wanted.y);

        if let Some(look) = look {
            let target = Quat::from_rotation_y(Facing::yaw_of(Vec3::new(look.x, 0.0, look.y)));
            let step = spec.turn_speed.to_radians() * dt;
            let next = facing.rotation().rotate_towards(target, step);
            facing.0 = Facing::yaw_of(next * Vec3::NEG_Z);
        }
    }
}

/// Longe l'obstacle quand le pas direct sortirait du maillage.
fn slide(mesh: &NavMesh, here: Vec2, wanted: Vec2, dt: f32) -> Vec2 {
    [Vec2::new(wanted.x, 0.0), Vec2::new(0.0, wanted.y)]
        .into_iter()
        .filter(|step| step.length_squared() > 1e-4)
        .find(|step| navigation::is_free(mesh, here + *step * dt))
        .unwrap_or(Vec2::ZERO)
}

/// Direction à suivre vers `goal`. Le chemin est recalculé quatre fois par seconde au plus.
fn follow_route(route: &mut Route, mesh: &NavMesh, here: Vec2, goal: Vec2, dt: f32) -> Vec2 {
    route.age += dt;
    let stale = route.to.distance(goal) > 0.3 || route.age > 1.0;
    if route.points.is_empty() && route.age > 0.25 || stale && route.age > 0.25 {
        route.points = navigation::path(mesh, here, goal).unwrap_or_default();
        route.points.reverse();
        route.age = 0.0;
    }
    route.to = goal;
    while route
        .points
        .last()
        .is_some_and(|point| point.distance(here) < 0.12)
    {
        route.points.pop();
    }
    route
        .points
        .last()
        .map_or(Vec2::ZERO, |point| (*point - here).normalize_or_zero())
}

/// Fait entrer les renforts déclenchés par un ramassage, loin et hors de vue de tous.
fn reinforce(
    mut commands: Commands,
    level: Res<LevelData>,
    tuning: Res<PlayerTuning>,
    catalog: Res<EnemyCatalog>,
    space: SpatialQuery,
    players: Query<PlayerState, Without<Enemy>>,
    mut waiting: ResMut<Reinforcements>,
    mut events: MessageReader<Interacted>,
) {
    for event in events.read() {
        let Outcome::Took(stack) = event.outcome else {
            continue;
        };
        for entry in &mut waiting.0 {
            let after = level.enemies.get(entry.index).and_then(|spot| spot.after);
            if after == Some(stack.item) {
                entry.called = true;
            }
        }
    }
    if !waiting.0.iter().any(|entry| entry.called) {
        return;
    }
    let eyes: Vec<Vec3> = players
        .iter()
        .map(|(_, position, ..)| tuning.body.eye(position.0))
        .collect();
    waiting.0.retain(|entry| {
        let Some(spot) = level.enemies.get(entry.index).filter(|_| entry.called) else {
            return true;
        };
        let at = spot.place.transform().translation;
        let hidden = eyes.iter().all(|eye| {
            eye.distance(at) >= catalog.reinforcement_distance
                && [0.3, 1.6, level.height - 0.2]
                    .iter()
                    .all(|height| !clear_line(&space, *eye, at + Vec3::Y * *height))
        });
        if hidden {
            let entity = spawn(&mut commands, entry.index, spot, level.height);
            // Il vient vers le bruit du joueur, sans savoir exactement où il est.
            if let Some(eye) = eyes.first() {
                commands
                    .entity(entity)
                    .insert(Brain::new(EnemyState::Investigate {
                        to: *eye,
                        left: catalog.investigate_seconds * 2.0,
                    }));
            }
        }
        !hidden
    });
}
