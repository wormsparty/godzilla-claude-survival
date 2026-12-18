//! Joueurs et intentions. La simulation ne lit que `PlayerIntent`, jamais les périphériques.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_tnua::{builtins::TnuaBuiltinWalkConfig, prelude::*};
use bevy_tnua_avian3d::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    combat::{Aim, Arsenal, Weapon, WeaponCatalog},
    data::RonAssetPlugin,
    level::GameLayer,
};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            RonAssetPlugin::<PlayerTuning>::new("player.ron"),
            TnuaControllerPlugin::<Locomotion>::new(FixedUpdate),
            TnuaAvian3dPlugin::new(FixedUpdate),
        ))
        .add_message::<PlayerDodged>()
        .configure_sets(
            FixedUpdate,
            (
                PlayerSystems::Prepare,
                PlayerSystems::Act,
                PlayerSystems::Move,
            )
                .chain()
                .run_if(resource_exists::<PlayerTuning>),
        )
        .configure_sets(
            FixedUpdate,
            PlayerSystems::Move.in_set(TnuaUserControlsSystems),
        )
        .add_systems(
            FixedUpdate,
            (
                equip_players
                    .run_if(resource_exists::<WeaponCatalog>)
                    .in_set(PlayerSystems::Prepare),
                dodge.in_set(PlayerSystems::Act),
                (steer, turn).chain().in_set(PlayerSystems::Move),
            ),
        )
        .add_systems(FixedLast, consume_requests);
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerSystems {
    Prepare,
    /// Esquive, visée, tir, rechargement.
    Act,
    Move,
}

