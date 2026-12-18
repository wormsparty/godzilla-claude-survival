//! Déroulé d'une apparition : présage, arrivée, attaques, ouvertures, retraite.
//!
//! Le lieu est décrit par `LevelData::encounter`, les attaques par `MonsterTuning`. Toutes les
//! transitions passent par `RequestMonsterPhase`, comme celles des outils de debug.

use avian3d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};
use rand::Rng;
use serde::{Deserialize, Serialize};

use super::{
    MonsterPhase, MonsterPhaseChanged, RequestMonsterPhase, apply_phase_requests,
    stance::Stance,
    wounds::{HealthTuning, Scar, Wounds},
};
use crate::{
    AppState, NetId,
    combat::{DamageDealt, Health, PlayerHurt},
    level::{Area, Block, BlockBroken, BlockKind, GameLayer, LevelData, LevelSystems},
    player::{Dodge, Momentum, PlayerId, PlayerSystems, PlayerTuning, Vitals},
    rng::GameRng,
};

pub struct EncounterPlugin;

impl Plugin for EncounterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Encounter>()
            .init_resource::<Wounds>()
            .add_message::<GiantStep>()
            .add_message::<GiantStruck>()
            .add_message::<StrikeLanded>()
            .add_message::<Exploded>()
            .add_systems(
                OnEnter(AppState::InGame),
                forget.before(LevelSystems::Populate),
            )
            .add_systems(
                FixedUpdate,
                (
                    arm_tankers,
                    // Avant `direct`, qui jugerait sinon la nouvelle phase avec l'âge de l'ancienne.
                    begin_phase,
                    direct,
                    attack,
                    explode,
                    suffer,
                    pose,
                    place_parts,
                )
                    .chain()
                    .after(apply_phase_requests)
                    .after(PlayerSystems::Act)
                    .before(PlayerSystems::Move)
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<MonsterTuning>)
                    .run_if(resource_exists::<PlayerTuning>)
                    .run_if(resource_exists::<LevelData>),
            );
    }
}

