//! Salle d'essai jouable : stand de tir, couloir étroit, piliers, marches et rampe.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use game_core::{
    NetId, avian3d::prelude::*, combat::Health, inventory::Inventory, level::GameLayer,
    player::PlayerId,
};

use super::scenes::Stage;
use crate::{input::LocalPlayer, render::InkMaterial};

pub const PLAYER: PlayerId = PlayerId(0);
const HEIGHT: f32 = 3.2;
const TARGET_HEALTH: f32 = 75.0;
/// Temps au sol avant qu'une cible se relève.
const DOWN_SECONDS: f32 = 2.2;

/// Cible articulée au sol. Elle tombe quand sa santé est épuisée, puis se relève.
#[derive(Component)]
pub struct Dummy {
    home: Vec3,
    /// Amplitude et vitesse du va-et-vient.
    sway: (f32, f32),
    down: f32,
    tilt: f32,
}

type Ink = MeshMaterial3d<InkMaterial>;

pub fn spawn(stage: &mut Stage, at: Vec2, kit: Inventory) {
    let cube = stage.meshes.add(Cuboid::default());
    let floor = stage.ink(0.95, 0.0);
    let wall = stage.ink(0.8, 0.0);
    let trim = stage.ink(0.45, 0.0);
    let crate_ink = stage.ink(1.15, 0.0);
    let lamp = stage.ink(0.5, 1.2);
    let target = stage.ink(1.5, 0.12);
    let bullseye = stage.ink(0.1, 0.0);
    let commands = &mut *stage.commands;

    let solid = |commands: &mut Commands, ink: &Ink, center: Vec3, size: Vec3, turn: Quat| {
        commands.spawn((
            Mesh3d(cube.clone()),
            ink.clone(),
            RigidBody::Static,
            Collider::cuboid(1.0, 1.0, 1.0),
            Transform::from_translation(center)
                .with_rotation(turn)
                .with_scale(size),
        ));
    };
    let v = Vec3::new;
    // Murs : centre (x, z) et dimensions (x, z).
    let walls = [
        // Stand : 12 m de large, 22 m de profondeur.
        (0.0, -16.1, 12.4, 0.2),
        (-6.1, -6.0, 0.2, 20.0),
        (6.1, -10.0, 0.2, 12.0),
        (6.1, 1.5, 0.2, 5.0),
        (0.0, 4.1, 12.4, 0.2),
        // Couloir en coude, large de 1,4 m.
        (8.6, -4.1, 4.8, 0.2),
        (7.9, -0.9, 3.4, 0.2),
        (11.1, 1.0, 0.2, 10.0),
        (9.5, 2.5, 0.2, 7.0),
        (10.3, 6.1, 1.8, 0.2),
    ];
    solid(
        commands,
        &floor,
        v(2.5, -0.5, -5.0),
        v(22.0, 1.0, 26.0),
        Quat::IDENTITY,
    );
    for (x, z, width, depth) in walls {
        let size = v(width, HEIGHT, depth);
        solid(commands, &wall, v(x, HEIGHT / 2.0, z), size, Quat::IDENTITY);
        commands.spawn((
            Mesh3d(cube.clone()),
            trim.clone(),
            Transform::from_xyz(x, 0.07, z).with_scale(v(width + 0.04, 0.14, depth + 0.04)),
        ));
    }
    // Linteau de la porte et poutres : la lune entre par le toit ouvert.
    solid(
        commands,
        &wall,
        v(6.1, 2.7, -2.5),
        v(0.2, 1.0, 3.2),
        Quat::IDENTITY,
    );
    for z in [-14.0, -10.5, -7.0, -3.5, 0.0, 3.0] {
        solid(
            commands,
            &trim,
            v(0.0, HEIGHT + 0.1, z),
            v(12.4, 0.25, 0.3),
            Quat::IDENTITY,
        );
    }
    // Le couloir a ses propres poutres, qui portent ses lampes.
    for z in [0.0, 4.6] {
        solid(
            commands,
            &trim,
            v(10.3, HEIGHT + 0.1, z),
            v(1.8, 0.25, 0.3),
            Quat::IDENTITY,
        );
    }
    for (x, z) in [(-2.4, -2.5), (2.4, -2.5), (-2.4, -8.5), (2.4, -8.5)] {
        solid(
            commands,
            &wall,
            v(x, HEIGHT / 2.0, z),
            v(0.5, HEIGHT, 0.5),
            Quat::IDENTITY,
        );
    }
    // Caisses : à hauteur de hanche, puis plus hautes qu'Inès.
    for (x, z, size, turn) in [
        (-4.4, -4.6, 0.95, 0.3),
        (-4.9, -5.9, 1.1, -0.1),
        (4.6, -6.2, 1.0, 0.5),
        (4.7, -11.4, 1.2, 0.0),
    ] {
        let center = v(x, size / 2.0, z);
        solid(
            commands,
            &crate_ink,
            center,
            Vec3::splat(size),
            Quat::from_rotation_y(turn),
        );
    }
    // Marches de 18 cm, puis rampe de 20 degrés.
    for step in 0..4 {
        let rise = 0.18 * (step + 1) as f32;
        solid(
            commands,
            &crate_ink,
            v(-5.2, rise / 2.0, 0.4 + 0.42 * step as f32),
            v(1.6, rise, 0.42),
            Quat::IDENTITY,
        );
    }
    solid(
        commands,
        &crate_ink,
        v(-3.3, 0.22, 1.45),
        v(1.6, 0.2, 2.1),
        Quat::from_rotation_x(-20f32.to_radians()),
    );
    solid(
        commands,
        &crate_ink,
        v(-4.4, 0.36, 3.2),
        v(3.2, 0.72, 1.5),
        Quat::IDENTITY,
    );

    for (x, y, z, power, shadows) in [
        (0.0, 2.9, -10.5, 1.3, true),
        (0.0, 2.9, -3.5, 0.9, false),
        (-4.0, 2.7, 3.0, 0.9, false),
        (10.3, 2.6, 0.0, 1.0, true),
        (10.3, 2.6, 4.6, 0.7, false),
    ] {
        commands.spawn((
            Mesh3d(cube.clone()),
            lamp.clone(),
            Transform::from_xyz(x, y, z).with_scale(v(0.7, 0.05, 0.16)),
        ));
        // Deux tiges la suspendent à la poutre.
        let beam = HEIGHT - 0.025;
        for side in [-0.26, 0.26] {
            commands.spawn((
                Mesh3d(cube.clone()),
                trim.clone(),
                Transform::from_xyz(x + side, (y + beam) / 2.0, z).with_scale(v(
                    0.025,
                    beam - y,
                    0.025,
                )),
            ));
        }
        commands.spawn((
            PointLight {
                intensity: power * 4.0 * PI,
                range: 9.0,
                shadow_maps_enabled: shadows,
                ..default()
            },
            Transform::from_xyz(x, y - 0.2, z),
        ));
    }

    let body = stage.meshes.add(Cuboid::new(0.52, 1.0, 0.06));
    let head = stage.meshes.add(Cylinder::new(0.15, 0.06));
    let ring = stage.meshes.add(Cylinder::new(0.09, 0.07));
    for (index, (x, z, sway)) in [
        (-3.6, -13.5, (0.0, 0.0)),
        (0.0, -14.5, (1.6, 0.9)),
        (3.4, -9.8, (0.0, 0.0)),
        (-0.9, -6.2, (0.0, 0.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let home = v(x, 0.0, z);
        let flat = Quat::from_rotation_x(FRAC_PI_2);
        stage
            .commands
            .spawn((
                Dummy {
                    home,
                    sway,
                    down: 0.0,
                    tilt: 0.0,
                },
                NetId(100 + index as u32),
                Health::full(TARGET_HEALTH),
                RigidBody::Kinematic,
                Collider::compound(vec![
                    (
                        v(0.0, 1.0, 0.0),
                        Quat::IDENTITY,
                        Collider::cuboid(0.52, 1.0, 0.06),
                    ),
                    (v(0.0, 1.66, 0.0), flat, Collider::cylinder(0.15, 0.06)),
                ]),
                CollisionLayers::new(GameLayer::Hostile, LayerMask::ALL),
                Transform::from_translation(home),
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(body.clone()),
                    target.clone(),
                    Transform::from_xyz(0.0, 1.0, 0.0),
                ));
                parent.spawn((
                    Mesh3d(head.clone()),
                    target.clone(),
                    Transform::from_xyz(0.0, 1.66, 0.0).with_rotation(flat),
                ));
                parent.spawn((
                    Mesh3d(ring.clone()),
                    bullseye.clone(),
                    Transform::from_xyz(0.0, 1.2, 0.0).with_rotation(flat),
                ));
                parent.spawn((
                    Mesh3d(cube.clone()),
                    bullseye.clone(),
                    Transform::from_xyz(0.0, 0.25, 0.0).with_scale(v(0.06, 0.5, 0.06)),
                ));
            });
    }

    stage.commands.spawn((
        PLAYER,
        LocalPlayer,
        kit,
        Transform::from_xyz(at.x, 1.05, at.y),
    ));
}

pub fn animate_targets(
    time: Res<Time>,
    mut dummies: Query<(&mut Dummy, &mut Health, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (mut dummy, mut health, mut transform) in &mut dummies {
        let fallen = health.current <= 0.0;
        dummy.down = if fallen { dummy.down + dt } else { 0.0 };
        if dummy.down > DOWN_SECONDS {
            *health = Health::full(TARGET_HEALTH);
        }
        let goal = if fallen { -FRAC_PI_2 * 0.95 } else { 0.0 };
        dummy
            .tilt
            .smooth_nudge(&goal, if fallen { 14.0 } else { 5.0 }, dt);
        let (reach, speed) = dummy.sway;
        let slide = reach * (time.elapsed_secs() * speed).sin();
        transform.translation = dummy.home + Vec3::X * slide;
        transform.rotation = Quat::from_rotation_x(dummy.tilt);
    }
}
