//! Habillage provisoire d'une rue : façades, véhicules, abris, mer. Ce qui se brise a deux
//! versions préparées, intacte et en carcasse.

use std::f32::consts::{PI, TAU};

use bevy::{light::CascadeShadowConfigBuilder, prelude::*};
use game_core::{
    level::{Block, BlockKind, BlockSpec, LevelData},
    monster::{Encounter, MonsterPhase},
};

use crate::render::{InkBatch, InkKit, WEBGL2};

/// Le quai s'arrête ici, au nord.
const SHORE: f32 = -90.0;

type Part = (Vec3, Vec3, Quat, f32, f32);

/// Pièces d'un volume : centre, dimensions, rotation, clarté, lueur. Origine au sol, au centre.
fn parts(kind: BlockKind, s: Vec3, seed: f32) -> Vec<Part> {
    let v = Vec3::new;
    let flat = Quat::IDENTITY;
    let mut parts: Vec<Part> = Vec::new();
    let mut add = |at: Vec3, size: Vec3, ink: f32| parts.push((at, size, flat, ink, 0.0));
    match kind {
        BlockKind::Building => {
            let wall = 0.75 + 0.5 * (seed * 1.3).sin().abs();
            add(v(0.0, s.y / 2.0, 0.0), s, wall);
            add(v(0.0, s.y, 0.0), v(s.x + 0.7, 0.5, s.z + 0.5), 1.35);
            add(v(0.0, 3.9, 0.0), v(s.x + 0.4, 0.25, s.z + 0.3), 1.2);
            facade(&mut parts, s, seed);
        }
        BlockKind::Slab => {
            add(v(0.0, s.y / 2.0, 0.0), s, 1.1);
        }
        BlockKind::Barrier => {
            add(v(0.0, s.y / 2.0, 0.0), v(s.x, s.y, s.z * 0.6), 1.15);
            add(v(0.0, 0.22, 0.0), v(s.x, 0.44, s.z), 1.0);
            for side in [-1.0, 1.0] {
                add(
                    v(side * s.x * 0.25, s.y / 2.0, 0.0),
                    v(0.06, s.y + 0.02, s.z * 0.62),
                    0.2,
                );
            }
        }
        BlockKind::StreetLamp => {
            add(v(0.0, s.y / 2.0, 0.0), s, 0.5);
            add(v(0.0, s.y, 0.75), v(0.16, 0.12, 1.5), 0.5);
            parts.push((v(0.0, s.y - 0.12, 1.4), v(0.25, 0.12, 0.5), flat, 0.5, 1.2));
        }
        BlockKind::Car | BlockKind::Van | BlockKind::Bus => {
            // L'avant regarde le grand axe.
            let (long_x, length, width) = (s.x > s.z, s.x.max(s.z), s.x.min(s.z));
            let turn = if long_x {
                Quat::from_rotation_y(PI / 2.0)
            } else {
                flat
            };
            let mut add = |at: Vec3, size: Vec3, ink: f32, glow: f32| {
                parts.push((turn * at, size, turn, ink, glow));
            };
            let paint = 0.8 + 0.5 * (seed * 2.1).sin().abs();
            let (deck, cabin, shift) = match kind {
                BlockKind::Car => (s.y * 0.58, length * 0.5, 0.2),
                BlockKind::Van => (s.y * 0.5, length * 0.78, 0.45),
                _ => (s.y * 0.45, length * 0.99, 0.0),
            };
            add(
                v(0.0, 0.3 + (deck - 0.3) / 2.0, 0.0),
                v(width, deck - 0.3, length),
                paint,
                0.0,
            );
            let roof = s.y - deck;
            add(
                v(0.0, deck + roof / 2.0, shift),
                v(width * 0.9, roof * 0.98, cabin * 0.96),
                0.15,
                0.0,
            );
            add(
                v(0.0, s.y - 0.05, shift),
                v(width * 0.94, 0.1, cabin),
                paint,
                0.0,
            );
            if kind != BlockKind::Car {
                for post in 0..6 {
                    let along = (post as f32 / 5.0 - 0.5) * cabin * 0.96 + shift;
                    add(
                        v(0.0, deck + roof / 2.0, along),
                        v(width * 0.93, roof, 0.12),
                        paint,
                        0.0,
                    );
                }
            }
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let at = v(x * (width / 2.0 - 0.1), 0.33, z * length * 0.31);
                add(at, v(0.24, 0.66, 0.66), 0.1, 0.0);
            }
            add(
                v(0.0, 0.5, -length / 2.0),
                v(width * 0.98, 0.18, 0.1),
                0.2,
                0.0,
            );
            add(
                v(0.0, 0.5, length / 2.0),
                v(width * 0.98, 0.18, 0.1),
                0.2,
                0.0,
            );
        }
        BlockKind::Tanker => {
            // Cuve claire, cerclée de noir : on doit la repérer de loin.
            let (w, h, l) = (s.x, s.y, s.z);
            let tank = l * 0.68;
            let back = l * 0.14;
            let mut add = |at: Vec3, size: Vec3, ink: f32| parts.push((at, size, flat, ink, 0.0));
            for ring in -1..=1 {
                let at = v(0.0, 1.0 + (h - 1.0) / 2.0, back + ring as f32 * tank * 0.34);
                add(at - Vec3::Y * 0.55, v(w * 0.8, 1.0, 0.22), 0.15);
            }
            add(v(0.0, 0.8, 0.0), v(w * 0.8, 0.3, l), 0.3);
            add(v(0.0, 1.55, -l * 0.4), v(w * 0.95, 1.9, l * 0.18), 0.9);
            add(v(0.0, 1.95, -l * 0.46), v(w * 0.85, 0.7, l * 0.08), 0.12);
            for (x, z) in [-0.38, 0.2, 0.36]
                .iter()
                .flat_map(|z| [(-1.0, *z), (1.0, *z)])
            {
                add(v(x * (w / 2.0 - 0.15), 0.45, z * l), v(0.3, 0.9, 0.9), 0.08);
            }
        }
    }
    parts
}