/// Réglages chargés depuis `assets/data/main.monster.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct MonsterTuning {
    pub health: HealthTuning,
    /// Durées la plus courte et la plus longue du présage.
    pub omen: (f32, f32),
    pub arrival: f32,
    pub rampage: f32,
    pub retreat: f32,
    pub lose_track: f32,
    pub body: GiantBody,
    pub opening: Vec<AttackKind>,
    pub rest: (f32, f32),
    pub attacks: HashMap<AttackKind, GiantAttack>,
    pub blast_tolerance: f32,
    pub gills: GillTuning,
    pub tanker: TankerTuning,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GiantBody {
    pub hidden_depth: f32,
    pub wading_depth: f32,
    pub rise_seconds: f32,
    pub walk_speed: f32,
    pub step_seconds: f32,
    /// Angle entre sa proie et l'axe de son corps, en degrés.
    pub turned: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GillTuning {
    pub multiplier: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TankerTuning {
    pub health: f32,
    pub radius: f32,
    pub damage: f32,
    /// Distance à laquelle l'explosion atteint une main de Ressac.
    pub hand_distance: f32,
    pub wound: f32,
    pub reeling: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttackKind {
    /// Débris lancés : courir.
    Hurl,
    /// Souffle qui balaie la rue : s'abriter.
    Blast,
    /// Main abattue, qui reste plantée : s'écarter puis tirer.
    Slam,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GiantAttack {
    /// Distances au corps où l'attaque est possible.
    pub range: (f32, f32),
    pub weight: f32,
    /// Temps jusqu'au premier impact.
    pub windup: f32,
    /// Temps pendant lequel chaque impact est annoncé à son emplacement définitif.
    pub warning: f32,
    pub strikes: u32,
    pub interval: f32,
    pub radius: f32,
    pub damage: f32,
    /// Rayon où les véhicules sont réduits en carcasses.
    pub crush: f32,
    pub hold: f32,
    pub recover: f32,
    /// Ouvre les branchies après le dernier impact.
    pub gills: bool,
}

impl GiantAttack {
    fn strike_at(&self, index: u32) -> f32 {
        self.windup + self.interval * index as f32
    }

    /// Le souffle dure : sa tenue commence quand il cesse.
    fn hold_at(&self, kind: AttackKind) -> f32 {
        match kind {
            AttackKind::Blast => self.windup + self.interval,
            _ => self.strike_at(self.strikes.saturating_sub(1)),
        }
    }

    fn total(&self, kind: AttackKind) -> f32 {
        self.hold_at(kind) + self.hold + self.recover
    }
}

/// Lieu d'une apparition, dans le fichier du niveau.
#[derive(Clone, Debug, Deserialize)]
pub struct EncounterSpec {
    /// Y entrer déclenche le présage.
    pub trigger: Area,
    /// Le présage peut s'achever dès qu'un joueur est dans l'une d'elles : la vue est dégagée.
    pub reveal: Vec<Area>,
    /// Au sol (x, z) : là où il sort de l'eau, puis là où il s'arrête.
    pub emerges: Vec2,
    pub advances: Vec2,
    /// Abri où il perd la trace des joueurs.
    pub haven: Area,
    /// Direction qu'il regarde en sortant de l'eau, en degrés. 0 = vers le sud (+Z).
    #[serde(default)]
    pub heading: f32,
    /// Seuls les volumes fragiles de cette zone s'effondrent à son arrivée. Absente : tous.
    #[serde(default)]
    pub ruins: Option<Area>,
}

/// Ce qui a provoqué l'apparition en cours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Cue {
    /// Écrite dans le niveau.
    #[default]
    Scripted,
    /// Choisie par le directeur : rang dans `Zone::scenarios`.
    Scenario(usize),
    /// Un présage sans suite.
    Hoax { seconds: f32 },
}

/// Impact annoncé à un endroit précis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strike {
    pub at: Vec3,
    /// Instant de l'attaque où il tombe.
    pub lands: f32,
    pub landed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attack {
    pub kind: AttackKind,
    pub elapsed: f32,
    /// Main qui frappe : indice dans `Stance::hands`.
    pub hand: usize,
    pub target: PlayerId,
    pub strikes: Vec<Strike>,
    /// Temps passé à découvert dans le souffle, par joueur.
    exposed: Vec<(PlayerId, f32)>,
    /// Abris fragiles qui n'y survivront pas.
    worn: Vec<NetId>,
}

impl Attack {
    /// Le souffle est en train de balayer la rue.
    pub fn is_blowing(&self, spec: &GiantAttack) -> bool {
        self.kind == AttackKind::Blast
            && (spec.windup..spec.windup + spec.interval).contains(&self.elapsed)
    }

    /// Les branchies sont ouvertes et le resteront jusqu'à la fin de la tenue.
    pub fn is_open(&self, spec: &GiantAttack) -> bool {
        let hold = spec.hold_at(self.kind);
        spec.gills && (hold..hold + spec.hold).contains(&self.elapsed)
    }
}

/// Ce que vit le joueur pendant l'apparition. La musique s'y accorde.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mood {
    #[default]
    Chase,
    /// Le souffle vient : il faut un abri.
    Shelter,
    /// Ses branchies sont ouvertes.
    Opening,
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Encounter {
    /// Secondes dans la phase en cours.
    pub elapsed: f32,
    pub attack: Option<Attack>,
    pub mood: Mood,
    /// Temps restant à chanceler après une grave blessure.
    pub reeling: f32,
    cue: Cue,
    /// L'apparition de ce niveau a eu lieu, et le calme est revenu.
    over: bool,
    rest: f32,
    count: usize,
    last: Option<AttackKind>,
    /// Temps de marche, pour le rythme des pas.
    strode: f32,
    /// Secondes depuis que tous les joueurs sont à l'abri.
    lost: f32,
}

impl Encounter {
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// Prépare l'origine de la prochaine alerte, juste avant de demander le présage.
    pub fn announce(&mut self, cue: Cue) {
        self.cue = cue;
    }

    pub fn is_hoax(&self) -> bool {
        matches!(self.cue, Cue::Hoax { .. })
    }

    /// Lieu de l'apparition en cours. Un outil de debug peut la lancer sans l'avoir annoncée.
    pub fn place<'a>(&self, level: &'a LevelData) -> Option<&'a EncounterSpec> {
        let scenario = |index: usize| {
            let zone = level.director.as_ref()?;
            zone.scenarios.get(index).map(|scenario| &scenario.place)
        };
        match self.cue {
            Cue::Scripted => level.encounter.as_ref().or_else(|| scenario(0)),
            Cue::Scenario(index) => scenario(index),
            Cue::Hoax { .. } => None,
        }
    }

    /// Nombre d'attaques lancées : identifie celle en cours.
    pub fn count(&self) -> usize {
        self.count
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Ressac;

/// Volume touchable du corps de Ressac. Les balles ne comptent que dans les branchies ouvertes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GiantPart {
    Gill(usize),
    Hand(usize),
    /// Peau du buste : indice dans `HIDE`.
    Hide(usize),
}

/// Centres et rayons de la peau, dans le repère du buste.
const HIDE: [(Vec3, f32); 6] = [
    (Vec3::new(0.0, 22.0, -9.0), 5.0),
    (Vec3::new(0.0, 29.0, -7.5), 5.4),
    (Vec3::new(0.0, 37.0, -2.0), 6.6),
    (Vec3::new(0.0, 38.5, 5.0), 5.0),
    (Vec3::new(0.0, 32.0, 17.0), 2.6),
    (Vec3::new(0.0, 27.0, 25.0), 1.8),
];
const GILL_RADIUS: f32 = 2.9;
const HAND_RADIUS: f32 = 2.4;

pub const RESSAC: NetId = NetId(7_000);

/// Vrai si cet identifiant désigne une partie de son corps.
pub fn is_giant(id: NetId) -> bool {
    (RESSAC.0..RESSAC.0 + 100).contains(&id.0)
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct GiantStep {
    pub at: Vec3,
}

/// Balle ou explosion reçue par Ressac. `kept` vaut 0 quand elle ricoche.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct GiantStruck {
    pub at: Vec3,
    pub kept: f32,
    pub by: Option<PlayerId>,
}

/// Une attaque vient de frapper. Le souffle n'en envoie qu'un, à son départ.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct StrikeLanded {
    pub kind: AttackKind,
    pub at: Vec3,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Exploded {
    pub at: Vec3,
}

/// Une partie neuve n'a pas de passé. Une reprise ou un changement de niveau le rétablit ensuite.
fn forget(mut encounter: ResMut<Encounter>, mut wounds: ResMut<Wounds>) {
    *encounter = Encounter::default();
    *wounds = Wounds::default();
}

fn arm_tankers(
    mut commands: Commands,
    tuning: Res<MonsterTuning>,
    blocks: Query<(Entity, &Block), Added<Block>>,
) {
    for (entity, block) in &blocks {
        if block.kind == BlockKind::Tanker && !block.broken {
            commands
                .entity(entity)
                .insert(Health::full(tuning.tanker.health));
        }
    }
}

type Target<'a> = (&'a PlayerId, &'a Position, &'a Momentum, &'a Vitals);

/// Demande la phase suivante quand la situation l'exige.
fn direct(
    time: Res<Time>,
    tuning: Res<MonsterTuning>,
    level: Res<LevelData>,
    phase: Res<MonsterPhase>,
    wounds: Res<Wounds>,
    players: Query<Target>,
    mut encounter: ResMut<Encounter>,
    mut requests: MessageWriter<RequestMonsterPhase>,
) {
    encounter.elapsed += time.delta_secs();
    let elapsed = encounter.elapsed;
    if let Cue::Hoax { seconds } = encounter.cue {
        if *phase == MonsterPhase::Omen && elapsed >= seconds {
            requests.write(RequestMonsterPhase {
                phase: MonsterPhase::Dormant,
                forced: false,
            });
        }
        return;
    }
    let Some(spec) = encounter.place(&level) else {
        return;
    };
    let alive = || players.iter().filter(|player| !player.3.is_dead());
    let anyone_in = |area: &Area| alive().any(|player| area.contains(player.1.0.xz()));
    let next = match *phase {
        // Les scénarios du directeur, eux, attendent sa décision.
        MonsterPhase::Dormant => {
            level.encounter.is_some() && !encounter.over && anyone_in(&spec.trigger)
        }
        MonsterPhase::Omen => {
            elapsed >= tuning.omen.1
                || elapsed >= tuning.omen.0 && spec.reveal.iter().any(&anyone_in)
        }
        MonsterPhase::Arrival => elapsed >= tuning.arrival,
        MonsterPhase::Rampage => {
            let hidden =
                alive().count() > 0 && alive().all(|player| spec.haven.contains(player.1.0.xz()));
            encounter.lost = if hidden {
                encounter.lost + time.delta_secs()
            } else {
                0.0
            };
            // Une blessure grave le fait d'abord chanceler : on doit comprendre pourquoi il part.
            elapsed >= tuning.rampage
                || encounter.lost >= tuning.lose_track
                || wounds.is_capped(&tuning.health) && encounter.reeling <= 0.0
        }
        MonsterPhase::Retreat => elapsed >= tuning.retreat,
    };
    if next {
        requests.write(RequestMonsterPhase {
            phase: phase.next(),
            forced: false,
        });
    }
}

/// Met en scène l'entrée dans chaque phase, demandée par le jeu ou par un outil de debug.
fn begin_phase(
    mut commands: Commands,
    tuning: Res<MonsterTuning>,
    level: Res<LevelData>,
    mut changes: MessageReader<MonsterPhaseChanged>,
    mut encounter: ResMut<Encounter>,
    mut wounds: ResMut<Wounds>,
    giants: Query<(), With<Ressac>>,
    bodies: Query<Entity, Or<(With<Ressac>, With<GiantPart>)>>,
    mut blocks: Query<(Entity, &NetId, &Transform, &mut Block)>,
    mut broken: MessageWriter<BlockBroken>,
) {
    for change in changes.read() {
        encounter.elapsed = 0.0;
        encounter.attack = None;
        encounter.mood = Mood::Chase;
        encounter.reeling = 0.0;
        match change.to {
            MonsterPhase::Dormant => {
                encounter.over = encounter.over || change.from == MonsterPhase::Retreat;
                encounter.cue = Cue::Scripted;
                for entity in &bodies {
                    commands.entity(entity).despawn();
                }
                continue;
            }
            MonsterPhase::Omen => {
                // Une seconde apparition dans le même lieu repart de zéro.
                encounter.over &= encounter.is_hoax();
                continue;
            }
            MonsterPhase::Arrival => wounds.begin_appearance(),
            MonsterPhase::Rampage => {
                encounter.rest = tuning.rest.0;
                encounter.count = 0;
                encounter.lost = 0.0;
            }
            MonsterPhase::Retreat => {}
        }
        let Some(spec) = encounter.place(&level) else {
            continue;
        };
        if giants.is_empty() {
            let depth = match change.to {
                MonsterPhase::Arrival => tuning.body.hidden_depth,
                _ => tuning.body.wading_depth,
            };
            let at = Vec3::new(spec.emerges.x, -depth, spec.emerges.y);
            let yaw = spec.heading + tuning.body.turned;
            appear(&mut commands, at, yaw.to_radians());
        }
        for (entity, id, at, mut block) in &mut blocks {
            let here = at.translation.xz();
            if block.falls && spec.ruins.is_none_or(|area| area.contains(here)) {
                block.shatter(entity, *id, at, &mut commands, &mut broken);
            }
        }
    }
}

fn appear(commands: &mut Commands, at: Vec3, yaw: f32) {
    let here = || {
        (
            Transform::from_translation(at),
            DespawnOnExit(AppState::InGame),
        )
    };
    commands.spawn((Ressac, RESSAC, Stance::standing(at, yaw), here()));
    let parts = (0..HIDE.len())
        .map(|index| (GiantPart::Hide(index), HIDE[index].1))
        .chain([0, 1].map(|side| (GiantPart::Gill(side), GILL_RADIUS)))
        .chain([0, 1].map(|side| (GiantPart::Hand(side), HAND_RADIUS)));
    for (index, (part, radius)) in parts.enumerate() {
        commands.spawn((
            part,
            NetId(RESSAC.0 + 1 + index as u32),
            RigidBody::Kinematic,
            Collider::sphere(radius),
            // Les balles le touchent, mais il ne bouscule personne : ses coups sont explicites.
            CollisionLayers::new(GameLayer::Hostile, LayerMask::NONE),
            here(),
        ));
    }
}

/// Premier élément du décor entre deux points.
fn obstacle(space: &SpatialQuery, from: Vec3, to: Vec3) -> Option<Entity> {
    let (direction, length) = Dir3::new_and_length(to - from).ok()?;
    space
        .cast_ray(
            from,
            direction,
            length,
            true,
            &SpatialQueryFilter::from_mask(GameLayer::World),
        )
        .map(|hit| hit.entity)
}

/// Choisit, annonce puis porte les attaques.
fn attack(
    mut commands: Commands,
    time: Res<Time>,
    tuning: Res<MonsterTuning>,
    body: Res<PlayerTuning>,
    level: Res<LevelData>,
    phase: Res<MonsterPhase>,
    space: SpatialQuery,
    mut rng: ResMut<GameRng>,
    mut encounter: ResMut<Encounter>,
    giants: Query<&Stance, With<Ressac>>,
    players: Query<(Target, &Dodge)>,
    mut blocks: Query<(Entity, &NetId, &Transform, &mut Block)>,
    mut hurt: MessageWriter<PlayerHurt>,
    mut landed: MessageWriter<StrikeLanded>,
    mut broken: MessageWriter<BlockBroken>,
) {
    let (Some(spec), Some(stance)) = (encounter.place(&level), giants.iter().next()) else {
        return;
    };
    if *phase != MonsterPhase::Rampage {
        return;
    }
    let dt = time.delta_secs();
    let encounter = &mut *encounter;
    if encounter.reeling > 0.0 {
        encounter.reeling -= dt;
        encounter.mood = Mood::Opening;
        return;
    }
    // L'ordre des tirages au sort ne doit pas dépendre de l'ordre interne des entités.
    let mut prey: Vec<_> = players
        .iter()
        .filter(|(player, _)| !player.3.is_dead() && !spec.haven.contains(player.1.0.xz()))
        .collect();
    prey.sort_by_key(|(player, _)| *player.0);

    let Some(attack) = &mut encounter.attack else {
        encounter.mood = Mood::Chase;
        encounter.rest -= dt;
        if encounter.rest > 0.0 || prey.is_empty() {
            return;
        }
        let ((target, at, ..), _) = prey[rng.random_range(0..prey.len())];
        let distance = at.0.xz().distance(stance.at.xz());
        let kind = choose(
            &tuning,
            encounter.count,
            encounter.last,
            distance,
            &mut *rng,
        );
        let Some(kind) = kind else {
            return;
        };
        encounter.count += 1;
        encounter.last = Some(kind);
        // La main du côté de la cible.
        let side = (stance.body().rotation.inverse() * (at.0 - stance.at)).x;
        encounter.attack = Some(Attack {
            kind,
            elapsed: 0.0,
            hand: usize::from(side > 0.0),
            target: *target,
            strikes: Vec::new(),
            exposed: Vec::new(),
            worn: Vec::new(),
        });
        return;
    };
    let Some(rules) = tuning.attacks.get(&attack.kind) else {
        encounter.attack = None;
        return;
    };
    let before = attack.elapsed;
    attack.elapsed += dt;
    let now = attack.elapsed;
    encounter.mood = match attack.kind {
        _ if attack.is_open(rules) => Mood::Opening,
        AttackKind::Blast if now < rules.windup + rules.interval => Mood::Shelter,
        _ => Mood::Chase,
    };

    if attack.kind == AttackKind::Blast {
        if before < rules.windup && now >= rules.windup {
            landed.write(StrikeLanded {
                kind: attack.kind,
                at: stance.mouth(),
            });
        }
        if attack.is_blowing(rules) {
            for ((id, position, ..), _) in &prey {
                let waist = body.body.feet(position.0) + Vec3::Y * 0.9;
                if let Some(cover) = obstacle(&space, stance.mouth(), waist) {
                    if let Ok((_, id, _, block)) = blocks.get(cover)
                        && block.kind.is_fragile()
                        && !attack.worn.contains(id)
                    {
                        attack.worn.push(*id);
                    }
                    continue;
                }
                let index = attack.exposed.iter().position(|entry| entry.0 == **id);
                let index = index.unwrap_or_else(|| {
                    attack.exposed.push((**id, 0.0));
                    attack.exposed.len() - 1
                });
                let exposure = &mut attack.exposed[index].1;
                let already = *exposure >= tuning.blast_tolerance;
                *exposure += dt;
                if !already && *exposure >= tuning.blast_tolerance {
                    hurt.write(PlayerHurt {
                        player: **id,
                        by: RESSAC,
                        amount: rules.damage,
                        from: stance.mouth(),
                    });
                }
            }
        } else if now >= rules.windup + rules.interval {
            for worn in std::mem::take(&mut attack.worn) {
                for (entity, id, at, mut block) in &mut blocks {
                    if *id == worn {
                        block.shatter(entity, *id, at, &mut commands, &mut broken);
                    }
                }
            }
        }
    } else {
        // Chaque impact est figé `warning` secondes avant de tomber : ensuite, il ne suit plus.
        let next = attack.strikes.len() as u32;
        if next < rules.strikes && now >= rules.strike_at(next) - rules.warning {
            let target = prey
                .iter()
                .find(|((id, ..), _)| **id == attack.target)
                .or(prey.first());
            let at = match (target, attack.strikes.last()) {
                (Some(((_, position, momentum, _), _)), _) => {
                    // Les premiers visent juste, les suivants devancent la course.
                    let lead = if next == 0 { 0.0 } else { rules.warning * 0.5 };
                    position.0 + momentum.0 * lead
                }
                (None, Some(last)) => last.at,
                (None, None) => stance.hand_rest(attack.hand),
            };
            attack.strikes.push(Strike {
                at: Vec3::new(at.x, 0.0, at.z),
                lands: rules.strike_at(next),
                landed: false,
            });
        }
        for strike in &mut attack.strikes {
            if strike.landed || now < strike.lands {
                continue;
            }
            strike.landed = true;
            landed.write(StrikeLanded {
                kind: attack.kind,
                at: strike.at,
            });
            for ((id, position, ..), dodge) in &prey {
                let distance = position.0.xz().distance(strike.at.xz());
                // Une esquive sauve au bord, jamais au milieu.
                let dodged = dodge.is_evading(&body.dodge) && distance > rules.radius * 0.5;
                let roof = obstacle(&space, strike.at + Vec3::Y * 14.0, position.0).is_some();
                if distance < rules.radius && !dodged && !roof {
                    hurt.write(PlayerHurt {
                        player: **id,
                        by: RESSAC,
                        amount: rules.damage,
                        from: strike.at,
                    });
                }
            }
            for (entity, id, at, mut block) in &mut blocks {
                if block.kind.is_fragile() && block.distance_to(at, strike.at.xz()) < rules.crush {
                    block.shatter(entity, *id, at, &mut commands, &mut broken);
                }
            }
        }
    }
    if now >= rules.total(attack.kind) {
        encounter.attack = None;
        encounter.rest = rng.random_range(tuning.rest.0..=tuning.rest.1);
    }
}

/// D'abord la suite d'ouverture, puis un tirage qui évite de se répéter.
fn choose(
    tuning: &MonsterTuning,
    count: usize,
    last: Option<AttackKind>,
    distance: f32,
    rng: &mut impl Rng,
) -> Option<AttackKind> {
    let reaches = |kind: &AttackKind| {
        tuning
            .attacks
            .get(kind)
            .is_some_and(|rules| (rules.range.0..=rules.range.1).contains(&distance))
    };
    if let Some(kind) = tuning.opening.get(count).copied().filter(reaches) {
        return Some(kind);
    }
    let mut options: Vec<(AttackKind, f32)> =
        [AttackKind::Hurl, AttackKind::Blast, AttackKind::Slam]
            .into_iter()
            .filter(reaches)
            .filter_map(|kind| Some((kind, tuning.attacks.get(&kind)?.weight)))
            .collect();
    if options.len() > 1 {
        options.retain(|(kind, _)| Some(*kind) != last);
    }
    let total: f32 = options.iter().map(|option| option.1).sum();
    let mut pick = rng.random::<f32>() * total;
    for (kind, weight) in &options {
        pick -= weight;
        if pick <= 0.0 {
            return Some(*kind);
        }
    }
    options.last().map(|option| option.0)
}

/// Les citernes détruites explosent, et une main de Ressac à portée en paie le prix.
fn explode(
    mut commands: Commands,
    tuning: Res<MonsterTuning>,
    phase: Res<MonsterPhase>,
    space: SpatialQuery,
    mut encounter: ResMut<Encounter>,
    mut wounds: ResMut<Wounds>,
    giants: Query<&Stance, With<Ressac>>,
    players: Query<Target>,
    mut blocks: Query<(Entity, &NetId, &Transform, &mut Block, Option<&mut Health>)>,
    mut breaking: MessageWriter<BlockBroken>,
    mut exploded: MessageWriter<Exploded>,
    mut hurt: MessageWriter<PlayerHurt>,
    mut struck: MessageWriter<GiantStruck>,
) {
    let rules = &tuning.tanker;
    for (entity, id, place, mut block, health) in &mut blocks {
        let Some(mut health) = health else {
            continue;
        };
        // Une citerne écrasée par Ressac explose comme une citerne percée par balle.
        if !block.broken && health.current > 0.0 {
            continue;
        }
        health.current = 0.0;
        block.shatter(entity, *id, place, &mut commands, &mut breaking);
        commands.entity(entity).remove::<Health>();
        let at = place.translation + Vec3::Y * 1.5;
        exploded.write(Exploded { at });
        for (player, position, _, vitals) in &players {
            let distance = block.distance_to(place, position.0.xz());
            // La carcasse elle-même ne protège pas : le rayon part d'au-dessus.
            let covered = obstacle(&space, at + Vec3::Y * 2.5, position.0)
                .is_some_and(|cover| cover != entity);
            if vitals.is_dead() || covered || distance > rules.radius {
                continue;
            }
            hurt.write(PlayerHurt {
                player: *player,
                by: *id,
                amount: rules.damage * (1.0 - 0.6 * distance / rules.radius),
                from: at,
            });
        }
        let Some(stance) = giants.iter().next() else {
            continue;
        };
        let hand = stance
            .hands
            .iter()
            .find(|hand| hand.distance(at) < rules.hand_distance);
        if let Some(hand) = hand.filter(|_| *phase == MonsterPhase::Rampage) {
            let kept = wounds.inflict(rules.wound, &tuning.health);
            wounds.mark(Scar::BrokenCrest);
            encounter.attack = None;
            encounter.reeling = rules.reeling;
            struck.write(GiantStruck {
                at: *hand,
                kept,
                by: None,
            });
        }
    }
}

/// Balles reçues : elles ne comptent que dans des branchies ouvertes.
fn suffer(
    tuning: Res<MonsterTuning>,
    phase: Res<MonsterPhase>,
    mut damage: MessageReader<DamageDealt>,
    parts: Query<(&NetId, &GiantPart)>,
    giants: Query<&Stance, With<Ressac>>,
    mut wounds: ResMut<Wounds>,
    mut struck: MessageWriter<GiantStruck>,
) {
    let open =
        *phase == MonsterPhase::Rampage && giants.iter().any(|stance| stance.gills > GILLS_BARED);
    for hit in damage.read() {
        let Some((_, part)) = parts.iter().find(|(id, _)| **id == hit.target) else {
            continue;
        };
        let mut kept = 0.0;
        if open && matches!(part, GiantPart::Gill(_)) {
            kept = wounds.inflict(hit.amount * tuning.gills.multiplier, &tuning.health);
            // Une moitié d'apparition passée à viser juste lui coûte un œil.
            if wounds.current >= tuning.health.per_appearance * 0.5 && kept > 0.0 {
                wounds.mark(Scar::BlindEye);
            }
        }
        struck.write(GiantStruck {
            at: hit.point,
            kept,
            by: Some(hit.by),
        });
    }
}

/// Ouverture à partir de laquelle une balle atteint la chair.
pub const GILLS_BARED: f32 = 0.5;

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Fait suivre au corps ce que racontent la phase et l'attaque.
fn pose(
    time: Res<Time>,
    tuning: Res<MonsterTuning>,
    level: Res<LevelData>,
    phase: Res<MonsterPhase>,
    players: Query<Target>,
    mut encounter: ResMut<Encounter>,
    mut giants: Query<(&mut Stance, &mut Transform), With<Ressac>>,
    mut steps: MessageWriter<GiantStep>,
) {
    let Some(spec) = encounter.place(&level) else {
        return;
    };
    let dt = time.delta_secs();
    let body = &tuning.body;
    // Les gestes sont décrits face au sud, puis tournés vers là où il regarde.
    let facing = Quat::from_rotation_y(spec.heading.to_radians());
    for (mut stance, mut transform) in &mut giants {
        let elapsed = encounter.elapsed;
        let mut walking = false;
        let mut bow: f32 = 0.12;
        let mut gills = 0.0;
        // Objectif et vitesse (exponentielle, par seconde) de chaque main.
        let mut hands = [None; 2];
        match *phase {
            MonsterPhase::Arrival => {
                let t = smooth(elapsed / body.rise_seconds);
                stance.at.y = (-body.hidden_depth).lerp(-body.wading_depth, t);
                // Il se hisse en s'appuyant sur les ruines du front de mer.
                let rim = Vec3::new(stance.at.x, 0.0, spec.advances.y)
                    + facing * Vec3::new(6.0, 0.0, 21.0);
                hands[1] = Some((rim + Vec3::Y * 16.0 * (1.0 - smooth(elapsed / 0.5)), 12.0));
                bow = 0.75 * (1.0 - smooth((elapsed - 2.2) / 2.0));
            }
            MonsterPhase::Rampage => {
                stance.at.y = -body.wading_depth;
                let goal = spec.advances;
                let path = goal - stance.at.xz();
                let free = encounter.attack.is_none() && encounter.reeling <= 0.0;
                if free && path.length() > 0.3 {
                    walking = true;
                    let step = path.normalize() * body.walk_speed * dt;
                    stance.at += Vec3::new(step.x, 0.0, step.y);
                }
                if encounter.reeling > 0.0 {
                    bow = 0.55 + 0.1 * (elapsed * 2.1).sin();
                    gills = 1.0;
                    hands = [Some((
                        stance.shoulder(0) + facing * Vec3::new(-4.0, -6.0, 12.0),
                        4.0,
                    )); 2];
                    hands[1] = Some((
                        stance.shoulder(1) + facing * Vec3::new(4.0, -6.0, 12.0),
                        4.0,
                    ));
                } else if let Some(attack) = &encounter.attack
                    && let Some(rules) = tuning.attacks.get(&attack.kind)
                {
                    if attack.is_open(rules) {
                        gills = 1.0;
                    }
                    let hand = attack.hand;
                    let now = attack.elapsed;
                    let hold = rules.hold_at(attack.kind);
                    match attack.kind {
                        AttackKind::Blast => {
                            bow = match now {
                                t if t < rules.windup * 0.45 => -0.25,
                                // Pas plus bas : le moindre bus abriterait toute la rue.
                                t if t < hold => 0.66,
                                t if t < hold + rules.hold => 0.6,
                                _ => 0.12,
                            };
                        }
                        AttackKind::Hurl => {
                            // Il ramasse, arme le bras, puis jette à chaque départ.
                            let scoop = stance.hand_rest(hand) + facing * Vec3::Z * 3.0;
                            let high = stance.shoulder(hand) + facing * Vec3::new(0.0, 17.0, -9.0);
                            let thrown = stance.shoulder(hand) + facing * Vec3::new(0.0, 2.0, 30.0);
                            let released = attack
                                .strikes
                                .iter()
                                .any(|s| (0.0..0.35).contains(&(now - s.lands + rules.warning)));
                            hands[hand] = Some(if now < rules.windup - rules.warning - 0.7 {
                                (scoop, 5.0)
                            } else if released {
                                (thrown, 14.0)
                            } else {
                                (high, 6.0)
                            });
                            bow = if released { 0.4 } else { 0.1 };
                        }
                        AttackKind::Slam => {
                            let target = attack.strikes.first();
                            if let Some(strike) = target.filter(|_| now < hold + rules.hold) {
                                let left = strike.lands - now;
                                let raised = strike.at + facing * Vec3::new(0.0, 24.0, -6.0);
                                // La chute est brève : la main doit toucher le sol à l'instant dit.
                                hands[hand] = Some(if left > 0.28 {
                                    (raised, 7.0)
                                } else {
                                    (strike.at, 26.0)
                                });
                                bow = if left > 0.28 { 0.35 } else { 0.85 };
                            } else if now < hold {
                                let high =
                                    stance.shoulder(hand) + facing * Vec3::new(0.0, 12.0, 14.0);
                                hands[hand] = Some((high, 4.0));
                            }
                        }
                    }
                }
            }
            MonsterPhase::Retreat => {
                // Il recule, puis la mer le reprend.
                let t = elapsed / tuning.retreat;
                stance.at.y =
                    (-body.wading_depth).lerp(-body.hidden_depth, smooth(t * 1.35 - 0.35));
                let away = (stance.at.xz() - level.bounds.center()).normalize_or(Vec2::NEG_Y);
                let step = away * body.walk_speed * 2.2 * dt;
                stance.at += Vec3::new(step.x, 0.0, step.y);
                walking = t < 0.6;
                bow = 0.05;
            }
            MonsterPhase::Dormant | MonsterPhase::Omen => {}
        }

        let blowing = matches!(&encounter.attack, Some(a) if a.kind == AttackKind::Blast);
        stance
            .bow
            .smooth_nudge(&bow, if blowing { 3.2 } else { 2.4 }, dt);
        let rate = if gills > stance.gills { 9.0 } else { 4.0 };
        stance.gills.smooth_nudge(&gills, rate, dt);

        // Il suit du corps le premier joueur debout, avec l'inertie de sa masse.
        let prey = players
            .iter()
            .filter(|player| !player.3.is_dead())
            .min_by_key(|player| *player.0);
        if let Some((_, at, ..)) = prey {
            let sight = facing.inverse() * (at.0 - stance.at);
            let toward = f32::atan2(sight.x, sight.z).clamp(-0.4, 0.4);
            // Il souffle de face : de trois quarts, sa gueule serait derrière les façades.
            let blows = (encounter.attack.as_ref()).is_some_and(|a| a.kind == AttackKind::Blast);
            let (turned, rate) = if blows {
                (0.0, 1.6)
            } else {
                (body.turned.to_radians(), 0.7)
            };
            stance
                .yaw
                .smooth_nudge(&(spec.heading.to_radians() + toward + turned), rate, dt);
        }

        if walking {
            let before = encounter.strode / body.step_seconds;
            encounter.strode += dt;
            let after = encounter.strode / body.step_seconds;
            if after.floor() > before.floor() {
                let hand = after as usize % 2;
                steps.write(GiantStep {
                    at: stance.hand_rest(hand),
                });
            }
        }
        for (hand, held) in hands.into_iter().enumerate() {
            let (goal, rate) = held.unwrap_or_else(|| {
                // Une main avance pendant que l'autre porte.
                let stride = encounter.strode / body.step_seconds + hand as f32;
                let lift = if walking {
                    (stride * std::f32::consts::PI).sin().max(0.0) * 4.0
                } else {
                    0.0
                };
                (stance.hand_rest(hand) + Vec3::Y * lift, 3.5)
            });
            stance.hands[hand].smooth_nudge(&goal, rate, dt);
        }
        *transform = stance.body();
    }
}

fn place_parts(
    giants: Query<&Stance, With<Ressac>>,
    mut parts: Query<(&GiantPart, &mut Position)>,
) {
    let Some(stance) = giants.iter().next() else {
        return;
    };
    let torso = stance.torso();
    for (part, mut position) in &mut parts {
        position.0 = match *part {
            GiantPart::Gill(side) => stance.gill(side),
            GiantPart::Hand(side) => stance.hands[side] + Vec3::Y * HAND_RADIUS,
            GiantPart::Hide(index) => torso * HIDE[index].0,
        };
    }
}
