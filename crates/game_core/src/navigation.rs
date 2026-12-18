//! Chemins des ennemis. Un maillage par façon de franchir les portes, refait quand l'une change.

use std::f32::consts::TAU;

use bevy::prelude::*;
use vleue_navigator::NavMesh;

use crate::level::{Door, LevelData, Shape, safe_door};

/// Rayon d'un ennemi, ajouté autour de chaque obstacle.
const AGENT_RADIUS: f32 = 0.33;
/// Un corps collé à un mur est hors du maillage : distances où chercher un point praticable.
const SNAP: [f32; 4] = [0.05, 0.15, 0.3, 0.5];

#[derive(Resource)]
pub struct Navigation {
    /// Passe les portes fermées mais non verrouillées, en les poussant.
    pub pusher: NavMesh,
    /// Arrêté par toute porte fermée.
    pub crawler: NavMesh,
}

impl Navigation {
    pub fn new<'a>(
        level: &LevelData,
        doors: impl Iterator<Item = (&'a Transform, &'a Door)>,
    ) -> Self {
        let solid: Vec<Vec<Vec2>> = level
            .shapes()
            .iter()
            .filter(|shape| shape.center.y - shape.size.y / 2.0 < 1.0)
            .map(outline)
            .collect();
        let (mut pusher, mut crawler) = (solid.clone(), solid);
        for (transform, door) in doors {
            let shape = Shape {
                center: transform.translation,
                size: Vec3::new(door.width, 2.0, 0.1),
                yaw: transform.rotation.to_euler(EulerRot::YXZ).0,
            };
            let forbidden = safe_door(level, transform.translation) || door.is_barred();
            if forbidden {
                pusher.push(outline(&shape));
            }
            if forbidden || !door.open {
                crawler.push(outline(&shape));
            }
        }
        let area = level.bounds.shrink(AGENT_RADIUS);
        let edges = area.corners().to_vec();
        Self {
            pusher: build(edges.clone(), pusher),
            crawler: build(edges, crawler),
        }
    }
}

fn build(edges: Vec<Vec2>, obstacles: Vec<Vec<Vec2>>) -> NavMesh {
    let mut mesh = NavMesh::from_edge_and_obstacles(edges, obstacles);
    // Avec la tolérance d'origine, un point hors du maillage est dit praticable, mais aucun
    // chemin n'en part.
    mesh.set_search_delta(1e-4);
    mesh
}

/// Vrai si un corps peut se tenir ici. Les chemins frôlent les angles : on tolère quelques cm.
pub fn is_free(mesh: &NavMesh, at: Vec2) -> bool {
    mesh.is_in_mesh(at)
        || (0..8)
            .any(|step| mesh.is_in_mesh(at + Vec2::from_angle(step as f32 * TAU / 8.0) * SNAP[0]))
}

/// Point praticable le plus proche. La recherche intégrée au maillage échoue au ras des angles.
fn snap(mesh: &NavMesh, at: Vec2) -> Option<Vec2> {
    if mesh.is_in_mesh(at) {
        return Some(at);
    }
    SNAP.iter().find_map(|radius| {
        (0..12)
            .map(|step| at + Vec2::from_angle(step as f32 * TAU / 12.0) * *radius)
            .find(|near| mesh.is_in_mesh(*near))
    })
}

/// Étapes de `from` à `to`, arrivée comprise.
pub fn path(mesh: &NavMesh, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
    let (start, end) = (snap(mesh, from)?, snap(mesh, to)?);
    let mut steps = mesh.path(start, end)?.path;
    if start != from {
        steps.insert(0, start);
    }
    Some(steps)
}

/// Emprise au sol élargie du rayon des ennemis.
fn outline(shape: &Shape) -> Vec<Vec2> {
    let half = shape.size.xz() / 2.0 + AGENT_RADIUS;
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .map(|(x, z)| {
            let corner = Quat::from_rotation_y(shape.yaw) * Vec3::new(x * half.x, 0.0, z * half.y);
            (shape.center + corner).xz()
        })
        .collect()
}

/// Refait les maillages dès qu'une porte change d'état.
pub fn rebuild(
    mut commands: Commands,
    level: Res<LevelData>,
    changed: Query<(), Changed<Door>>,
    doors: Query<(&Transform, &Door)>,
) {
    if !changed.is_empty() {
        commands.insert_resource(Navigation::new(&level, doors.iter()));
    }
}
