//! Armes, dégâts, munitions.

use std::f32::consts::TAU;

use avian3d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::{
    NetId,
    data::RonAssetPlugin,
    enemies::{Enemy, Noise, Targets, Zone},
    inventory::{Inventory, ItemKind},
    player::{Dodge, Momentum, PlayerId, PlayerIntent, PlayerSystems, PlayerTuning, Vitals},
    rng::GameRng,
};

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<WeaponCatalog>::new("weapons.ron"))
            .add_message::<ShotFired>()
            .add_message::<DryFired>()
            .add_message::<ReloadStarted>()
            .add_message::<DamageDealt>()
            .add_message::<Died>()
            .add_message::<PlayerHurt>()
            .add_systems(
                FixedUpdate,
                (swap, aim, reload, fire, sync_charge)
                    .chain()
                    .run_if(resource_exists::<WeaponCatalog>)
                    .in_set(PlayerSystems::Act),
            )
            .add_systems(FixedUpdate, apply_damage.after(PlayerSystems::Act));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeaponKind {
    Pistol,
    Shotgun,
}

impl WeaponKind {
    pub fn item(self) -> ItemKind {
        match self {
            Self::Pistol => ItemKind::Pistol,
            Self::Shotgun => ItemKind::Shotgun,
        }
    }
}

/// Réglages chargés depuis `assets/data/main.weapons.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct WeaponCatalog {
    pub weapons: HashMap<WeaponKind, WeaponSpec>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WeaponSpec {
    pub ammunition: ItemKind,
    /// Dégâts par projectile.
    pub damage: f32,
    pub pellets: u32,
    /// Demi-angle de la gerbe, en degrés, ajouté à la dispersion.
    pub pellet_spread: f32,
    /// Part des dégâts qui reste à pleine portée.
    pub far_damage: f32,
    /// Portée du bruit à l'air libre.
    pub noise: f32,
    pub range: f32,
    pub magazine: u32,
    pub shot_interval: f32,
    pub reload_seconds: f32,
    /// Temps pour ranger cette arme, puis pour la sortir.
    pub stow_seconds: f32,
    pub draw_seconds: f32,
    pub spread: SpreadSpec,
}

/// Demi-angles en degrés.
#[derive(Clone, Debug, Deserialize)]
pub struct SpreadSpec {
    pub steady: f32,
    pub moving: f32,
    pub raising: f32,
    pub per_shot: f32,
    pub max: f32,
    pub settle_rate: f32,
}

/// Arme en main.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub kind: WeaponKind,
    /// Balles dans le chargeur.
    pub loaded: u32,
    /// Temps écoulé du rechargement en cours.
    pub reloading: Option<f32>,
    pub switching: Option<Switch>,
    cooldown: f32,
}

/// Changement d'arme en cours, avec le temps écoulé de l'étape.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Switch {
    /// L'arme en main est encore l'ancienne.
    Stow {
        to: WeaponKind,
        elapsed: f32,
    },
    Draw {
        elapsed: f32,
    },
}

impl Weapon {
    pub fn new(kind: WeaponKind, loaded: u32) -> Self {
        Self {
            kind,
            loaded,
            reloading: None,
            switching: None,
            cooldown: 0.0,
        }
    }

    pub fn is_reloading(&self) -> bool {
        self.reloading.is_some()
    }

    pub fn is_switching(&self) -> bool {
        self.switching.is_some()
    }

    /// Les mains sont prises : ni visée, ni tir, ni rechargement.
    pub fn is_busy(&self) -> bool {
        self.is_reloading() || self.is_switching()
    }

    /// Arme en main, ou en train d'y arriver.
    pub fn uses(&self, kind: WeaponKind) -> bool {
        self.kind == kind || matches!(self.switching, Some(Switch::Stow { to, .. }) if to == kind)
    }

    /// Range l'arme pour sortir celle-ci. Sans effet pendant un autre changement : un coup de
    /// molette envoie souvent plusieurs crans, qui annuleraient le premier.
    pub fn switch_to(&mut self, kind: WeaponKind) {
        if kind != self.kind && !self.is_switching() {
            self.cancel_reload();
            self.switching = Some(Switch::Stow {
                to: kind,
                elapsed: 0.0,
            });
        }
    }

