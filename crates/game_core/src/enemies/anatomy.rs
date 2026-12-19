//! Corps des ennemis : posture jouée, zones de dégâts qui la suivent, et tirs qui les touchent.
//!
//! La simulation choisit l'animation et son avancement, l'affichage les reproduit : la tête que
//! l'on voit est celle que l'on touche.

use std::f32::consts::PI;

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, platform::collections::HashMap, prelude::*};
use serde::{Deserialize, Serialize};

use super::{Body, Brain, Climb, Enemy, EnemyCatalog, EnemyKind, EnemySpec, EnemyState};
use crate::{NetId, combat::Health, level::GameLayer, player::Facing};

/// Repères mesurés sur le modèle, dans l'ordre des fichiers `*.anatomy.ron`.
const LANDMARKS: usize = 15;
const HEAD: usize = 0;
const NECK: usize = 1;
const PELVIS: usize = 2;
/// Premier repère de chaque côté : épaule, coude, main, hanche, genou, pied.
const SIDES: [usize; 2] = [3, 9];

type Landmarks = [Vec3; LANDMARKS];

/// Repères au fil de chaque animation, générés par `tools/blender/creatures.py`.
#[derive(Asset, TypePath, Clone, Debug, Deserialize)]
pub struct Anatomy {
    clips: HashMap<String, Recording>,
}

#[derive(Clone, Debug, Deserialize)]
struct Recording {
    seconds: f32,
    frames: Vec<Landmarks>,
}

impl Anatomy {
    pub fn seconds(&self, clip: Clip) -> f32 {
        self.clips
            .get(clip.name())
            .map_or(1.0, |recording| recording.seconds)
    }

    fn landmarks(&self, clip: Clip, at: f32) -> Option<Landmarks> {
        let recording = self.clips.get(clip.name())?;
        let last = recording.frames.len().checked_sub(1)?;
        let rank = (at / recording.seconds).clamp(0.0, 1.0) * last as f32;
        let low = (rank as usize).min(last);
        let high = (low + 1).min(last);
        let (from, to) = (&recording.frames[low], &recording.frames[high]);
        Some(std::array::from_fn(|i| from[i].lerp(to[i], rank.fract())))
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct Anatomies(pub HashMap<EnemyKind, Anatomy>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Clip {
    #[default]
    Idle,
    Walk,
    Attack,
    Stunned,
    Fall,
    Rise,
    Crawl,
    CrawlAttack,
    /// Mort alors qu'il rampait.
    CrawlFall,
}

impl Clip {
    /// Nom de l'animation dans le modèle.
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Walk => "walk",
            Self::Attack => "attack",
            Self::Stunned => "stunned",
            Self::Fall => "fall",
            Self::Rise => "rise",
            Self::Crawl => "crawl",
            Self::CrawlAttack => "crawl_attack",
            Self::CrawlFall => "crawl_fall",
        }
    }

    fn loops(self) -> bool {
        matches!(self, Self::Idle | Self::Walk | Self::Crawl)
    }

    pub fn of(kind: EnemyKind) -> &'static [Self] {
        const COMMON: usize = 5;
        const ALL: [Clip; 9] = [
            Clip::Idle,
            Clip::Walk,
            Clip::Attack,
            Clip::Stunned,
            Clip::Fall,
            Clip::Rise,
            Clip::Crawl,
            Clip::CrawlAttack,
            Clip::CrawlFall,
        ];
        match kind {
            EnemyKind::Drowned => &ALL,
            EnemyKind::Crawler => &ALL[..COMMON],
        }
    }
}

/// Instant d'une animation, en secondes, et vitesse de lecture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    pub clip: Clip,
    pub at: f32,
    pub rate: f32,
}

/// Animation en cours, fondue avec la précédente.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Posture {
    pub now: Moment,
    pub before: Moment,
    /// Part de l'animation en cours, de 0 à 1.
    pub blend: f32,
    /// Vrai dès la première mise à jour : un corps déjà mort ne rejoue pas sa chute.
    started: bool,
}

impl Default for Posture {
    fn default() -> Self {
        Self {
            now: default(),
            before: default(),
            blend: 1.0,
            started: false,
        }
    }
}

/// Réglages propres à un corps. Distances en mètres.
#[derive(Clone, Debug, Deserialize)]
pub struct BodySpec {
    /// Distance parcourue par cycle de marche, puis de reptation.
    pub stride: f32,
    pub crawl_stride: f32,
    /// Parts de l'animation d'attaque où finissent l'annonce, puis le coup.
    pub attack_marks: (f32, f32),
    pub crawl_attack_marks: (f32, f32),
    /// Durée du fondu entre deux animations.
    pub blend_seconds: f32,
    /// Rayons des zones : crâne, tronc, bras, jambes.
    pub head: f32,
    pub torso: f32,
    pub arm: f32,
    pub leg: f32,
}