/// Fenêtres et rebords sur les quatre faces, rez-de-chaussée muré.
fn facade(parts: &mut Vec<Part>, s: Vec3, seed: f32) {
    let floors = ((s.y - 4.2) / 3.3) as i32;
    for (face, width, depth) in [(0, s.x, s.z), (1, s.z, s.x), (2, s.x, s.z), (3, s.z, s.x)] {
        let turn = Quat::from_rotation_y(face as f32 * PI / 2.0);
        let columns = (width / 2.7).max(1.0) as i32;
        for column in 0..columns {
            let along = ((column as f32 + 0.5) / columns as f32 - 0.5) * width;
            for floor in 0..floors {
                let n = (floor * 31 + column * 7 + face * 13) as f32 + seed;
                // Presque toutes éteintes : la ville est évacuée.
                let lit = (n * 12.9898).sin().abs() > 0.994;
                let at = Vec3::new(along, 5.7 + floor as f32 * 3.3, depth / 2.0);
                let pane = Vec3::new(1.2, 1.8, 0.1);
                let (ink, glow) = if lit { (0.5, 1.2) } else { (0.2, 0.0) };
                parts.push((turn * at, pane, turn, ink, glow));
                let sill = Vec3::new(1.5, 0.14, 0.5);
                parts.push((turn * (at - Vec3::Y * 1.0), sill, turn, 1.35, 0.0));
            }
            // Rideaux de fer des commerces.
            let shop = Vec3::new(along, 1.6, depth / 2.0);
            parts.push((turn * shop, Vec3::new(2.1, 2.7, 0.12), turn, 0.45, 0.0));
        }
    }
}

