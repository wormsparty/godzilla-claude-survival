//! Mèches souples : cheveux et algues des Noyés. Les os `loose_<nom>_<rang>` des
//! modèles pendent, suivent avec retard et reviennent vers leur place.

use bevy::{platform::collections::HashMap, prelude::*};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct StrandTuning {
    /// Chute, en m/s².
    pub gravity: f32,
    /// Freinage et rappel vers la pose du modèle, par seconde.
    pub drag: f32,
    pub stiffness: f32,
    /// Écart maximal avec cette pose, en degrés : au-delà, la mèche traverserait le corps.
    pub bend: f32,
    /// Volumes du corps que les mèches contournent : deux os, et un rayon autour du segment.
    pub body: Vec<(String, String, f32)>,
}

struct Link {
    bone: Entity,
    rest: Transform,
    length: f32,
    /// Bout de l'os dans le monde, et sa vitesse.
    tip: Vec3,
    speed: Vec3,
}

/// Mèches d'un modèle, sur sa racine.
#[derive(Component)]
pub struct Strands {
    tuning: StrandTuning,
    chains: Vec<Vec<Link>>,
    body: Vec<(Entity, Entity, f32)>,
    settled: bool,
}

/// Écart à partir duquel le modèle a été déplacé, et non marché.
const TELEPORT: f32 = 1.0;
/// Une image trop longue ferait exploser la simulation.
const LONGEST_STEP: f32 = 1.0 / 30.0;
/// Les algues traînent sur le sol au lieu de le traverser.
const FLOOR: f32 = 0.02;

impl Strands {
    pub fn find(
        root: Entity,
        tuning: &StrandTuning,
        children: &Query<&Children>,
        bones: &Query<(&Name, &Transform)>,
    ) -> Self {
        let mut named: HashMap<String, Vec<(usize, Entity, Transform)>> = HashMap::default();
        for bone in children.iter_descendants(root) {
            let Ok((name, rest)) = bones.get(bone) else {
                continue;
            };
            if let Some((chain, rank)) = name
                .strip_prefix("loose_")
                .and_then(|name| name.rsplit_once('_'))
                && let Ok(rank) = rank.parse()
            {
                let links = named.entry(chain.to_owned()).or_default();
                links.push((rank, bone, *rest));
            }
        }
        let chains = named
            .into_values()
            .map(|mut links| {
                links.sort_by_key(|link| link.0);
                (0..links.len())
                    .map(|i| {
                        // L'os suivant commence au bout de celui-ci ; le dernier reprend la
                        // longueur du précédent.
                        let next = links.get(i + 1).or_else(|| links.get(i));
                        Link {
                            bone: links[i].1,
                            rest: links[i].2,
                            length: next.map_or(0.1, |link| link.2.translation.length()),
                            tip: Vec3::ZERO,
                            speed: Vec3::ZERO,
                        }
                    })
                    .collect()
            })
            .collect();
        let named = |wanted: &str| {
            children.iter_descendants(root).find(|bone| {
                bones
                    .get(*bone)
                    .is_ok_and(|(name, _)| name.as_str() == wanted)
            })
        };
        let body = tuning
            .body
            .iter()
            .filter_map(|(from, to, radius)| Some((named(from)?, named(to)?, *radius)))
            .collect();
        Self {
            tuning: tuning.clone(),
            chains,
            body,
            settled: false,
        }
    }
}

pub fn swing_strands(
    time: Res<Time>,
    mut models: Query<(Entity, &mut Strands, &InheritedVisibility)>,
    parents: Query<&ChildOf>,
    mut bones: Query<&mut Transform>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    for (root, mut strands, visible) in &mut models {
        if !visible.get() {
            strands.settled = false;
            continue;
        }
        let place = |of: Entity, bones: &Query<&mut Transform>| {
            std::iter::once(of)
                .chain(parents.iter_ancestors(of))
                .filter_map(|entity| bones.get(entity).ok())
                .fold(Transform::IDENTITY, |below, above| *above * below)
        };
        let body: Vec<_> = strands
            .body
            .iter()
            .map(|(from, to, radius)| {
                let [from, to] = [*from, *to].map(|bone| place(bone, &bones).translation);
                (from, to - from, *radius)
            })
            .collect();
        let floor = place(root, &bones).translation.y + FLOOR;
        let Strands {
            tuning,
            chains,
            settled,
            ..
        } = &mut *strands;
        for chain in chains {
            let Some(anchor) = chain
                .first()
                .and_then(|link| parents.get(link.bone).ok())
                .map(|parent| place(parent.parent(), &bones))
            else {
                continue;
            };
            let mut above = anchor;
            for link in chain {
                let base = above * link.rest;
                let straight = base.rotation * Vec3::Y;
                let goal = base.translation + straight * link.length;
                if !*settled || link.tip.distance(goal) > TELEPORT {
                    (link.tip, link.speed) = (goal, Vec3::ZERO);
                }
                let before = link.tip;
                link.speed.y -= tuning.gravity * dt;
                link.speed *= (-tuning.drag * dt).exp();
                let mut tip = before + link.speed * dt;
                tip = tip.lerp(goal, 1.0 - (-tuning.stiffness * dt).exp());
                tip.y = tip.y.max(floor);
                let toward = (tip - base.translation).normalize_or(straight);
                let turn = Quat::from_rotation_arc(straight, toward);
                let (axis, angle) = turn.to_axis_angle();
                let turn = Quat::from_axis_angle(axis, angle.min(tuning.bend.to_radians()));
                // Le corps passe avant la limite de flexion : mieux vaut un pli qu'une mèche dans le dos.
                let mut tip = base.translation + turn * straight * link.length;
                for (from, axis, radius) in &body {
                    let share = (tip - from).dot(*axis) / axis.length_squared().max(1e-6);
                    let center = from + axis * share.clamp(0.0, 1.0);
                    let out = tip - center;
                    if out.length() < *radius {
                        tip = center + out.normalize_or(straight) * *radius;
                    }
                }
                let toward = (tip - base.translation).normalize_or(straight);
                let turn = Quat::from_rotation_arc(straight, toward);
                link.tip = base.translation + toward * link.length;
                if dt > 1e-5 {
                    link.speed = (link.tip - before) / dt;
                }
                let turned = base.with_rotation(turn * base.rotation);
                if let Ok(mut transform) = bones.get_mut(link.bone) {
                    transform.rotation = above.rotation.inverse() * turned.rotation;
                    transform.translation = link.rest.translation;
                }
                above = turned;
            }
        }
        *settled = true;
    }
}
