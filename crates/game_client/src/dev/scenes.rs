//! Scènes de test, avec des formes provisoires.

use bevy::{
    camera_controller::free_camera::FreeCamera, light::CascadeShadowConfigBuilder, prelude::*,
};
use game_core::{
    AppState, NetId,
    enemies::{
        EnemyKind, Posture,
        anatomy::{Clip, Moment},
    },
    inventory::{Inventory, ItemCatalog, ItemKind, Stack},
    level::LevelData,
    player::Facing,
};

use super::{LaunchOptions, range};
use crate::camera::ShoulderCamera;
use crate::creatures::Figure;
use crate::render::{
    InkCamera, InkMaterial, InkParams, InkStyle, StyleAssets, WEBGL2, ink_material::HatchTexture,
};

pub struct ScenesPlugin;

impl Plugin for ScenesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::InGame),
            spawn_scene
                .before(super::apply_launch_options)
                .run_if(not(resource_exists::<LevelData>)),
        )
        .add_systems(
            Update,
            range::animate_targets.run_if(in_state(AppState::InGame)),
        );
    }
}

/// Raccourcis pour poser des formes encrées.
pub struct Stage<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    materials: &'a mut Assets<InkMaterial>,
    style: &'a InkStyle,
    hatch: &'a HatchTexture,
}

impl Stage<'_, '_, '_> {
    pub fn ink(&mut self, brightness: f32, glow: f32) -> MeshMaterial3d<InkMaterial> {
        let params = InkParams::new(self.style, brightness).with_glow(glow);
        MeshMaterial3d(self.materials.add(params.material(self.hatch)))
    }
}

fn spawn_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<InkMaterial>>,
    styles: Res<Assets<InkStyle>>,
    assets: Res<StyleAssets>,
    hatch: Res<HatchTexture>,
    options: Res<LaunchOptions>,
    items: Option<Res<ItemCatalog>>,
) {
    let Some(style) = styles.get(&assets.style) else {
        error!("style absent");
        return;
    };
    let mut stage = Stage {
        commands: &mut commands,
        meshes: &mut meshes,
        materials: &mut materials,
        style,
        hatch: &hatch,
    };
    let moon = style.moon.direction();
    let view = match options.scene.as_deref().unwrap_or_default() {
        "test" => {
            range::spawn(&mut stage, options.spawn, range_kit(items.as_deref()));
            None
        }
        "creatures" => {
            creatures(&mut stage);
            Some(Transform::from_xyz(0.0, 2.2, 7.5).looking_at(Vec3::new(0.0, 0.7, 0.0), Vec3::Y))
        }
        unknown => {
            error!("scène inconnue : {unknown} (choix : hospital, test, creatures)");
            Some(Transform::from_xyz(0.0, 2.0, 5.0))
        }
    };

    commands.spawn((
        DirectionalLight {
            illuminance: 0.95,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: if WEBGL2 { 1 } else { 4 },
            first_cascade_far_bound: 12.0,
            maximum_distance: 260.0,
            ..default()
        }
        .build(),
        Transform::default().looking_to(-moon, Vec3::Y),
    ));
    // Contre-jour faible du ciel, pour que les façades ne soient pas toutes noires.
    // En WebGL2, une seconde lumière directionnelle prendrait la place de la lune.
    if !WEBGL2 {
        commands.spawn((
            DirectionalLight {
                illuminance: 0.34,
                ..default()
            },
            Transform::default().looking_to(Vec3::new(0.8, -0.5, -0.45), Vec3::Y),
        ));
    }
    let projection = crate::camera::lens();
    match view {
        Some(mut view) => {
            view.translation += options.camera_offset;
            commands.spawn((InkCamera, FreeCamera::default(), projection, view));
        }
        None if options.camera_offset != Vec3::ZERO => {
            // Vue extérieure, pour inspecter le personnage et ses animations.
            let chest = Vec3::new(options.spawn.x, 1.1, options.spawn.y);
            let view = Transform::from_translation(chest + options.camera_offset)
                .looking_at(chest, Vec3::Y);
            commands.spawn((InkCamera, projection, view));
            let mut unseen = ShoulderCamera::new(range::PLAYER, 0.0);
            unseen.yaw = -options.look.0.to_radians();
            unseen.pitch = options.look.1.to_radians();
            commands.spawn((
                unseen,
                Camera {
                    is_active: false,
                    ..default()
                },
            ));
        }
        None => {
            let mut camera = ShoulderCamera::new(range::PLAYER, 0.0);
            let (right, up) = options.look;
            camera.yaw = -right.to_radians();
            camera.pitch = up.to_radians();
            commands.spawn((camera, projection));
        }
    }
}

/// De quoi essayer toutes les armes au stand.
fn range_kit(items: Option<&ItemCatalog>) -> Inventory {
    let Some(items) = items else {
        return Inventory { slots: Vec::new() };
    };
    let kit = [
        (ItemKind::Pistol, 1, 12),
        (ItemKind::Shotgun, 1, 4),
        (ItemKind::PistolAmmo, 24, 0),
        (ItemKind::PistolAmmo, 24, 0),
        (ItemKind::Shells, 8, 0),
    ]
    .map(|(item, count, charge)| Stack {
        item,
        count,
        charge,
    });
    Inventory::new(items.slots, &kit, items)
}

/// Ennemis immobiles dans toutes leurs poses, pour juger les modèles.
fn creatures(stage: &mut Stage) {
    let floor = stage.ink(0.95, 0.0);
    let slab = stage.meshes.add(Cuboid::new(40.0, 0.2, 30.0));
    let commands = &mut *stage.commands;
    commands.spawn((Mesh3d(slab), floor, Transform::from_xyz(0.0, -0.1, 0.0)));
    commands.spawn((
        PointLight {
            intensity: 1.4 * 4.0 * std::f32::consts::PI,
            range: 16.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-2.0, 4.0, 5.0),
    ));
    use Clip::*;
    use EnemyKind::*;
    for (row, (kind, outfit, poses)) in [
        (
            Drowned,
            0,
            [
                (Idle, 0.3),
                (Walk, 0.2),
                (Attack, 0.35),
                (Attack, 0.7),
                (Stunned, 0.7),
            ],
        ),
        (
            Drowned,
            1,
            [
                (Crawl, 0.4),
                (CrawlAttack, 0.3),
                (Fall, 0.8),
                (Rise, 0.9),
                (Walk, 0.9),
            ],
        ),
        (
            Crawler,
            0,
            [
                (Idle, 0.4),
                (Walk, 0.2),
                (Attack, 0.5),
                (Attack, 0.8),
                (Fall, 0.6),
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        for (column, (clip, at)) in poses.into_iter().enumerate() {
            let x = (column as f32 - 2.0) * 2.0;
            let z = row as f32 * 2.0 - 2.5;
            commands.spawn((
                NetId(outfit),
                Figure(kind),
                Posture::still(Moment {
                    clip,
                    at,
                    rate: 0.0,
                }),
                // De trois quarts, face à la caméra.
                Facing(std::f32::consts::PI - 0.5),
                Transform::from_xyz(x, 0.0, z),
            ));
        }
    }
}