impl Posture {
    /// Pose figée, hors de la simulation.
    pub fn still(moment: Moment) -> Self {
        Self {
            now: moment,
            started: true,
            ..default()
        }
    }
}

pub(super) fn pose(
    time: Res<Time>,
    catalog: Res<EnemyCatalog>,
    anatomies: Option<Res<Anatomies>>,
    mut enemies: Query<(&NetId, &Enemy, &Brain, &Body, &LinearVelocity, &mut Posture)>,
) {
    let Some(anatomies) = anatomies else {
        return;
    };
    let dt = time.delta_secs();
    for (id, enemy, brain, body, velocity, mut posture) in &mut enemies {
        let (Some(spec), Some(anatomy)) = (catalog.kinds.get(&enemy.0), anatomies.0.get(&enemy.0))
        else {
            continue;
        };
        let speed = velocity.0.xz().length();
        let clip = wanted(&brain.state, body, speed);
        let seconds = anatomy.seconds(clip);
        if !posture.started {
            // Décalé d'un corps à l'autre, pour qu'ils ne respirent pas ensemble.
            let at = match clip {
                Clip::Fall | Clip::CrawlFall => seconds,
                _ => (id.0 as f32 * 0.37 * seconds) % seconds,
            };
            *posture = Posture {
                now: Moment {
                    clip,
                    at,
                    rate: 0.0,
                },
                started: true,
                ..default()
            };
        } else if posture.now.clip != clip {
            posture.before = posture.now;
            posture.now = Moment {
                clip,
                at: 0.0,
                rate: 0.0,
            };
            posture.blend = 0.0;
        }
        posture.blend = (posture.blend + dt / spec.body.blend_seconds).min(1.0);
        let before = posture.now.at;
        let next = match (&brain.state, clip) {
            (EnemyState::Attack { elapsed, .. }, _) => {
                let marks = if clip == Clip::CrawlAttack {
                    spec.body.crawl_attack_marks
                } else {
                    spec.body.attack_marks
                };
                spec.attack.progress(*elapsed, marks) * seconds
            }
            (EnemyState::Rise { left }, _) => (1.0 - left / spec.rise.stand_seconds) * seconds,
            (_, Clip::Walk) => before + speed / spec.body.stride * seconds * dt,
            (_, Clip::Crawl) => before + speed / spec.body.crawl_stride * seconds * dt,
            _ => before + dt,
        };
        posture.now.rate = (next - before) / dt.max(1e-6);
        posture.now.at = if clip.loops() {
            next % seconds
        } else {
            next.clamp(0.0, seconds)
        };
    }
}

fn wanted(state: &EnemyState, body: &Body, speed: f32) -> Clip {
    match state {
        EnemyState::Down { .. } | EnemyState::Dead if body.crippled => Clip::CrawlFall,
        EnemyState::Down { .. } | EnemyState::Dead => Clip::Fall,
        EnemyState::Rise { .. } => Clip::Rise,
        EnemyState::Attack { .. } if body.crippled => Clip::CrawlAttack,
        EnemyState::Attack { .. } => Clip::Attack,
        _ if body.crippled => Clip::Crawl,
        EnemyState::Stunned { .. } => Clip::Stunned,
        _ if speed > 0.15 => Clip::Walk,
        _ => Clip::Idle,
    }
}

/// Partie du corps touchée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zone {
    Head,
    Torso,
    Arm,
    Leg,
}

/// Volume d'une zone : un segment épaissi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    pub zone: Zone,
    pub from: Vec3,
    pub to: Vec3,
    pub radius: f32,
}

/// Rotation du corps affiché : au plafond, il pend à l'envers.
pub fn attitude(facing: Facing, climb: Climb) -> Quat {
    facing.rotation() * Quat::from_rotation_z(climb.0 * PI)
}

