//! Effets de tir : flamme, traînée, éclats et trous. Formes opaques encrées, sans transparence.

use std::f32::consts::PI;

use bevy::prelude::*;
use game_core::{AppState, combat::ShotFired};

use super::{InkMaterial, InkParams, InkStyle, StyleAssets, ink_material::HatchTexture};
use crate::animation::{CharacterModel, WeaponMount};

/// Trous de balles conservés à l'écran.
const MAX_HOLES: usize = 48;

pub struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), prepare)
            .add_systems(
                PostUpdate,
                show_shots
                    .after(TransformSystems::Propagate)
                    .run_if(resource_exists::<EffectParts>),
            )
            .add_systems(Update, (fly, expire).run_if(in_state(AppState::InGame)));
    }
}

#[derive(Resource)]
struct EffectParts {
    flame: Handle<Mesh>,
    cube: Handle<Mesh>,
    disc: Handle<Mesh>,
    glow: Handle<InkMaterial>,
    ink: Handle<InkMaterial>,
    dust: Handle<InkMaterial>,
}

#[derive(Component)]
pub struct Lifetime {
    left: f32,
    total: f32,
    shrink: bool,
}

impl Lifetime {
    /// Rétrécit jusqu'à disparaître.
    pub fn fading(seconds: f32) -> Self {
        Self {
            left: seconds,
            total: seconds,
            shrink: true,
        }
    }

    pub fn lasting(seconds: f32) -> Self {
        Self {
            shrink: false,
            ..Self::fading(seconds)
        }
    }
}

/// Morceau qui tombe en tournant.
#[derive(Component)]
pub struct Debris(pub Vec3);

/// Trait ou boule qui file tout droit.
#[derive(Component)]
pub struct Gust(pub Vec3);

#[derive(Component)]
struct BulletHole(u32);

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<InkMaterial>>,
    styles: Res<Assets<InkStyle>>,
    assets: Res<StyleAssets>,
    hatch: Res<HatchTexture>,
) {
    let Some(style) = styles.get(&assets.style) else {
        return;
    };
    let mut ink = |brightness: f32, glow: f32| {
        let params = InkParams::new(style, brightness).with_glow(glow);
        materials.add(params.material(&hatch))
    };
    let parts = EffectParts {
        glow: ink(1.0, 2.0),
        ink: ink(0.0, 0.0),
        dust: ink(1.4, 0.3),
        flame: meshes.add(Cone::new(0.5, 1.0).mesh().resolution(4)),
        cube: meshes.add(Cuboid::default()),
        disc: meshes.add(Circle::new(1.0).mesh().resolution(7)),
    };
    commands.insert_resource(parts);
}