/// Même volume après le passage du monstre.
fn wreck(kind: BlockKind, s: Vec3, seed: f32) -> Vec<Part> {
    let mut pieces = Vec::new();
    let h = |n: f32| ((n * 12.9898 + seed).sin() * 43_758.547).fract().abs();
    if kind == BlockKind::Building {
        // Un long tas de dalles, plus haut aux extrémités : la vue reste ouverte au milieu.
        for index in 0..70 {
            let n = index as f32;
            let x = (h(n) - 0.5) * s.x;
            let edge = (x / (s.x / 2.0)).abs().powi(2);
            let size = Vec3::new(
                1.5 + 3.5 * h(n + 0.1),
                0.5 + h(n + 0.2),
                1.5 + 2.5 * h(n + 0.3),
            );
            let at = Vec3::new(
                x,
                (0.4 + 5.0 * edge) * h(n + 0.4),
                (h(n + 0.5) - 0.5) * s.z * 1.2,
            );
            let turn = Quat::from_euler(EulerRot::YXZ, n, h(n + 0.6) - 0.5, h(n + 0.7) - 0.5);
            pieces.push((at, size, turn, [0.4, 0.8, 1.2][index % 3], 0.0));
        }
        return pieces;
    }
    // Écrasé : mêmes pièces, aplaties et de travers, noircies par le choc.
    let crush = kind.wreck_height();
    for (index, (at, size, turn, ink, _)) in parts(kind, s, seed).into_iter().enumerate() {
        let n = index as f32;
        let tilt = Quat::from_euler(
            EulerRot::YXZ,
            0.2 * (h(n) - 0.5),
            0.0,
            0.3 * (h(n + 0.5) - 0.5),
        );
        pieces.push((
            at * Vec3::new(1.05, crush, 1.0),
            size * Vec3::new(1.05, crush.max(0.4), 1.0),
            tilt * turn,
            ink * 0.45,
            0.0,
        ));
    }
    pieces
}

fn fill(batch: &mut InkBatch, kit: &mut InkKit, place: Transform, parts: Vec<Part>) {
    for (at, size, turn, brightness, glow) in parts {
        let ink = kit.ink((brightness * 10.0).round() / 10.0, glow);
        batch.add(
            &ink,
            size,
            place * Transform::from_translation(at).with_rotation(turn),
        );
    }
}

/// Cuve du camion-citerne, la seule forme ronde de la rue : ses cercles, sombres, la signalent.
fn fill_tank(batch: &mut InkBatch, kit: &mut InkKit, at: Transform, size: Vec3, crush: f32) {
    let radius = (size.y - 1.0) / 2.0;
    let length = size.z * 0.68;
    let squash = Vec3::new(1.15, crush, 1.0);
    let center = Vec3::new(0.0, (1.0 + radius) * crush, size.z * 0.14);
    let place = at * Transform::from_translation(center).with_scale(squash);
    let along = Quat::from_rotation_x(PI / 2.0);
    let drum =
        |radius: f32, length: f32| Cylinder::new(radius, length).mesh().resolution(24).build();
    let pale = kit.ink(if crush < 1.0 { 0.5 } else { 1.9 }, 0.0);
    batch.add_mesh(
        &pale,
        drum(radius, length),
        place * Transform::from_rotation(along),
    );
    let dark = kit.ink(0.1, 0.0);
    for ring in [-0.44, -0.15, 0.15, 0.44] {
        let offset = Transform::from_xyz(0.0, 0.0, ring * length).with_rotation(along);
        batch.add_mesh(&dark, drum(radius + 0.03, 0.2), place * offset);
    }
}

fn place(spec: &BlockSpec) -> Transform {
    let shape = spec.shape();
    Transform::from_xyz(spec.at.x, spec.base, spec.at.y)
        .with_rotation(Quat::from_rotation_y(shape.yaw))
}

fn seed(at: Vec3) -> f32 {
    at.x * 0.7 + at.z * 1.9
}

fn can_break(kind: BlockKind, falls: bool) -> bool {
    falls || kind.is_fragile()
}

