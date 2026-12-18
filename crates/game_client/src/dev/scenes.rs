//! Scènes de test, avec des formes provisoires.

use bevy::{
    camera_controller::free_camera::FreeCamera, light::CascadeShadowConfigBuilder, prelude::*,
};
use game_core::{
    AppState,
    inventory::{Inventory, ItemCatalog, ItemKind, Stack},
    level::LevelData,
};
use rand::{Rng, SeedableRng};
use rand_pcg::Pcg32;

use super::{LaunchOptions, range};
use crate::camera::ShoulderCamera;
use crate::monster::body;
use crate::render::{
    InkCamera, InkMaterial, InkParams, InkStyle, PaletteBlend, StyleAssets, WEBGL2,
    ink_material::HatchTexture,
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
    mut blend: ResMut<PaletteBlend>,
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
        "style" => {
            street(&mut stage);
            let giant = Vec3::new(7.0, 0.0, -112.0);
            let stance = body::profile(giant);
            stage.commands.spawn((stance, stance.body()));
            blend.origin = giant + Vec3::Y * 40.0;
            Some(
                Transform::from_xyz(-1.6, 1.75, 9.0)
                    .looking_at(Vec3::new(1.5, 12.0, -40.0), Vec3::Y),
            )
        }
        unknown => {
            error!("scène inconnue : {unknown} (choix : hospital, street, test, style)");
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
        (ItemKind::Knife, 1, 99),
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

/// Scène de M1 : une rue évacuée face à la mer.
fn street(stage: &mut Stage) {
    let mut rng = Pcg32::seed_from_u64(3);
    let cube = stage.meshes.add(Cuboid::default());
    let ground = stage.ink(1.05, 0.0);
    let curb = stage.ink(1.35, 0.0);
    let walls = [
        stage.ink(0.8, 0.0),
        stage.ink(1.05, 0.0),
        stage.ink(1.3, 0.0),
    ];
    let glass = stage.ink(0.25, 0.0);
    let lit = stage.ink(0.5, 1.2);
    let metal = stage.ink(0.5, 0.0);

    let block =
        |commands: &mut Commands, material: &MeshMaterial3d<InkMaterial>, at: Vec3, size: Vec3| {
            commands.spawn((
                Mesh3d(cube.clone()),
                material.clone(),
                Transform::from_translation(at).with_scale(size),
            ));
        };
    let commands = &mut *stage.commands;

    block(
        commands,
        &ground,
        Vec3::new(0.0, -0.5, -150.0),
        Vec3::new(400.0, 1.0, 400.0),
    );
    for side in [-1.0f32, 1.0] {
        block(
            commands,
            &curb,
            Vec3::new(side * 7.0, 0.08, -38.0),
            Vec3::new(3.0, 0.16, 110.0),
        );
        let mut z = 14.0;
        while z > -88.0 {
            let depth = rng.random_range(9.0..15.0f32);
            let floors = rng.random_range(2..=5);
            let height = floors as f32 * 3.4 + 1.2;
            let wall = &walls[rng.random_range(0..walls.len())];
            let center = z - depth / 2.0;
            block(
                commands,
                wall,
                Vec3::new(side * 14.5, height / 2.0, center),
                Vec3::new(12.0, height, depth),
            );
            // Corniche, puis fenêtres légèrement en saillie.
            block(
                commands,
                &curb,
                Vec3::new(side * 14.5, height, center),
                Vec3::new(12.7, 0.5, depth + 0.3),
            );
            let columns = (depth / 2.6) as i32;
            for floor in 0..floors {
                for column in 0..columns {
                    let along = z - (column as f32 + 0.5) * depth / columns as f32;
                    let pane = if rng.random_bool(0.02) { &lit } else { &glass };
                    let at = Vec3::new(side * 8.5, floor as f32 * 3.4 + 2.2, along);
                    block(commands, pane, at, Vec3::new(0.12, 1.8, 1.2));
                    let sill = at - Vec3::Y * 1.0;
                    block(commands, &curb, sill, Vec3::new(0.5, 0.14, 1.5));
                }
            }
            z -= depth + rng.random_range(0.0..2.2);
        }
        // Voitures abandonnées.
        for z in [-6.0, -19.0, -41.0] {
            let at = Vec3::new(side * 4.2, 0.0, z + side * 4.0);
            block(
                commands,
                &walls[1],
                at + Vec3::Y * 0.65,
                Vec3::new(1.8, 0.7, 4.3),
            );
            block(
                commands,
                &glass,
                at + Vec3::new(0.0, 1.25, 0.2),
                Vec3::new(1.5, 0.6, 2.2),
            );
        }
    }
    for (index, z) in [2.0, -16.0, -34.0, -52.0].into_iter().enumerate() {
        let side = if index % 2 == 0 { 1.0 } else { -1.0 };
        let top = Vec3::new(side * 5.8, 6.0, z);
        block(
            commands,
            &metal,
            top - Vec3::Y * 3.0,
            Vec3::new(0.16, 6.0, 0.16),
        );
        block(
            commands,
            &metal,
            top - Vec3::X * side * 0.7,
            Vec3::new(1.5, 0.12, 0.16),
        );
        // Un lampadaire sur deux fonctionne encore.
        if index != 2 {
            let lamp = top - Vec3::new(side * 1.4, 0.15, 0.0);
            block(commands, &lit, lamp, Vec3::new(0.5, 0.12, 0.25));
            commands.spawn((
                PointLight {
                    // Le shader attend une luminosité graphique, pas des lumens.
                    intensity: 1.9 * 4.0 * std::f32::consts::PI,
                    range: 13.0,
                    shadow_maps_enabled: index == 0,
                    ..default()
                },
                Transform::from_translation(lamp - Vec3::Y * 0.3),
            ));
        }
    }

    // Silhouette humaine provisoire, pour donner l'échelle.
    let (coat, skin, hair) = (
        stage.ink(0.75, 0.0),
        stage.ink(1.9, 0.0),
        stage.ink(0.2, 0.0),
    );
    let parts = [
        (
            stage.meshes.add(Capsule3d::new(0.2, 0.42)),
            &coat,
            Vec3::new(0.0, 1.16, 0.0),
        ),
        (
            stage.meshes.add(Capsule3d::new(0.085, 0.68)),
            &hair,
            Vec3::new(-0.11, 0.42, 0.0),
        ),
        (
            stage.meshes.add(Capsule3d::new(0.085, 0.68)),
            &hair,
            Vec3::new(0.11, 0.42, 0.06),
        ),
        (
            stage.meshes.add(Capsule3d::new(0.055, 0.5)),
            &skin,
            Vec3::new(-0.27, 1.1, 0.0),
        ),
        (
            stage.meshes.add(Capsule3d::new(0.055, 0.5)),
            &skin,
            Vec3::new(0.27, 1.1, 0.0),
        ),
        (
            stage.meshes.add(Sphere::new(0.115)),
            &skin,
            Vec3::new(0.0, 1.6, -0.02),
        ),
        (
            stage.meshes.add(Capsule3d::new(0.11, 0.32)),
            &hair,
            Vec3::new(0.0, 1.48, 0.07),
        ),
    ];
    stage
        .commands
        .spawn((Transform::from_xyz(-0.95, 0.0, 3.2), Visibility::default()))
        .with_children(|parent| {
            for (mesh, material, at) in parts {
                parent.spawn((
                    Mesh3d(mesh),
                    material.clone(),
                    Transform::from_translation(at),
                ));
            }
        });
}