fn show_shots(
    mut commands: Commands,
    parts: Res<EffectParts>,
    mut shots: MessageReader<ShotFired>,
    models: Query<(Entity, &CharacterModel)>,
    players: Query<&game_core::player::PlayerId>,
    mounts: Query<(Entity, &WeaponMount, &GlobalTransform)>,
    parents: Query<&ChildOf>,
    holes: Query<(Entity, &BulletHole)>,
    mut count: Local<u32>,
) {
    for shot in shots.read() {
        *count += 1;
        let seed = *count as f32;
        // L'arme tenue par ce joueur, sinon l'œil.
        let muzzle = mounts
            .iter()
            .find(|(mount, held, _)| {
                **held == WeaponMount::Gun(shot.weapon)
                    && parents.iter_ancestors(*mount).any(|ancestor| {
                        models.get(ancestor).is_ok_and(|(_, model)| {
                            players.get(model.player).is_ok_and(|id| *id == shot.player)
                        })
                    })
            })
            .map_or(shot.origin, |(_, held, mount)| {
                mount.transform_point(held.muzzle())
            });
        let forward = shot.direction;
        let aim = Quat::from_rotation_arc(Vec3::Y, forward);

        let brief = |total: f32, shrink: bool| {
            (
                Lifetime {
                    left: total,
                    total,
                    shrink,
                },
                DespawnOnExit(AppState::InGame),
            )
        };
        for (index, (length, width, lean)) in
            [(0.26, 0.09, 0.0), (0.13, 0.07, 0.8), (0.13, 0.07, -0.8)]
                .into_iter()
                .enumerate()
        {
            let roll = Quat::from_rotation_y(seed * 1.7 + index as f32);
            let turn = aim * roll * Quat::from_rotation_z(lean);
            commands.spawn((
                Mesh3d(parts.flame.clone()),
                MeshMaterial3d(parts.glow.clone()),
                Transform::from_translation(muzzle + turn * Vec3::Y * length * 0.5)
                    .with_rotation(turn)
                    .with_scale(Vec3::new(width, length, width)),
                brief(0.045, false),
            ));
        }
        commands.spawn((
            PointLight {
                intensity: 1.3 * 4.0 * PI,
                range: 7.0,
                ..default()
            },
            Transform::from_translation(muzzle + forward * 0.25),
            brief(0.06, false),
        ));
        // Une gerbe de plombs compte déjà beaucoup d'impacts.
        let pieces = if shot.traces.len() > 1 { 3 } else { 7 };
        for (pellet, trace) in shot.traces.iter().enumerate() {
            let seed = seed + pellet as f32 * 0.7;
            let path = trace.end - muzzle;
            let forward = path.normalize_or(shot.direction);
            if path.length() > 2.5 {
                // Un segment de la trajectoire suffit : l'œil complète le trait.
                let length = (path.length() * 0.45).min(7.0);
                let start = path.length() * 0.3;
                commands.spawn((
                    Mesh3d(parts.cube.clone()),
                    MeshMaterial3d(parts.glow.clone()),
                    Transform::from_translation(muzzle + forward * (start + length * 0.5))
                        .with_rotation(Quat::from_rotation_arc(Vec3::Y, forward))
                        .with_scale(Vec3::new(0.008, length, 0.008)),
                    brief(0.035, false),
                ));
            }

            let Some(impact) = trace.impact else {
                continue;
            };
            let out = Quat::from_rotation_arc(Vec3::Z, impact.normal);
            let on_target = impact.target.is_some();
            for piece in 0..pieces {
                let angle = piece as f32 * 2.4 + seed;
                let spread = Vec3::new(angle.cos(), angle.sin(), 0.0) * (0.5 + 0.13 * piece as f32);
                let velocity = out * (spread + Vec3::Z * (1.4 + 0.3 * (angle * 3.1).sin())) * 1.5;
                let size = 0.018 + 0.012 * (angle * 1.9).sin().abs();
                let material = if on_target { &parts.ink } else { &parts.dust };
                commands.spawn((
                    Mesh3d(parts.cube.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(impact.point + impact.normal * 0.03)
                        .with_rotation(Quat::from_rotation_x(angle))
                        .with_scale(Vec3::splat(size)),
                    Debris(velocity),
                    brief(0.42, true),
                ));
            }
            // Une cible mobile emporterait son trou : seul le décor est marqué.
            if !on_target {
                commands.spawn((
                    Mesh3d(parts.disc.clone()),
                    MeshMaterial3d(parts.ink.clone()),
                    Transform::from_translation(impact.point + impact.normal * 0.004)
                        .with_rotation(out * Quat::from_rotation_z(seed))
                        .with_scale(Vec3::splat(0.032)),
                    BulletHole(*count),
                    DespawnOnExit(AppState::InGame),
                ));
            }
        }
    }
    let excess = holes.iter().len().saturating_sub(MAX_HOLES);
    if excess > 0 {
        let mut oldest: Vec<_> = holes
            .iter()
            .map(|(entity, hole)| (hole.0, entity))
            .collect();
        oldest.sort();
        for (_, entity) in &oldest[..excess] {
            commands.entity(*entity).despawn();
        }
    }
}

fn fly(
    time: Res<Time>,
    mut debris: Query<(&mut Debris, &mut Transform), Without<Gust>>,
    mut gusts: Query<(&Gust, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (gust, mut transform) in &mut gusts {
        transform.translation += gust.0 * dt;
    }
    for (mut piece, mut transform) in &mut debris {
        piece.0.y -= 9.8 * dt;
        transform.translation += piece.0 * dt;
        transform.rotate_x(12.0 * dt);
    }
}

fn expire(
    time: Res<Time>,
    mut commands: Commands,
    mut effects: Query<(Entity, &mut Lifetime, &mut Transform)>,
) {
    for (entity, mut life, mut transform) in &mut effects {
        let before = life.left;
        life.left -= time.delta_secs();
        if life.left <= 0.0 {
            commands.entity(entity).despawn();
        } else if life.shrink {
            let share = |left: f32| (left / life.total).sqrt();
            transform.scale *= share(life.left) / share(before);
        }
    }
}