/// Sol, mer, lumières et volumes qui ne bougeront jamais.
pub fn build(commands: &mut Commands, kit: &mut InkKit, batch: &mut InkBatch, level: &LevelData) {
    let Some(moon) = kit.style().map(|style| style.moon.direction()) else {
        return;
    };
    for spec in &level.blocks {
        let at = place(spec);
        if !can_break(spec.kind, spec.falls) {
            fill(
                batch,
                kit,
                at,
                parts(spec.kind, spec.size, seed(at.translation)),
            );
        }
        if spec.kind == BlockKind::StreetLamp {
            commands.spawn((
                PointLight {
                    intensity: LAMP_POWER,
                    range: 13.0,
                    ..default()
                },
                Wavering(seed(at.translation)),
                Transform::from_translation(at * Vec3::new(0.0, spec.size.y - 0.4, 1.4)),
            ));
        }
    }
    let v = Vec3::new;
    let south = level.south_shore.unwrap_or(60.0);
    if let Some(shore) = level.south_shore {
        let (sea, quay) = (kit.ink(0.45, 0.0), kit.ink(1.35, 0.0));
        let at = Transform::from_xyz(0.0, -2.2, shore + 500.0);
        batch.add(&sea, v(2400.0, 1.0, 1000.0), at);
        let at = Transform::from_xyz(0.0, 0.15, shore - 0.4);
        batch.add(&quay, v(400.0, 0.5, 0.8), at);
    }
    let (middle, length) = (level.bounds.center().y, level.bounds.1.y - level.bounds.0.y);
    for (at, size, ink) in [
        // Chaussée, trottoirs, quai, mer.
        (
            v(0.0, -0.5, (SHORE + south) / 2.0),
            v(400.0, 1.0, south - SHORE),
            1.05,
        ),
        (v(0.0, -2.2, SHORE - 500.0), v(2400.0, 1.0, 1000.0), 0.45),
        (v(0.0, 0.15, SHORE + 0.4), v(400.0, 0.5, 0.8), 1.35),
    ] {
        let ink = kit.ink(ink, 0.0);
        batch.add(&ink, size, Transform::from_translation(at));
    }
    // Marquage au sol : il donne la perspective de la rue.
    let paint = kit.ink(1.7, 0.0);
    for dash in 0..(length / 5.4) as u32 {
        let at = v(0.0, 0.006, level.bounds.1.y - 2.5 - dash as f32 * 5.4);
        batch.add(&paint, v(0.16, 0.012, 2.4), Transform::from_translation(at));
    }
    let curb = kit.ink(1.35, 0.0);
    for side in [-1.0, 1.0] {
        let at = v(side * 8.1, 0.02, middle);
        batch.add(
            &curb,
            v(1.8, 0.1, length + 2.5),
            Transform::from_translation(at),
        );
    }
    // Enseigne de la station et totem lumineux : le but se voit depuis le départ.
    let exit = level.exit;
    let lit = kit.ink(0.5, 1.2);
    let dark = kit.ink(0.2, 0.0);
    let door = v(exit.1.x + 0.5, 0.0, exit.center().y);
    batch.add(
        &lit,
        v(0.1, 0.4, 2.2),
        Transform::from_translation(door + v(0.06, 2.75, 0.0)),
    );
    let totem = door + v(1.1, 0.0, 3.9);
    batch.add(
        &dark,
        v(0.2, 4.6, 0.2),
        Transform::from_translation(totem + Vec3::Y * 2.3),
    );
    for (offset, size, ink) in [
        (v(0.0, 5.2, 0.0), v(1.5, 1.5, 0.22), &dark),
        (v(0.0, 5.2, 0.0), v(1.3, 1.3, 0.26), &lit),
        (v(-0.36, 5.2, 0.0), v(0.18, 0.9, 0.3), &dark),
        (v(0.36, 5.2, 0.0), v(0.18, 0.9, 0.3), &dark),
        (v(0.0, 5.4, 0.0), v(0.18, 0.5, 0.3), &dark),
        (v(0.0, 5.56, 0.0), v(0.72, 0.18, 0.3), &dark),
    ] {
        batch.add(ink, size, Transform::from_translation(totem + offset));
    }
    // Le reste de la ville, en silhouette.
    let town = kit.ink(0.25, 0.0);
    for index in 0..40 {
        let angle = index as f32 / 40.0 * TAU;
        let wave = (index as f32 * 2.4).sin();
        let far = v(angle.cos(), 0.0, angle.sin()) * (85.0 + 22.0 * wave);
        let at = v(0.0, 0.0, middle) + far;
        // Rien au large : seule la mer, et ce qui en sortira.
        if at.z < SHORE + 8.0 || at.z > south - 8.0 {
            continue;
        }
        let height = 17.0 + 9.0 * (index as f32 * 1.7).sin();
        batch.add(
            &town,
            v(15.0 + 4.0 * wave, height, 13.0),
            Transform::from_translation(at.with_y(height / 2.0))
                .with_rotation(Quat::from_rotation_y(angle)),
        );
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 0.95,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: if WEBGL2 { 1 } else { 4 },
            first_cascade_far_bound: 12.0,
            maximum_distance: if WEBGL2 { 90.0 } else { 190.0 },
            ..default()
        }
        .build(),
        Transform::default().looking_to(-moon, Vec3::Y),
    ));
    // Contre-jour faible du ciel. En WebGL2, il prendrait la place de la lune.
    if !WEBGL2 {
        commands.spawn((
            DirectionalLight {
                illuminance: 0.34,
                ..default()
            },
            Transform::default().looking_to(v(0.8, -0.5, -0.45), Vec3::Y),
        ));
    }
}