/// Réglages chargés depuis `assets/data/main.player.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct PlayerTuning {
    pub body: BodyTuning,
    pub movement: MovementTuning,
    pub dodge: DodgeTuning,
    pub raise_seconds: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BodyTuning {
    pub radius: f32,
    pub height: f32,
    pub step_height: f32,
    pub eye_height: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MovementTuning {
    pub walk_speed: f32,
    pub sprint_speed: f32,
    pub aim_speed: f32,
    pub reload_speed: f32,
    pub acceleration: f32,
    pub braking: f32,
    pub turn_speed: f32,
    pub aim_turn_speed: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DodgeTuning {
    pub speed: f32,
    pub seconds: f32,
    pub recovery_seconds: f32,
    pub recovery_speed: f32,
    pub cooldown_seconds: f32,
}

impl DodgeTuning {
    pub fn total_seconds(&self) -> f32 {
        self.seconds + self.recovery_seconds
    }
}

impl BodyTuning {
    /// Hauteur du centre du corps au-dessus du sol.
    pub fn center_height(&self) -> f32 {
        (self.height + self.step_height) / 2.0
    }

    fn capsule(&self) -> Collider {
        let length = self.height - self.step_height - 2.0 * self.radius;
        Collider::capsule(self.radius, length.max(0.0))
    }

    pub fn feet(&self, center: Vec3) -> Vec3 {
        center - Vec3::Y * self.center_height()
    }

    /// Origine des tirs. Le client vise depuis ce même point.
    pub fn eye(&self, center: Vec3) -> Vec3 {
        self.feet(center) + Vec3::Y * self.eye_height
    }
}

/// Identifiant stable d'un joueur. Aucun système ne doit supposer qu'il n'y en a qu'un.
///
/// Apparition d'un joueur : poser `PlayerId` et un `Transform` au centre du corps, la simulation
/// ajoute le reste.
#[derive(
    Component, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[require(PlayerIntent, Facing, Dodge, Momentum, Aim, Transform)]
pub struct PlayerId(pub u8);

/// Ce que le joueur veut faire pendant ce pas de simulation.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerIntent {
    /// Déplacement voulu dans le plan horizontal du monde (x, z), longueur 0 à 1.
    pub movement: Vec2,
    /// Direction de visée dans le monde, depuis `BodyTuning::eye`.
    pub aim_direction: Vec3,
    pub aiming: bool,
    pub sprinting: bool,
    /// Demandes ponctuelles : elles restent vraies jusqu'au prochain pas, qui les consomme.
    pub fire: bool,
    pub reload: bool,
    pub dodge: bool,
}

impl Default for PlayerIntent {
    fn default() -> Self {
        Self {
            movement: Vec2::ZERO,
            aim_direction: Vec3::NEG_Z,
            aiming: false,
            sprinting: false,
            fire: false,
            reload: false,
            dodge: false,
        }
    }
}

impl PlayerIntent {
    fn direction(&self) -> Vec3 {
        // Une intention reçue du réseau pourrait dépasser la longueur permise.
        let flat = self.movement.clamp_length_max(1.0);
        Vec3::new(flat.x, 0.0, flat.y)
    }
}

/// Orientation du corps autour de la verticale, en radians. 0 = -Z.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Facing(pub f32);

impl Facing {
    pub fn yaw_of(direction: Vec3) -> f32 {
        f32::atan2(-direction.x, -direction.z)
    }

    pub fn rotation(self) -> Quat {
        Quat::from_rotation_y(self.0)
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dodge {
    /// Direction et temps écoulé de l'esquive en cours.
    pub current: Option<(Vec3, f32)>,
    cooldown: f32,
}

impl Dodge {
    pub fn is_active(&self) -> bool {
        self.current.is_some()
    }
}

/// Vitesse horizontale demandée au contrôleur physique.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Momentum(pub Vec3);

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PlayerDodged {
    pub player: PlayerId,
    pub direction: Vec3,
}

/// Tnua ne gère que l'appui au sol et la marche : l'esquive est une vitesse imposée.
#[derive(TnuaScheme)]
#[scheme(basis = TnuaBuiltinWalk)]
pub enum Locomotion {}

fn equip_players(
    mut commands: Commands,
    tuning: Res<PlayerTuning>,
    weapons: Res<WeaponCatalog>,
    mut configs: ResMut<Assets<LocomotionConfig>>,
    players: Query<(Entity, &PlayerId), Without<Collider>>,
) {
    for (entity, id) in &players {
        let body = &tuning.body;
        let config = configs.add(LocomotionConfig {
            basis: TnuaBuiltinWalkConfig {
                // `desired_motion` est déjà une vitesse.
                speed: 1.0,
                float_height: body.center_height(),
                cling_distance: body.step_height,
                // `Momentum` règle l'accélération ressentie, Tnua doit seulement la suivre.
                acceleration: 120.0,
                air_acceleration: 10.0,
                max_slope: 46f32.to_radians(),
                ..default()
            },
        });
        let kit = &weapons.starting_kit;
        let mut entity = commands.entity(entity);
        entity.insert((
            RigidBody::Dynamic,
            body.capsule(),
            LockedAxes::ROTATION_LOCKED,
            Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
            TransformInterpolation,
            CollisionLayers::new(GameLayer::Player, LayerMask::ALL),
            TnuaController::<Locomotion>::default(),
            TnuaConfig::<Locomotion>(config),
            TnuaAvian3dSensorShape(Collider::cylinder(body.radius * 0.9, 0.0)),
        ));
        match weapons.weapons.get(&kit.weapon) {
            Some(spec) => {
                entity.insert((
                    Weapon::loaded(kit.weapon, spec),
                    Arsenal {
                        reserve: kit.reserve,
                    },
                ));
            }
            None => error!("joueur {} : arme de départ absente du catalogue", id.0),
        }
    }
}

fn dodge(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    mut players: Query<(&PlayerId, &PlayerIntent, &Facing, &mut Dodge, &mut Weapon)>,
    mut dodged: MessageWriter<PlayerDodged>,
) {
    for (id, intent, facing, mut dodge, mut weapon) in &mut players {
        dodge.cooldown = (dodge.cooldown - time.delta_secs()).max(0.0);
        if let Some((direction, elapsed)) = dodge.current {
            let elapsed = elapsed + time.delta_secs();
            dodge.current =
                (elapsed < tuning.dodge.total_seconds()).then_some((direction, elapsed));
            if dodge.current.is_none() {
                dodge.cooldown = tuning.dodge.cooldown_seconds;
            }
        } else if intent.dodge && dodge.cooldown <= 0.0 {
            // Sans direction, Inès recule.
            let direction = intent
                .direction()
                .try_normalize()
                .unwrap_or(facing.rotation() * Vec3::Z);
            dodge.current = Some((direction, 0.0));
            weapon.cancel_reload();
            dodged.write(PlayerDodged {
                player: *id,
                direction,
            });
        }
    }
}

fn steer(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    mut players: Query<(
        &PlayerIntent,
        &Dodge,
        &Weapon,
        &mut Momentum,
        &mut TnuaController<Locomotion>,
    )>,
) {
    let movement = &tuning.movement;
    for (intent, dodge, weapon, mut momentum, mut controller) in &mut players {
        if let Some((direction, elapsed)) = dodge.current {
            let speed = if elapsed < tuning.dodge.seconds {
                tuning.dodge.speed
            } else {
                tuning.dodge.recovery_speed
            };
            momentum.0 = direction * speed;
        } else {
            let top_speed = if intent.aiming {
                movement.aim_speed
            } else if weapon.is_reloading() {
                movement.reload_speed
            } else if intent.sprinting {
                movement.sprint_speed
            } else {
                movement.walk_speed
            };
            let wanted = intent.direction() * top_speed;
            let rate = if wanted.length_squared() >= momentum.0.length_squared() {
                movement.acceleration
            } else {
                movement.braking
            };
            momentum.0 = momentum.0.move_towards(wanted, rate * time.delta_secs());
        }
        controller.basis = TnuaBuiltinWalk {
            desired_motion: momentum.0,
            desired_forward: None,
        };
    }
}

fn turn(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    mut players: Query<(&PlayerIntent, &Dodge, &mut Facing)>,
) {
    for (intent, dodge, mut facing) in &mut players {
        let (direction, speed) = if let Some((direction, _)) = dodge.current {
            (direction, tuning.movement.aim_turn_speed)
        } else if intent.aiming {
            (intent.aim_direction, tuning.movement.aim_turn_speed)
        } else {
            (intent.direction(), tuning.movement.turn_speed)
        };
        if direction.xz().length_squared() < 1e-4 {
            continue;
        }
        let target = Quat::from_rotation_y(Facing::yaw_of(direction));
        let step = speed.to_radians() * time.delta_secs();
        let next = facing.rotation().rotate_towards(target, step);
        facing.0 = Facing::yaw_of(next * Vec3::NEG_Z);
    }
}

/// Une demande ponctuelle ne vaut que pour un pas de simulation.
fn consume_requests(mut players: Query<&mut PlayerIntent>) {
    for mut intent in &mut players {
        if intent.fire || intent.reload || intent.dodge {
            intent.fire = false;
            intent.reload = false;
            intent.dodge = false;
        }
    }
}
