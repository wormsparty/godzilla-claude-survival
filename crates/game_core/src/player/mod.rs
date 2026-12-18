//! Joueurs et intentions. La simulation ne lit que `PlayerIntent`, jamais les périphériques.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_tnua::{builtins::TnuaBuiltinWalkConfig, prelude::*};
use bevy_tnua_avian3d::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    combat::{Aim, Health, Melee, PlayerHurt, Weapon, WeaponCatalog},
    data::RonAssetPlugin,
    interaction::Focus,
    inventory::{Inventory, ItemCatalog, ItemKind, ItemUsed},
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
        .add_message::<PlayerDied>()
        .add_message::<RequestPause>()
        .add_systems(PreUpdate, apply_pause)
        .add_systems(OnExit(AppState::InGame), resume)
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
                    .run_if(resource_exists::<ItemCatalog>)
                    .in_set(PlayerSystems::Prepare),
                (suffer, silence_the_dead, dodge, treat, switch_lamp)
                    .chain()
                    .run_if(resource_exists::<ItemCatalog>)
                    .run_if(resource_exists::<WeaponCatalog>)
                    .in_set(PlayerSystems::Act),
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
    pub vitals: VitalsTuning,
    /// Distance pour interagir.
    pub reach: f32,
    pub noise: NoiseTuning,
}