const LAMP_POWER: f32 = 1.7 * 4.0 * PI;

/// Réverbère qui faiblit à chaque secousse du présage, puis s'éteint à l'arrivée.
#[derive(Component)]
pub struct Wavering(f32);

pub fn waver(
    time: Res<Time>,
    phase: Res<MonsterPhase>,
    encounter: Res<Encounter>,
    mut lamps: Query<(&Wavering, &mut PointLight)>,
) {
    let t = time.elapsed_secs();
    for (lamp, mut light) in &mut lamps {
        let goal = match *phase {
            MonsterPhase::Omen if encounter.elapsed > 0.4 => {
                // Creux lents, jamais un clignotement rapide.
                0.55 + 0.45 * ((t * 2.2 + lamp.0).sin() * (t * 1.3 + lamp.0 * 2.0).sin())
            }
            // Un sur deux résiste.
            MonsterPhase::Arrival | MonsterPhase::Rampage if lamp.0.sin() > 0.0 => 0.0,
            _ => 1.0,
        };
        light
            .intensity
            .smooth_nudge(&(goal * LAMP_POWER), 5.0, time.delta_secs());
    }
}

/// Version d'un volume : intacte, ou en carcasse.
#[derive(Component)]
pub struct Version {
    wreck: bool,
}

pub fn dress_blocks(
    mut commands: Commands,
    mut kit: InkKit,
    blocks: Query<(Entity, &Block, &Transform), Added<Block>>,
) {
    for (entity, block, at) in &blocks {
        if !can_break(block.kind, block.falls) {
            continue;
        }
        let seed = seed(at.translation);
        for (is_wreck, pieces) in [
            (false, parts(block.kind, block.size, seed)),
            (true, wreck(block.kind, block.size, seed)),
        ] {
            let mut batch = InkBatch::default();
            fill(&mut batch, &mut kit, Transform::IDENTITY, pieces);
            if block.kind == BlockKind::Tanker {
                let crush = if is_wreck {
                    block.kind.wreck_height()
                } else {
                    1.0
                };
                fill_tank(&mut batch, &mut kit, Transform::IDENTITY, block.size, crush);
            }
            let version = commands
                .spawn((
                    Version { wreck: is_wreck },
                    Transform::default(),
                    if is_wreck != block.broken {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    },
                ))
                .with_children(|parent| batch.spawn_under(parent, &mut kit))
                .id();
            commands
                .entity(entity)
                .insert(Visibility::default())
                .add_child(version);
        }
    }
}

pub fn swap_wrecks(
    blocks: Query<(&Block, &Children), Changed<Block>>,
    mut versions: Query<(&Version, &mut Visibility)>,
) {
    for (block, children) in &blocks {
        for child in children {
            if let Ok((version, mut visibility)) = versions.get_mut(*child) {
                visibility.set_if_neq(if version.wreck == block.broken {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
}