/// Zones d'un corps dans le monde.
pub fn zones(
    spec: &EnemySpec,
    anatomy: &Anatomy,
    posture: &Posture,
    place: Isometry3d,
) -> Option<Vec<Capsule>> {
    let now = anatomy.landmarks(posture.now.clip, posture.now.at)?;
    let before = anatomy
        .landmarks(posture.before.clip, posture.before.at)
        .unwrap_or(now);
    let at = |mark: usize| place * before[mark].lerp(now[mark], posture.blend);
    let sizes = &spec.body;
    let capsule = |zone, from: usize, to: usize, radius| Capsule {
        zone,
        from: at(from),
        to: at(to),
        radius,
    };
    let [left, right] = SIDES;
    // Le tronc s'arrête aux épaules : voûté, il cacherait sinon la tête vue de dos.
    let nape = at(HEAD).lerp(at(NECK), 0.5);
    let chest = at(left).midpoint(at(right));
    let mut found = vec![
        Capsule {
            zone: Zone::Head,
            from: at(HEAD),
            to: nape,
            radius: sizes.head,
        },
        Capsule {
            zone: Zone::Torso,
            from: chest,
            to: at(PELVIS),
            radius: sizes.torso,
        },
        capsule(Zone::Torso, left, right, sizes.torso * 0.55),
        capsule(Zone::Torso, left + 3, right + 3, sizes.torso * 0.7),
    ];
    for side in SIDES {
        found.extend([
            capsule(Zone::Arm, side, side + 1, sizes.arm),
            capsule(Zone::Arm, side + 1, side + 2, sizes.arm),
            capsule(Zone::Leg, side + 3, side + 4, sizes.leg),
            capsule(Zone::Leg, side + 4, side + 5, sizes.leg),
        ]);
    }
    Some(found)
}

impl Capsule {
    /// Distance d'entrée d'un rayon, et normale à cet endroit.
    fn hit(&self, origin: Vec3, direction: Vec3) -> Option<(f32, Vec3)> {
        let axis = self.to - self.from;
        let length = axis.length();
        let sphere = |center: Vec3| {
            let offset = origin - center;
            let along = offset.dot(direction);
            let gap = along * along - offset.length_squared() + self.radius * self.radius;
            (gap >= 0.0).then(|| -along - gap.sqrt())
        };
        let mut found = [sphere(self.from), sphere(self.to)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        if length > 1e-4 {
            // Cylindre infini, puis on ne garde que l'entrée située entre les deux bouts.
            let axis = axis / length;
            let offset = origin - self.from;
            let across = direction - axis * direction.dot(axis);
            let start = offset - axis * offset.dot(axis);
            let a = across.length_squared();
            let b = start.dot(across);
            let gap = b * b - a * (start.length_squared() - self.radius * self.radius);
            if a > 1e-8 && gap >= 0.0 {
                let distance = (-b - gap.sqrt()) / a;
                let along = (offset + direction * distance).dot(axis);
                if (0.0..=length).contains(&along) {
                    found.push(distance);
                }
            }
        }
        let distance = found
            .into_iter()
            .filter(|distance| *distance >= 0.0)
            .min_by(f32::total_cmp)?;
        let point = origin + direction * distance;
        let share = (point - self.from).dot(axis) / axis.length_squared().max(1e-8);
        let center = self.from + axis * share.clamp(0.0, 1.0);
        Some((distance, (point - center).normalize_or(-direction)))
    }
}

/// Ce qu'une balle rencontre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub distance: f32,
    pub normal: Vec3,
    /// Absent pour le décor.
    pub target: Option<NetId>,
    pub zone: Option<Zone>,
}

/// Trajectoire des balles. Le viseur du client suit la même, pour ne pas montrer autre chose que
/// ce qui sera touché.
#[derive(SystemParam)]
pub struct Targets<'w, 's> {
    space: SpatialQuery<'w, 's>,
    catalog: Option<Res<'w, EnemyCatalog>>,
    anatomies: Option<Res<'w, Anatomies>>,
    enemies: Query<
        'w,
        's,
        (
            Entity,
            &'static NetId,
            &'static Enemy,
            &'static Brain,
            &'static Position,
            &'static Facing,
            &'static Climb,
            &'static Posture,
        ),
    >,
    /// Cibles simples, sans zones. Une porte a un identifiant, mais reste un décor.
    others: Query<'w, 's, &'static NetId, (With<Health>, Without<Enemy>)>,
}