impl PlayerTuning {
    /// Portée du bruit des pas à cette vitesse.
    pub fn footstep_noise(&self, speed: f32) -> f32 {
        let (movement, noise) = (&self.movement, &self.noise);
        if speed < 0.2 {
            0.0
        } else if speed <= movement.aim_speed + 0.1 {
            noise.creeping
        } else if speed <= movement.walk_speed + 0.1 {
            noise.walking
        } else {
            noise.running
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct VitalsTuning {
    pub health: f32,
    /// Parts de santé sous lesquelles Inès est blessée, puis en état critique.
    pub hurt_below: f32,
    pub critical_below: f32,
    /// Part de la vitesse conservée en état critique.
    pub critical_speed: f32,
    pub stagger_seconds: f32,
    /// Répit après un coup, pour qu'un groupe n'enchaîne pas sans réponse possible.
    pub grace_seconds: f32,
    pub treatment_seconds: f32,
    pub treatment_speed: f32,
    /// Temps passé à terre avant l'écran de fin.
    pub death_seconds: f32,
}

/// Portées des pas, en mètres.
#[derive(Clone, Debug, Deserialize)]
pub struct NoiseTuning {
    pub creeping: f32,
    pub walking: f32,
    pub running: f32,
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
    /// Vitesse à laquelle la trajectoire suit un changement de direction, en degrés par seconde.
    pub pivot_speed: f32,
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
#[require(
    PlayerIntent,
    Facing,
    Dodge,
    Momentum,
    Aim,
    Melee,
    Vitals,
    Lamp,
    Focus,
    Transform
)]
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
    pub interact: bool,
    pub heal: bool,
    pub toggle_lamp: bool,
    pub swap_weapon: bool,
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
            interact: false,
            heal: false,
            toggle_lamp: false,
            swap_weapon: false,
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

    /// Pendant le déplacement rapide, les coups passent à côté.
    pub fn is_evading(&self, tuning: &DodgeTuning) -> bool {
        self.current
            .is_some_and(|(_, elapsed)| elapsed < tuning.seconds)
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lamp(pub bool);

impl Default for Lamp {
    fn default() -> Self {
        Self(true)
    }
}

/// État du corps, en dehors de la santé elle-même.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vitals {
    /// Temps restant à chanceler, puis à ne plus pouvoir être frappée.
    stagger: f32,
    grace: f32,
    /// Soin en cours d'application.
    pub treatment: Option<(ItemKind, f32)>,
    /// Temps écoulé depuis la mort.
    pub dead_for: Option<f32>,
}

impl Vitals {
    pub fn is_dead(&self) -> bool {
        self.dead_for.is_some()
    }

    pub fn is_staggered(&self) -> bool {
        self.stagger > 0.0
    }

    pub fn hands_free(&self) -> bool {
        !self.is_dead() && !self.is_staggered() && self.treatment.is_none()
    }
}

/// Palier de santé, lisible sur la posture d'Inès.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Good,
    Hurt,
    Critical,
}

impl VitalsTuning {
    pub fn condition(&self, health: &Health) -> Condition {
        let share = health.current / health.max;
        if share < self.critical_below {
            Condition::Critical
        } else if share < self.hurt_below {
            Condition::Hurt
        } else {
            Condition::Good
        }
    }
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PlayerDied {
    pub player: PlayerId,
}

/// Demande de pause. La simulation ne l'accorde qu'à un joueur seul.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RequestPause(pub bool);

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
    items: Res<ItemCatalog>,
    mut configs: ResMut<Assets<LocomotionConfig>>,
    players: Query<
        (
            Entity,
            &PlayerId,
            Option<&Inventory>,
            Option<&Weapon>,
            Option<&Health>,
        ),
        Without<Collider>,
    >,
) {
    for (entity, id, inventory, weapon, health) in &players {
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
        let mut entity = commands.entity(entity);
        entity.insert((
            health
                .copied()
                .unwrap_or(Health::full(tuning.vitals.health)),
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
        // Une partie restaurée ou une scène de test apporte déjà son équipement.
        let inventory = inventory
            .cloned()
            .unwrap_or_else(|| Inventory::new(items.slots, &items.starting_kit, &items));
        let first = inventory.slots.iter().flatten().find_map(|stack| {
            let kind = stack.item.weapon()?;
            weapons
                .weapons
                .contains_key(&kind)
                .then(|| Weapon::new(kind, stack.charge))
        });
        match weapon.cloned().or(first) {
            Some(weapon) => {
                entity.insert((weapon, inventory));
            }
            None => error!("joueur {} : aucune arme dans l'équipement de départ", id.0),
        }
    }
}

/// Encaisse les coups : chancelle, lâche ce qu'elle faisait, ou tombe.
fn suffer(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    mut hits: MessageReader<PlayerHurt>,
    mut players: Query<(&PlayerId, &mut Health, &mut Vitals, &mut Weapon, &mut Melee)>,
    mut died: MessageWriter<PlayerDied>,
    mut next: Option<ResMut<NextState<AppState>>>,
) {
    let dt = time.delta_secs();
    for (_, _, mut vitals, ..) in &mut players {
        vitals.stagger = (vitals.stagger - dt).max(0.0);
        vitals.grace = (vitals.grace - dt).max(0.0);
        if let Some(elapsed) = &mut vitals.dead_for {
            *elapsed += dt;
        }
    }
    for hit in hits.read() {
        let Some((id, mut health, mut vitals, mut weapon, mut melee)) =
            players.iter_mut().find(|player| *player.0 == hit.player)
        else {
            continue;
        };
        if vitals.is_dead() || vitals.grace > 0.0 {
            continue;
        }
        health.current = (health.current - hit.amount).max(0.0);
        vitals.stagger = tuning.vitals.stagger_seconds;
        vitals.grace = tuning.vitals.grace_seconds;
        vitals.treatment = None;
        weapon.cancel_reload();
        melee.0 = None;
        if health.current <= 0.0 {
            vitals.dead_for = Some(0.0);
            died.write(PlayerDied { player: *id });
        }
    }
    let over = !players.is_empty()
        && players.iter().all(|(_, _, vitals, ..)| {
            vitals
                .dead_for
                .is_some_and(|t| t > tuning.vitals.death_seconds)
        });
    if over && let Some(next) = &mut next {
        next.set(AppState::GameOver);
    }
}

/// Une joueuse à terre ou sonnée ne commande plus rien.
fn silence_the_dead(mut players: Query<(&Vitals, &mut PlayerIntent)>) {
    for (vitals, mut intent) in &mut players {
        if vitals.is_dead() {
            let aim_direction = intent.aim_direction;
            *intent = PlayerIntent {
                aim_direction,
                ..default()
            };
        }
    }
}

/// Soin rapide. Il prend du temps, et un coup ou une esquive l'interrompt sans rien consommer.
fn treat(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    items: Res<ItemCatalog>,
    mut players: Query<(
        &PlayerId,
        &PlayerIntent,
        &Dodge,
        &Melee,
        &mut Weapon,
        &mut Health,
        &mut Vitals,
        &mut Inventory,
    )>,
    mut used: MessageWriter<ItemUsed>,
) {
    for (id, intent, dodge, melee, mut weapon, mut health, mut vitals, mut inventory) in
        &mut players
    {
        if let Some((item, elapsed)) = vitals.treatment {
            let elapsed = elapsed + time.delta_secs();
            vitals.treatment = (!dodge.is_active()).then_some((item, elapsed));
            if vitals.treatment.is_some() && elapsed >= tuning.vitals.treatment_seconds {
                vitals.treatment = None;
                if inventory.take(item, 1) == 1 {
                    health.heal(items.items.get(&item).map_or(0.0, |spec| spec.heal));
                    used.write(ItemUsed { player: *id, item });
                }
            }
        } else if intent.heal
            && vitals.hands_free()
            && melee.0.is_none()
            && !dodge.is_active()
            && health.current < health.max
            && let Some(item) = inventory.best_heal(health.max - health.current, &items)
        {
            weapon.cancel_reload();
            vitals.treatment = Some((item, 0.0));
        }
    }
}

fn switch_lamp(mut players: Query<(&PlayerIntent, &mut Lamp)>) {
    for (intent, mut lamp) in &mut players {
        if intent.toggle_lamp {
            lamp.0 = !lamp.0;
        }
    }
}

fn apply_pause(
    mut requests: MessageReader<RequestPause>,
    players: Query<(), With<PlayerId>>,
    mut time: ResMut<Time<Virtual>>,
) {
    for request in requests.read() {
        if request.0 && players.iter().count() == 1 {
            time.pause();
        } else {
            time.unpause();
        }
    }
}

fn resume(mut time: ResMut<Time<Virtual>>) {
    time.unpause();
}

fn dodge(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    mut players: Query<(
        &PlayerId,
        &PlayerIntent,
        &Facing,
        &Vitals,
        &mut Dodge,
        &mut Weapon,
    )>,
    mut dodged: MessageWriter<PlayerDodged>,
) {
    for (id, intent, facing, vitals, mut dodge, mut weapon) in &mut players {
        dodge.cooldown = (dodge.cooldown - time.delta_secs()).max(0.0);
        if let Some((direction, elapsed)) = dodge.current {
            let elapsed = elapsed + time.delta_secs();
            dodge.current =
                (elapsed < tuning.dodge.total_seconds()).then_some((direction, elapsed));
            if dodge.current.is_none() {
                dodge.cooldown = tuning.dodge.cooldown_seconds;
            }
        } else if intent.dodge && dodge.cooldown <= 0.0 && !vitals.is_staggered() {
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

/// Tourne la vitesse vers la direction voulue sans la réduire. Sinon, courir en tournant la caméra
/// freinerait Inès : la vitesse couperait au plus court entre les deux directions.
fn pivoted(current: Vec3, wanted: Vec3, limit: f32) -> Vec3 {
    /// Au-delà, c'est un demi-tour : elle freine et repart.
    const REVERSAL: f32 = 2.2;
    if current.length_squared() < 0.01 || wanted.length_squared() < 0.01 {
        return current;
    }
    let angle = current.angle_between(wanted);
    if angle > REVERSAL {
        return current;
    }
    let side = current.cross(wanted).y.signum();
    Quat::from_rotation_y(side * angle.min(limit)) * current
}

fn steer(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    weapons: Option<Res<WeaponCatalog>>,
    mut players: Query<(
        &PlayerIntent,
        &Dodge,
        &Weapon,
        &Melee,
        &Vitals,
        &Health,
        &mut Momentum,
        &mut TnuaController<Locomotion>,
    )>,
) {
    let movement = &tuning.movement;
    for (intent, dodge, weapon, melee, vitals, health, mut momentum, mut controller) in &mut players
    {
        if let Some((direction, elapsed)) = dodge.current {
            let speed = if elapsed < tuning.dodge.seconds {
                tuning.dodge.speed
            } else {
                tuning.dodge.recovery_speed
            };
            momentum.0 = direction * speed;
        } else {
            let top_speed = if !vitals.hands_free() {
                // Chanceler arrête net, se soigner ralentit.
                if vitals.treatment.is_some() {
                    tuning.vitals.treatment_speed
                } else {
                    0.0
                }
            } else if melee.0.is_some() {
                weapons.as_ref().map_or(0.0, |w| w.knife.move_speed)
            } else if intent.aiming {
                movement.aim_speed
            } else if weapon.is_reloading() {
                movement.reload_speed
            } else if intent.sprinting {
                movement.sprint_speed
            } else {
                movement.walk_speed
            };
            let limp = match tuning.vitals.condition(health) {
                Condition::Critical => tuning.vitals.critical_speed,
                _ => 1.0,
            };
            let wanted = intent.direction() * top_speed * limp;
            let rate = if wanted.length_squared() >= momentum.0.length_squared() {
                movement.acceleration
            } else {
                movement.braking
            };
            let pivot = movement.pivot_speed.to_radians() * time.delta_secs();
            momentum.0 =
                pivoted(momentum.0, wanted, pivot).move_towards(wanted, rate * time.delta_secs());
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
    mut players: Query<(&PlayerIntent, &Dodge, &Melee, &mut Facing)>,
) {
    for (intent, dodge, melee, mut facing) in &mut players {
        let (direction, speed) = if let Some((direction, _)) = dodge.current {
            (direction, tuning.movement.aim_turn_speed)
        } else if intent.aiming || melee.0.is_some() {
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
        let after = PlayerIntent {
            movement: intent.movement,
            aim_direction: intent.aim_direction,
            aiming: intent.aiming,
            sprinting: intent.sprinting,
            ..default()
        };
        intent.set_if_neq(after);
    }
}