    /// Interrompre un rechargement ne coûte aucune balle.
    pub fn cancel_reload(&mut self) {
        self.reloading = None;
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aim {
    /// 0 = arme basse, 1 = arme levée. On ne tire qu'à 1.
    pub raised: f32,
    /// Demi-angle de dispersion actuel, en degrés.
    pub spread: f32,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

impl Health {
    pub fn full(max: f32) -> Self {
        Self { current: max, max }
    }

    pub fn heal(&mut self, amount: f32) {
        self.current = (self.current + amount).min(self.max);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Impact {
    pub point: Vec3,
    pub normal: Vec3,
    /// Absent pour le décor.
    pub target: Option<NetId>,
    /// Partie du corps touchée, pour un ennemi.
    pub zone: Option<Zone>,
}

#[derive(Message, Clone, Debug, Serialize, Deserialize)]
pub struct ShotFired {
    pub player: PlayerId,
    pub weapon: WeaponKind,
    pub origin: Vec3,
    pub direction: Vec3,
    /// Un par projectile.
    pub traces: Vec<Trace>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    /// Fin de la trajectoire, touchée ou non.
    pub end: Vec3,
    pub impact: Option<Impact>,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DryFired {
    pub player: PlayerId,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ReloadStarted {
    pub player: PlayerId,
    pub weapon: WeaponKind,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DamageDealt {
    pub target: NetId,
    pub amount: f32,
    pub zone: Option<Zone>,
    pub point: Vec3,
    pub by: PlayerId,
}

/// Coup reçu par un joueur.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PlayerHurt {
    pub player: PlayerId,
    pub by: NetId,
    pub amount: f32,
    pub from: Vec3,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Died {
    pub target: NetId,
}

/// Change d'arme : ranger l'une, sortir l'autre. Le chargeur de chacune reste noté dans
/// l'inventaire.
fn swap(
    time: Res<Time>,
    catalog: Res<WeaponCatalog>,
    mut players: Query<(&PlayerIntent, &Inventory, &Dodge, &Vitals, &mut Weapon)>,
) {
    for (intent, inventory, dodge, vitals, mut weapon) in &mut players {
        let step = i32::from(intent.next_weapon) - i32::from(intent.previous_weapon);
        if step != 0
            && !dodge.is_active()
            && vitals.hands_free()
            && let Some(next) = inventory.weapon_after(weapon.kind, step)
        {
            weapon.switch_to(next);
        }
        let (Some(switching), Some(spec)) = (weapon.switching, catalog.weapons.get(&weapon.kind))
        else {
            continue;
        };
        let dt = time.delta_secs();
        match switching {
            Switch::Stow { to, elapsed } if elapsed + dt < spec.stow_seconds => {
                weapon.switching = Some(Switch::Stow {
                    to,
                    elapsed: elapsed + dt,
                });
            }
            Switch::Stow { to, .. } => {
                // Jetée entre-temps : elle ressort celle qu'elle avait.
                let kind = inventory.find(to.item()).map_or(weapon.kind, |_| to);
                let loaded = inventory.find(kind.item()).map_or(0, |s| s.charge);
                *weapon = Weapon::new(kind, loaded);
                weapon.switching = Some(Switch::Draw { elapsed: 0.0 });
            }
            Switch::Draw { elapsed } => {
                let elapsed = elapsed + dt;
                weapon.switching =
                    (elapsed < spec.draw_seconds).then_some(Switch::Draw { elapsed });
            }
        }
    }
}

/// L'arme en main fait foi pendant l'action, l'inventaire en garde la trace.
fn sync_charge(mut players: Query<(&Weapon, &mut Inventory), Changed<Weapon>>) {
    for (weapon, mut inventory) in &mut players {
        if let Some(stack) = inventory.find_mut(weapon.kind.item())
            && stack.charge != weapon.loaded
        {
            stack.charge = weapon.loaded;
        }
    }
}

fn aim(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    catalog: Res<WeaponCatalog>,
    mut players: Query<(&PlayerIntent, &Dodge, &Momentum, &Weapon, &Vitals, &mut Aim)>,
) {
    for (intent, dodge, momentum, weapon, vitals, mut aim) in &mut players {
        let Some(spec) = catalog.weapons.get(&weapon.kind) else {
            continue;
        };
        let raising =
            intent.aiming && !dodge.is_active() && vitals.hands_free() && !weapon.is_switching();
        let step = time.delta_secs() / tuning.raise_seconds;
        if !raising {
            aim.raised = (aim.raised - step).max(0.0);
            aim.spread = spec.spread.raising;
            continue;
        }
        aim.raised = (aim.raised + step).min(1.0);
        let motion = (momentum.0.length() / tuning.movement.aim_speed).min(1.0);
        let rest = spec.spread.steady.lerp(spec.spread.moving, motion);
        aim.spread
            .smooth_nudge(&rest, spec.spread.settle_rate, time.delta_secs());
    }
}

fn reload(
    time: Res<Time>,
    catalog: Res<WeaponCatalog>,
    mut players: Query<(
        &PlayerId,
        &PlayerIntent,
        &Dodge,
        &Vitals,
        &mut Weapon,
        &mut Inventory,
    )>,
    mut started: MessageWriter<ReloadStarted>,
) {
    for (id, intent, dodge, vitals, mut weapon, mut inventory) in &mut players {
        let Some(spec) = catalog.weapons.get(&weapon.kind) else {
            continue;
        };
        // Presser la détente sur un chargeur vide recharge. Sans réserve, `fire` fait entendre le clic.
        let empty_trigger = intent.fire && intent.aiming && weapon.loaded == 0;
        if let Some(elapsed) = weapon.reloading {
            let elapsed = elapsed + time.delta_secs();
            if elapsed < spec.reload_seconds {
                weapon.reloading = Some(elapsed);
            } else {
                let missing = spec.magazine.saturating_sub(weapon.loaded);
                weapon.loaded += inventory.take(spec.ammunition, missing);
                weapon.reloading = None;
            }
        } else if (intent.reload || empty_trigger)
            && !dodge.is_active()
            && weapon.loaded < spec.magazine
            && vitals.hands_free()
            && !weapon.is_switching()
            && inventory.count(spec.ammunition) > 0
        {
            weapon.reloading = Some(0.0);
            started.write(ReloadStarted {
                player: *id,
                weapon: weapon.kind,
            });
        }
    }
}

fn fire(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    catalog: Res<WeaponCatalog>,
    targets: Targets,
    mut rng: ResMut<GameRng>,
    mut players: Query<(
        Entity,
        &PlayerId,
        &PlayerIntent,
        &Position,
        &mut Weapon,
        &mut Aim,
    )>,
    mut shots: MessageWriter<ShotFired>,
    mut dry: MessageWriter<DryFired>,
    mut damage: MessageWriter<DamageDealt>,
    mut noises: MessageWriter<Noise>,
) {
    // L'ordre des tirages au sort ne doit pas dépendre de l'ordre interne des entités.
    let mut ordered: Vec<_> = players.iter_mut().collect();
    ordered.sort_by_key(|player| *player.1);
    for (entity, id, intent, position, mut weapon, mut aim) in ordered {
        weapon.cooldown = (weapon.cooldown - time.delta_secs()).max(0.0);
        let Some(spec) = catalog.weapons.get(&weapon.kind) else {
            continue;
        };
        let ready = aim.raised >= 1.0 && weapon.cooldown <= 0.0 && !weapon.is_busy();
        if !intent.fire || !ready {
            continue;
        }
        weapon.cooldown = spec.shot_interval;
        if weapon.loaded == 0 {
            dry.write(DryFired { player: *id });
            continue;
        }
        let Ok(forward) = Dir3::new(intent.aim_direction) else {
            continue;
        };
        weapon.loaded -= 1;
        let direction = scatter(forward, aim.spread, &mut *rng);
        aim.spread = (aim.spread + spec.spread.per_shot).min(spec.spread.max);

        let origin = tuning.body.eye(position.0);
        let mut traces = Vec::with_capacity(spec.pellets as usize);
        for _ in 0..spec.pellets {
            let direction = scatter(direction, spec.pellet_spread, &mut *rng);
            let hit = targets.trace(origin, direction, spec.range, entity);
            let distance = hit.map_or(spec.range, |hit| hit.distance);
            let end = origin + direction * distance;
            if let Some(target) = hit.and_then(|hit| hit.target) {
                damage.write(DamageDealt {
                    target,
                    amount: spec.damage * 1f32.lerp(spec.far_damage, distance / spec.range),
                    zone: hit.and_then(|hit| hit.zone),
                    point: end,
                    by: *id,
                });
            }
            traces.push(Trace {
                end,
                impact: hit.map(|hit| Impact {
                    point: end,
                    normal: hit.normal,
                    target: hit.target,
                    zone: hit.zone,
                }),
            });
        }
        noises.write(Noise {
            at: origin,
            radius: spec.noise,
        });
        shots.write(ShotFired {
            player: *id,
            weapon: weapon.kind,
            origin,
            direction: *direction,
            traces,
        });
    }
}

/// Direction au hasard dans un cône, uniforme sur son disque.
fn scatter(forward: Dir3, half_angle_degrees: f32, rng: &mut impl Rng) -> Dir3 {
    let radius = half_angle_degrees.to_radians().tan() * rng.random::<f32>().sqrt();
    let (sin, cos) = (rng.random::<f32>() * TAU).sin_cos();
    let (right, up) = forward.any_orthonormal_pair();
    Dir3::new(*forward + (right * cos + up * sin) * radius).unwrap_or(forward)
}

/// Cibles simples. Les ennemis, qui ont des zones et des états, gèrent leurs propres blessures.
fn apply_damage(
    mut damage: MessageReader<DamageDealt>,
    mut bodies: Query<(&NetId, &mut Health), Without<Enemy>>,
    mut died: MessageWriter<Died>,
) {
    for hit in damage.read() {
        for (id, mut health) in &mut bodies {
            if *id != hit.target || health.current <= 0.0 {
                continue;
            }
            health.current = (health.current - hit.amount).max(0.0);
            if health.current == 0.0 {
                died.write(Died { target: *id });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scatter_stays_inside_its_cone() {
        let mut rng = GameRng::from_seed(1);
        let forward = Dir3::new(Vec3::new(0.3, -0.2, -1.0)).unwrap();
        let widest = (0..2000)
            .map(|_| scatter(forward, 4.0, &mut rng).angle_between(*forward))
            .fold(0.0, f32::max)
            .to_degrees();
        assert!((3.8..=4.001).contains(&widest), "écart maximal : {widest}");
    }
}