impl Targets<'_, '_> {
    pub fn trace(&self, origin: Vec3, direction: Dir3, range: f32, shooter: Entity) -> Option<Hit> {
        // Le volume qui arrête le joueur est plus grossier que le corps : les balles l'ignorent.
        let bodies = self.enemies.iter().map(|enemy| enemy.0);
        let filter = SpatialQueryFilter::from_mask([GameLayer::World, GameLayer::Hostile])
            .with_excluded_entities(bodies.chain([shooter]));
        let mut best = self
            .space
            .cast_ray(origin, direction, range, true, &filter)
            .map(|hit| Hit {
                distance: hit.distance,
                normal: hit.normal,
                target: self.others.get(hit.entity).ok().copied(),
                zone: None,
            });
        let (Some(catalog), Some(anatomies)) = (&self.catalog, &self.anatomies) else {
            return best;
        };
        for (_, id, enemy, brain, position, facing, climb, posture) in &self.enemies {
            let (Some(spec), Some(anatomy)) =
                (catalog.kinds.get(&enemy.0), anatomies.0.get(&enemy.0))
            else {
                continue;
            };
            let path = position.0 - origin;
            let aside = path - *direction * path.dot(*direction);
            // Un corps allongé s'étend à plus d'un mètre de ses pieds.
            if brain.state == EnemyState::Dead || aside.length() > spec.height + 0.6 {
                continue;
            }
            let place = Isometry3d::new(position.0, attitude(*facing, *climb));
            for capsule in zones(spec, anatomy, posture, place).unwrap_or_default() {
                let limit = best.map_or(range, |hit| hit.distance);
                if let Some((distance, normal)) = capsule.hit(origin, *direction)
                    && distance < limit
                {
                    best = Some(Hit {
                        distance,
                        normal,
                        target: Some(*id),
                        zone: Some(capsule.zone),
                    });
                }
            }
        }
        best
    }
}

/// Instant à afficher entre deux pas de simulation.
pub fn shown(moment: &Moment, seconds: f32, ahead: f32) -> f32 {
    let at = moment.at + moment.rate * ahead;
    if moment.clip.loops() {
        at.rem_euclid(seconds)
    } else {
        // Juste avant la fin, sinon certaines lectures reviennent au début.
        at.clamp(0.0, (seconds - 0.001).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anatomy(kind: EnemyKind) -> Anatomy {
        ron::from_str(match kind {
            EnemyKind::Drowned => {
                include_str!("../../../../assets/data/drowned.anatomy.ron")
            }
            EnemyKind::Crawler => {
                include_str!("../../../../assets/data/crawler.anatomy.ron")
            }
        })
        .unwrap()
    }

    fn catalog() -> EnemyCatalog {
        ron::from_str(include_str!("../../../../assets/data/main.enemies.ron")).unwrap()
    }

    #[test]
    fn every_clip_is_recorded() {
        for kind in [EnemyKind::Drowned, EnemyKind::Crawler] {
            let anatomy = anatomy(kind);
            for clip in Clip::of(kind) {
                assert!(
                    anatomy.landmarks(*clip, 0.1).is_some(),
                    "{kind:?} : {}",
                    clip.name()
                );
            }
        }
    }

    /// Une zone qui s'éloignerait de son ennemi serait touchée dans le vide, ou jamais.
    #[test]
    fn zones_stay_on_the_body() {
        for (kind, spec) in &catalog().kinds {
            let anatomy = anatomy(*kind);
            for clip in Clip::of(*kind) {
                for step in 0..=10 {
                    let at = anatomy.seconds(*clip) * step as f32 / 10.0;
                    let posture = Posture {
                        now: Moment {
                            clip: *clip,
                            at,
                            rate: 0.0,
                        },
                        ..default()
                    };
                    let zones = zones(spec, &anatomy, &posture, Isometry3d::IDENTITY).unwrap();
                    for zone in zones {
                        for end in [zone.from, zone.to] {
                            assert!(
                                (-0.3..2.1).contains(&end.y) && end.xz().length() < 1.5,
                                "{kind:?} {clip:?} {step} : {zone:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_ray_enters_a_capsule_by_its_near_side() {
        let capsule = Capsule {
            zone: Zone::Torso,
            from: Vec3::ZERO,
            to: Vec3::Y,
            radius: 0.2,
        };
        let from = Vec3::new(0.0, 0.5, 3.0);
        let (distance, normal) = capsule.hit(from, Vec3::NEG_Z).unwrap();
        assert!((distance - 2.8).abs() < 1e-4 && normal.distance(Vec3::Z) < 1e-4);
        // Bout arrondi, puis à côté.
        assert!(
            capsule
                .hit(Vec3::new(0.0, 1.15, 3.0), Vec3::NEG_Z)
                .is_some()
        );
        assert!(
            capsule
                .hit(Vec3::new(0.0, 1.25, 3.0), Vec3::NEG_Z)
                .is_none()
        );
        assert!(
            capsule
                .hit(Vec3::new(0.25, 0.5, 3.0), Vec3::NEG_Z)
                .is_none()
        );
        assert!(capsule.hit(from, Vec3::Z).is_none(), "derrière le tireur");
    }
}
