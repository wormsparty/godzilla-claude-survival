//! Ressac provisoire : silhouette de 55 m en formes simples, remplacée par Blender en M6.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::scenes::Stage;

#[derive(Component)]
pub struct Giant;

/// Balancement très lent : la masse se lit dans la durée du geste.
pub fn breathe(time: Res<Time>, mut giants: Query<&mut Transform, With<Giant>>) {
    let t = time.elapsed_secs();
    for mut transform in &mut giants {
        transform.rotation = Quat::from_rotation_y(-1.02 + 0.03 * (t * TAU / 11.0).sin())
            * Quat::from_rotation_z(0.012 * (t * TAU / 7.0).sin());
    }
}

/// Face à +Z, pieds à l'origine.
pub fn spawn(stage: &mut Stage, at: Vec3) {
    let hide = stage.ink(0.62, 0.0);
    let coral = stage.ink(0.9, 0.0);
    let gill = stage.ink(0.5, 1.4);
    let ball = stage.meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(4)
            .unwrap_or_else(|_| Sphere::new(1.0).into()),
    );
    // Lame de corail : cône à quatre faces, aplati à la pose.
    let blade = stage.meshes.add(Cone::new(1.0, 1.0).mesh().resolution(5));

    let mut parts = Vec::new();
    let mut limb = |meshes: &mut Assets<Mesh>, points: &[(Vec3, f32)]| {
        for pair in points.windows(2) {
            let [(a, ra), (b, rb)] = [pair[0], pair[1]];
            let mesh = meshes.add(
                ConicalFrustum {
                    radius_top: rb,
                    radius_bottom: ra,
                    height: a.distance(b),
                }
                .mesh()
                .resolution(20),
            );
            let turn = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize());
            parts.push((
                mesh,
                hide.clone(),
                Transform::from_translation((a + b) / 2.0).with_rotation(turn),
            ));
        }
        for (center, radius) in points {
            parts.push((
                ball.clone(),
                hide.clone(),
                Transform::from_translation(*center).with_scale(Vec3::splat(*radius)),
            ));
        }
    };
    let v = Vec3::new;
    let meshes = &mut *stage.meshes;

    // Dos cassé en arche : le sommet du corps est la bosse, la tête pend en avant, plus bas.
    limb(
        meshes,
        &[
            (v(0.0, 20.0, -9.0), 4.6),
            (v(0.0, 28.5, -8.0), 5.0),
            (v(0.0, 37.0, -3.0), 6.6),
            (v(0.0, 39.0, 4.0), 5.6),
            (v(0.0, 36.0, 11.0), 2.9),
            (v(0.0, 32.0, 16.5), 2.1),
            (v(0.0, 30.5, 19.5), 2.3),
            (v(0.0, 26.0, 27.0), 1.1),
            (v(0.0, 22.5, 31.5), 0.35),
        ],
    );
    // Mâchoire en lame, décollée du museau.
    limb(
        meshes,
        &[
            (v(0.0, 28.8, 18.5), 1.4),
            (v(0.0, 23.0, 23.5), 0.7),
            (v(0.0, 19.8, 26.5), 0.2),
        ],
    );
    for side in [-1.0f32, 1.0] {
        // Bras démesurés : il avance appuyé sur les mains.
        let stride = side * 4.0;
        limb(
            meshes,
            &[
                (v(side * 5.5, 38.0, 1.5), 3.9),
                (v(side * 15.0, 28.0, -1.0 + stride), 2.0),
                (v(side * 13.5, 12.0, 12.0 + stride), 1.5),
                (v(side * 13.0, 3.6, 15.0 + stride), 2.0),
            ],
        );
        for finger in -1..=1 {
            let spread = finger as f32 * 1.7;
            limb(
                meshes,
                &[
                    (v(side * 13.0 + spread, 3.0, 15.5 + stride), 0.9),
                    (v(side * 13.0 + spread * 1.9, 2.2, 19.0 + stride), 0.6),
                    (v(side * 13.0 + spread * 2.1, 0.2, 21.5 + stride), 0.12),
                ],
            );
        }
        // Pattes arrière courtes, pliées à l'envers.
        limb(
            meshes,
            &[
                (v(side * 3.6, 19.5, -9.0), 4.2),
                (v(side * 6.4, 12.0, -3.5 - stride), 2.5),
                (v(side * 6.2, 5.5, -10.0 - stride), 1.5),
                (v(side * 6.6, 1.0, -5.5 - stride), 1.2),
            ],
        );
    }
    // Queue terminée en éventail.
    let tail = [
        (v(0.0, 19.0, -11.0), 3.8),
        (v(-2.0, 12.0, -19.0), 2.7),
        (v(-5.0, 8.0, -29.0), 1.8),
        (v(-8.0, 10.0, -39.0), 1.2),
        (v(-10.0, 15.0, -46.0), 0.8),
    ];
    limb(meshes, &tail);

    let mut plate = |base: Vec3, lean: Quat, size: Vec3| {
        parts.push((
            blade.clone(),
            coral.clone(),
            Transform::from_translation(base + lean * Vec3::Y * size.y * 0.5)
                .with_rotation(lean)
                .with_scale(size),
        ));
    };
    // Crête de corail : chaque tige se divise en rameaux plus fins, penchés vers l'arrière.
    for (index, (at, height, pitch)) in [
        (v(0.0, 42.5, 5.0), 9.0, 0.34f32),
        (v(0.0, 42.5, 0.0), 13.5, 0.06),
        (v(0.0, 40.0, -5.0), 14.0, -0.34),
        (v(0.0, 34.0, -10.0), 12.5, -0.78),
        (v(0.0, 27.0, -12.0), 9.0, -1.12),
        (v(0.0, 20.5, -14.0), 6.0, -1.3),
    ]
    .into_iter()
    .enumerate()
    {
        let roll = 0.16 * (index as f32 * 2.4).sin();
        let stem = Quat::from_rotation_z(roll) * Quat::from_rotation_x(pitch);
        plate(at, stem, v(height * 0.06, height, height * 0.13));
        for branch in 0..4 {
            let b = branch as f32;
            let sign = if branch % 2 == 0 { 1.0 } else { -1.0 };
            let fork = stem
                * Quat::from_rotation_x(sign * (0.62 - b * 0.06))
                * Quat::from_rotation_z(sign * 0.3);
            let length = height * (0.58 - b * 0.09);
            plate(
                at + stem * Vec3::Y * height * (0.16 + b * 0.13),
                fork,
                v(length * 0.07, length, length * 0.13),
            );
        }
    }
    // Éventail caudal, ouvert dans le plan du corps pour se lire de profil.
    for ray in 0..7 {
        let lean = Quat::from_rotation_y(0.2) * Quat::from_rotation_x(-1.75 + ray as f32 * 0.3);
        let length = 14.0 - (ray as f32 - 3.0).abs() * 1.7;
        plate(tail[4].0, lean, v(0.4, length, 1.1));
    }

    // Branchies lumineuses du cou et des flancs, et yeux.
    let mut slit = |at: Vec3, tilt: f32, size: Vec3| {
        parts.push((
            ball.clone(),
            gill.clone(),
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_x(tilt))
                .with_scale(size),
        ));
    };
    for side in [-1.0f32, 1.0] {
        for i in 0..3 {
            let s = i as f32;
            slit(
                v(side * (4.0 - s * 0.75), 37.4 - s * 1.3, 8.0 + s * 2.2),
                0.5,
                v(0.5, 1.7 - s * 0.3, 0.3),
            );
        }
        for i in 0..5 {
            let s = i as f32;
            slit(
                v(side * (6.1 - s * 0.32), 35.5 - s * 1.9, -1.5 - s * 1.35),
                0.35,
                v(0.5, 2.2 - s * 0.2, 0.36),
            );
        }
        slit(v(side * 2.1, 31.0, 20.2), 0.55, v(0.3, 0.28, 0.8));
    }

    stage
        .commands
        .spawn((
            Giant,
            Transform::from_translation(at),
            Visibility::default(),
        ))
        .with_children(|parent| {
            for (mesh, material, transform) in parts {
                parent.spawn((Mesh3d(mesh), material, transform));
            }
        });
}
