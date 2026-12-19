//! Habillage du niveau : murs, portes, meubles, objets, lampes, lampe torche.

use std::f32::consts::{PI, TAU};

use bevy::{
    light::{CascadeShadowConfigBuilder, NotShadowCaster},
    prelude::*,
};
use game_core::{
    AppState,
    interaction::Pickup,
    inventory::ItemKind,
    level::{Ajar, Door, LevelData, LevelSystems, Lock, PropKind, PropSpec, safe_door},
    player::{Facing, Lamp, PlayerId, PlayerTuning, Vitals},
    save::PendingRestore,
};

use crate::{
    camera::{CameraSystems, ShoulderCamera},
    dev::LaunchOptions,
    input::LocalPlayer,
    render::{InkBatch, InkKit, WEBGL2},
};

pub struct ClientLevelPlugin;

/// Joueur de cette machine. En coop, l'hôte attribuera les numéros.
pub const LOCAL_PLAYER: PlayerId = PlayerId(0);

impl Plugin for ClientLevelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::InGame),
            (
                start_player.run_if(not(resource_exists::<PendingRestore>)),
                build_scenery,
            )
                .after(LevelSystems::Populate)
                .run_if(resource_exists::<LevelData>),
        )
        .add_systems(
            Update,
            (
                adopt_player,
                (dress_doors, dress_pickups),
                (swing_doors, flicker, choose_shadows),
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            aim_lamps
                .after(CameraSystems)
                .run_if(in_state(AppState::InGame))
                .run_if(resource_exists::<PlayerTuning>),
        )
        .add_systems(OnExit(AppState::InGame), clear_world);
    }
}

/// Retire tout ce que la partie a posé dans le monde, scènes de test comprises.
fn clear_world(
    mut commands: Commands,
    roots: Query<
        Entity,
        (
            With<Transform>,
            Without<ChildOf>,
            Without<DespawnOnExit<AppState>>,
        ),
    >,
) {
    for entity in &roots {
        commands.entity(entity).try_despawn();
    }
}

fn start_player(
    mut commands: Commands,
    level: Res<LevelData>,
    tuning: Res<PlayerTuning>,
    options: Res<LaunchOptions>,
) {
    let mut at = level.start.at;
    if options.spawn != Vec2::ZERO {
        at = options.spawn;
    }
    commands.spawn((
        LOCAL_PLAYER,
        Facing(level.start.yaw.to_radians()),
        Transform::from_xyz(at.x, tuning.body.center_height(), at.y),
        DespawnOnExit(AppState::InGame),
    ));
}

/// Branche la caméra, les touches et la lampe sur le joueur, neuf ou restauré.
fn adopt_player(
    mut commands: Commands,
    level: Option<Res<LevelData>>,
    options: Res<LaunchOptions>,
    players: Query<(Entity, &PlayerId, &Facing), Added<PlayerId>>,
) {
    for (entity, id, facing) in &players {
        commands.spawn((
            PlayerLamp(*id),
            SpotLight {
                intensity: 1.05 * 4.0 * PI,
                range: 15.0,
                inner_angle: 0.24,
                outer_angle: 0.42,
                shadow_maps_enabled: true,
                ..default()
            },
            Transform::default(),
        ));
        if *id != LOCAL_PLAYER || level.is_none() {
            continue;
        }
        commands.entity(entity).insert(LocalPlayer);
        let (right, up) = options.look;
        let mut camera = ShoulderCamera::new(*id, facing.0 - right.to_radians());
        camera.pitch = up.to_radians();
        commands.spawn((camera, crate::camera::lens()));
    }
}

#[derive(Component)]
struct PlayerLamp(PlayerId);

/// La lampe suit le regard : celui de la caméra pour le joueur local, sinon celui du corps.
fn aim_lamps(
    tuning: Res<PlayerTuning>,
    players: Query<(&PlayerId, &Transform, &Facing, &Lamp, &Vitals)>,
    cameras: Query<(&ShoulderCamera, &Transform), Without<PlayerLamp>>,
    mut lamps: Query<
        (&PlayerLamp, &mut Transform, &mut Visibility),
        (Without<PlayerId>, Without<ShoulderCamera>),
    >,
) {
    for (lamp, mut light, mut visibility) in &mut lamps {
        let Some((id, body, facing, on, vitals)) = players.iter().find(|p| *p.0 == lamp.0) else {
            continue;
        };
        let camera = cameras.iter().find(|(camera, _)| camera.target == *id);
        let sight = camera.map_or(facing.rotation() * Vec3::NEG_Z, |(camera, _)| {
            *camera.direction()
        });
        let turn = Quat::from_rotation_y(Facing::yaw_of(sight));
        // Accrochée à l'épaule gauche, devant le corps pour ne pas être masquée par lui.
        let at = tuning.body.feet(body.translation) + turn * Vec3::new(-0.2, 1.36, -0.34);
        // En visant, le faisceau converge sur le viseur : sinon il éclaire à côté de la cible.
        let beam = camera.map_or(sight, |(camera, view)| {
            let onto = (camera.focus_point(view) - at).normalize_or(sight);
            sight.lerp(onto, camera.aim_blend)
        });
        *light = Transform::from_translation(at).looking_to(beam, Vec3::Y);
        visibility.set_if_neq(if on.0 && !vitals.is_dead() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

/// Lampe dont l'ombre compte. Seules les plus proches la calculent, car chacune redessine
/// le décor six fois.
#[derive(Component)]
struct CastsShadows;

const SHADOWED_LAMPS: usize = if WEBGL2 { 1 } else { 2 };

fn choose_shadows(
    cameras: Query<&GlobalTransform, With<ShoulderCamera>>,
    mut lamps: Query<(Entity, &GlobalTransform, &mut PointLight), With<CastsShadows>>,
) {
    let Some(eye) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    let mut near: Vec<(f32, Entity)> = lamps
        .iter()
        .map(|(entity, at, _)| (at.translation().distance_squared(eye), entity))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(SHADOWED_LAMPS);
    for (entity, _, mut light) in &mut lamps {
        let wanted = near.iter().any(|(_, chosen)| *chosen == entity);
        if light.shadow_maps_enabled != wanted {
            light.shadow_maps_enabled = wanted;
        }
    }
}

#[derive(Component)]
struct Flicker {
    power: f32,
    seed: f32,
}

fn flicker(time: Res<Time>, mut lamps: Query<(&Flicker, &mut PointLight)>) {
    for (lamp, mut light) in &mut lamps {
        // Creux lents et irréguliers : jamais de clignotement rapide répété.
        let t = time.elapsed_secs() * 0.9 + lamp.seed;
        let dip = ((t * 1.3).sin() * (t * 0.71).sin() * (t * 2.3).sin()).max(0.0);
        light.intensity = lamp.power * (1.0 - 0.75 * dip) * 4.0 * PI;
    }
}

/// Hauteur de l'étage au-dessus de la rue.
const STREET_DEPTH: f32 = 14.0;

fn build_scenery(mut commands: Commands, level: Res<LevelData>, mut kit: InkKit) {
    let Some(moon) = kit.style().map(|style| style.moon.direction()) else {
        error!("style absent");
        return;
    };
    let mut batch = InkBatch::default();
    let mut block = |at: Vec3, size: Vec3, yaw: f32, ink: &_| {
        let turn = Quat::from_rotation_y(yaw);
        batch.add(
            ink,
            size,
            Transform::from_translation(at).with_rotation(turn),
        );
    };
    let (wall, trim, floor, ceiling) = (
        kit.ink(0.85, 0.0),
        kit.ink(0.4, 0.0),
        kit.ink(0.95, 0.0),
        kit.ink(0.6, 0.0),
    );
    for shape in level.wall_shapes() {
        block(shape.center, shape.size, 0.0, &wall);
        // Plinthe. Une bande à hauteur de main traversait le bas de l'image en visant l'horizon.
        let low = shape.center.y - shape.size.y / 2.0;
        if low < 0.01 && shape.size.y > 0.17 {
            let grown = Vec3::new(shape.size.x + 0.03, 0.14, shape.size.z + 0.03);
            let at = Vec3::new(shape.center.x, 0.07, shape.center.z);
            block(at, grown, 0.0, &trim);
        }
    }
    let (middle, extent) = (level.bounds.center(), level.bounds.1 - level.bounds.0);
    let slab = Vec3::new(extent.x + 0.4, 0.2, extent.y + 0.4);
    for (y, ink) in [(-0.1, floor), (level.height + 0.1, ceiling)] {
        let at = Vec3::new(middle.x, y, middle.y);
        block(at, slab, 0.0, &ink);
    }
    // Montants des fenêtres.
    for (at, width) in &level.windows {
        let yaw = level.wall_yaw(*at);
        let turn = Quat::from_rotation_y(yaw);
        for (offset, size) in [
            (Vec3::Y * 1.65, Vec3::new(0.05, 1.3, 0.06)),
            (Vec3::Y * 1.0, Vec3::new(*width, 0.06, 0.28)),
        ] {
            let at = Vec3::new(at.x, 0.0, at.y) + turn * offset;
            block(at, size, yaw, &trim);
        }
    }

    let lit = kit.ink(0.5, 1.2);
    for (index, lamp) in level.lamps.iter().enumerate() {
        let at = Vec3::new(lamp.at.x, level.height - 0.06, lamp.at.y);
        let size = Vec3::new(1.1, 0.08, 0.22);
        block(at, size, 0.0, &lit);
        let mut light = commands.spawn((
            PointLight {
                intensity: lamp.power * 4.0 * PI,
                range: 8.5,
                ..default()
            },
            Transform::from_translation(at - Vec3::Y * 0.35),
        ));
        if lamp.shadows {
            light.insert(CastsShadows);
        }
        if lamp.flicker {
            light.insert(Flicker {
                power: lamp.power,
                seed: index as f32 * 7.3,
            });
        }
    }
    for prop in &level.props {
        add_prop(&mut batch, &mut kit, prop);
    }
    // Les boîtes suivantes partent dans le même lot.
    let mut block = |at: Vec3, size: Vec3, yaw: f32, ink: &_| {
        let turn = Quat::from_rotation_y(yaw);
        batch.add(
            ink,
            size,
            Transform::from_translation(at).with_rotation(turn),
        );
    };
    // Panneau de sortie au-dessus de l'escalier.
    let exit = level.exit.center();
    let sign = Vec3::new(exit.x, 2.45, level.exit.0.y + 0.15);
    let glow = kit.ink(0.5, 1.2);
    block(sign, Vec3::new(1.2, 0.35, 0.08), 0.0, &glow);

    // Seule la lune entre par les fenêtres : pas de contre-jour sans ombre à l'intérieur.
    commands.spawn((
        DirectionalLight {
            illuminance: 0.95,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            // Une cascade unique couvre toute la distance : sinon la lune traverserait les murs.
            num_cascades: if WEBGL2 { 1 } else { 3 },
            first_cascade_far_bound: 9.0,
            maximum_distance: 50.0,
            ..default()
        }
        .build(),
        Transform::default().looking_to(-moon, Vec3::Y),
    ));
    // La ville, en silhouette derrière les fenêtres.
    let town = kit.ink(0.25, 0.0);
    // Deux rangées : la seconde bouche les trous de la première. (nombre, distance, hauteur)
    for (count, distance, tall) in [(22, 70.0, 13.0), (34, 125.0, 22.0)] {
        for index in 0..count {
            let angle = index as f32 / count as f32 * TAU;
            let wave = (index as f32 * 2.4).sin();
            let far = Vec3::new(angle.cos(), 0.0, angle.sin()) * (distance + 12.0 * wave);
            let height = tall + 8.0 * (index as f32 * 1.7).sin();
            let at = Vec3::new(middle.x, height / 2.0 - STREET_DEPTH, middle.y) + far;
            let size = Vec3::new(13.0 + 4.0 * wave, height, 12.0);
            block(at, size, angle, &town);
        }
    }
    // Le sol de la rue, jusqu'à l'horizon : sans lui, les immeubles flottent dans le ciel.
    let street = kit.ink(1.0, 0.0);
    block(
        Vec3::new(middle.x, -STREET_DEPTH - 0.5, middle.y),
        Vec3::new(1600.0, 1.0, 1600.0),
        0.0,
        &street,
    );
    batch.spawn(&mut commands, &mut kit);
}

/// Meuble fait de quelques boîtes, dans les dimensions qui comptent pour la simulation.
fn add_prop(batch: &mut InkBatch, kit: &mut InkKit, prop: &PropSpec) {
    let s = prop.size;
    let v = Vec3::new;
    let (light, mid, dark) = (1.35, 0.8, 0.35);
    // (centre, dimensions, clarté)
    let mut parts: Vec<(Vec3, Vec3, f32)> = Vec::new();
    let mut legs = |height: f32, clearance: f32| {
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let at = v(
                x * (s.x / 2.0 - 0.05),
                clearance + height / 2.0,
                z * (s.z / 2.0 - 0.05),
            );
            parts.push((at, v(0.05, height, 0.05), dark));
        }
    };
    match prop.kind {
        PropKind::Bed | PropKind::Gurney => {
            legs(s.y * 0.55, 0.0);
            let long_x = s.x > s.z;
            parts.push((v(0.0, s.y * 0.62, 0.0), v(s.x, 0.08, s.z), dark));
            parts.push((
                v(0.0, s.y * 0.78, 0.0),
                v(s.x * 0.94, 0.16, s.z * 0.94),
                light,
            ));
            let (head, pillow, end) = if long_x {
                (
                    v(-s.x * 0.36, 0.0, 0.0),
                    v(0.34, 0.1, s.z * 0.7),
                    v(0.05, 0.5, s.z),
                )
            } else {
                (
                    v(0.0, 0.0, -s.z * 0.36),
                    v(s.x * 0.7, 0.1, 0.34),
                    v(s.x, 0.5, 0.05),
                )
            };
            parts.push((head + Vec3::Y * (s.y * 0.78 + 0.12), pillow, 1.6));
            if prop.kind == PropKind::Bed {
                parts.push((head * 1.36 + Vec3::Y * s.y, end, mid));
            }
        }
        PropKind::Table => {
            legs(s.y - 0.06, 0.0);
            parts.push((v(0.0, s.y - 0.03, 0.0), v(s.x, 0.06, s.z), 1.1));
        }
        PropKind::Counter => {
            parts.push((
                v(0.0, s.y / 2.0 - 0.04, 0.0),
                v(s.x * 0.94, s.y - 0.08, s.z * 0.92),
                mid,
            ));
            parts.push((v(0.0, s.y - 0.03, 0.0), v(s.x, 0.06, s.z), 1.2));
        }
        PropKind::Shelf => {
            let long_x = s.x > s.z;
            for level in 0..5 {
                let y = 0.06 + (s.y - 0.1) * level as f32 / 4.0;
                parts.push((v(0.0, y, 0.0), v(s.x, 0.05, s.z), mid));
                // Boîtes et dossiers, en désordre mais toujours le même.
                for item in 0..5 {
                    let seed = (level * 7 + item * 3) as f32 + prop.at.x * 1.7;
                    if level == 4 || seed.sin() < -0.35 {
                        continue;
                    }
                    let along = (item as f32 / 4.0 - 0.5) * 0.8;
                    let height = 0.16 + 0.1 * (seed * 1.9).sin().abs();
                    let at = y + 0.03 + height / 2.0;
                    let (place, size) = if long_x {
                        (v(along * s.x, at, 0.0), v(s.x * 0.13, height, s.z * 0.7))
                    } else {
                        (v(0.0, at, along * s.z), v(s.x * 0.7, height, s.z * 0.13))
                    };
                    parts.push((place, size, 0.7 + 0.5 * (seed * 2.7).sin().abs()));
                }
            }
            for side in [-1.0, 1.0] {
                let (at, size) = if long_x {
                    (v(side * s.x / 2.0, s.y / 2.0, 0.0), v(0.04, s.y, s.z))
                } else {
                    (v(0.0, s.y / 2.0, side * s.z / 2.0), v(s.x, s.y, 0.04))
                };
                parts.push((at, size, mid));
            }
        }
        PropKind::Locker => parts.push((v(0.0, s.y / 2.0, 0.0), s, mid)),
        PropKind::Chair => {
            legs(0.44, 0.0);
            parts.push((v(0.0, 0.46, 0.0), v(s.x * 0.95, 0.06, s.z * 0.95), mid));
            parts.push((v(0.0, 0.72, s.z * 0.44), v(s.x * 0.9, 0.4, 0.05), mid));
        }
        PropKind::Rubble => {
            for piece in 0..7 {
                let a = piece as f32 * 2.4;
                let size = 0.3 + 0.25 * (a * 1.3).sin().abs();
                let at = v(
                    a.cos() * s.x * 0.28,
                    size * 0.3 + 0.07 * piece as f32,
                    a.sin() * s.z * 0.28,
                );
                parts.push((
                    at,
                    v(size * 1.5, size * 0.8, size),
                    0.7 + 0.1 * piece as f32,
                ));
            }
        }
    }
    let tumbled = prop.kind == PropKind::Rubble;
    let place = Transform::from_xyz(prop.at.x, 0.0, prop.at.y)
        .with_rotation(Quat::from_rotation_y(prop.yaw.to_radians()));
    for (index, (at, size, brightness)) in parts.into_iter().enumerate() {
        let a = index as f32 * 1.9;
        let turn = if tumbled {
            Quat::from_euler(EulerRot::YXZ, a, 0.5 * a.sin(), 0.4 * a.cos())
        } else {
            Quat::IDENTITY
        };
        // Peu de clartés différentes, donc peu de matériaux et de maillages.
        let ink = kit.ink((brightness * 10.0).round() / 10.0, 0.0);
        batch.add(
            &ink,
            size,
            place * Transform::from_translation(at).with_rotation(turn),
        );
    }
}

/// Battant d'une porte, articulé sur un côté.
#[derive(Component)]
struct Leaf {
    door: Entity,
    /// Ouverture affichée : la simulation avance à 60 Hz, on la lisse.
    shown: f32,
}

/// Voyant de la serrure : clair quand elle est libre.
#[derive(Component)]
struct LockLight(Entity);

fn dress_doors(
    mut commands: Commands,
    level: Option<Res<LevelData>>,
    mut kit: InkKit,
    doors: Query<(Entity, &Door, &Transform), Added<Door>>,
) {
    const HEIGHT: f32 = 2.13;
    for (entity, door, transform) in &doors {
        let safe = level
            .as_ref()
            .is_some_and(|level| safe_door(level, transform.translation));
        // La porte d'une salle sûre est claire : on la reconnaît du bout du couloir.
        let panel = kit.ink(if safe { 2.1 } else { 1.05 }, 0.0);
        let (dark, glass) = (kit.ink(0.3, 0.0), kit.ink(0.15, 0.0));
        let width = door.width - 0.04;
        commands
            .entity(entity)
            .insert(Visibility::default())
            .with_children(|parent| {
                let mut frame = InkBatch::default();
                let lintel = Vec3::new(door.width + 0.15, 0.09, 0.26);
                frame.add(&dark, lintel, Transform::from_xyz(0.0, HEIGHT + 0.06, 0.0));
                for side in [-1.0, 1.0] {
                    frame.add(
                        &dark,
                        Vec3::new(0.09, HEIGHT + 0.08, 0.26),
                        Transform::from_xyz(side * (door.width / 2.0 + 0.03), HEIGHT / 2.0, 0.0),
                    );
                    // À part : son matériau change avec la serrure.
                    parent.spawn((
                        LockLight(entity),
                        NotShadowCaster,
                        kit.cube(Vec3::new(0.07, 0.07, 0.03)),
                        dark.clone(),
                        // Du côté de la poignée : ouvert, le battant couvre l'autre.
                        Transform::from_xyz(
                            -door.hinge * (door.width / 2.0 + 0.19),
                            1.25,
                            side * 0.12,
                        ),
                    ));
                }
                frame.spawn_under(parent, &mut kit);
                let mut leaf = InkBatch::default();
                // Du gond vers la poignée.
                let side = -door.hinge;
                let middle = side * width / 2.0;
                for (size, at, ink) in [
                    (
                        Vec3::new(width, HEIGHT, 0.06),
                        Vec3::new(middle, HEIGHT / 2.0, 0.0),
                        &panel,
                    ),
                    (
                        Vec3::new(0.2, 0.62, 0.075),
                        Vec3::new(side * width * 0.76, 1.6, 0.0),
                        &glass,
                    ),
                    (
                        Vec3::new(width * 0.96, 0.24, 0.075),
                        Vec3::new(middle, 0.16, 0.0),
                        &dark,
                    ),
                    (
                        Vec3::new(0.14, 0.04, 0.16),
                        Vec3::new(side * (width - 0.12), 1.04, 0.0),
                        &dark,
                    ),
                ] {
                    leaf.add(ink, size, Transform::from_translation(at));
                }
                parent
                    .spawn((
                        Leaf {
                            door: entity,
                            shown: 0.0,
                        },
                        Transform::from_xyz(door.hinge * width / 2.0, 0.0, 0.0),
                        Visibility::default(),
                    ))
                    .with_children(|hinge| leaf.spawn_under(hinge, &mut kit));
            });
    }
}

/// Écart entre le battant ouvert et le milieu du mur : de quoi loger son épaisseur et la poignée.
const FOLDED: f32 = 0.2;

fn swing_doors(
    time: Res<Time>,
    doors: Query<(&Door, &Ajar)>,
    mut kit: InkKit,
    mut leaves: Query<(&mut Leaf, &mut Transform)>,
    mut lights: Query<(&LockLight, &mut MeshMaterial3d<crate::render::InkMaterial>)>,
) {
    for (mut leaf, mut transform) in &mut leaves {
        let Ok((door, ajar)) = doors.get(leaf.door) else {
            continue;
        };
        if (leaf.shown - ajar.0).abs() < 1e-4 && leaf.shown != 0.0 {
            continue;
        }
        leaf.shown.smooth_nudge(&ajar.0, 22.0, time.delta_secs());
        let share = leaf.shown * leaf.shown * (3.0 - 2.0 * leaf.shown);
        // Un demi-tour complet le range à plat contre le mur, du côté où on l'a poussé.
        let goal = Transform::from_xyz(
            transform.translation.x,
            0.0,
            door.swing * FOLDED * (share * 4.0).min(1.0),
        )
        .with_rotation(Quat::from_rotation_y(door.swing * door.hinge * share * PI));
        transform.set_if_neq(goal);
    }
    for (light, mut material) in &mut lights {
        let free = doors
            .get(light.0)
            .is_ok_and(|(door, _)| door.lock == Lock::Free);
        material.set_if_neq(if free {
            kit.ink(0.5, 1.2)
        } else {
            kit.ink(0.1, 0.0)
        });
    }
}

/// Les objets sont des aplats du ton clair, sans hachures ni ombre, même dans le noir : rien
/// d'autre n'a cet aspect dans le décor, on les repère d'un coup d'œil. Quelques pièces d'encre
/// les font reconnaître de près.
fn dress_pickups(
    mut commands: Commands,
    mut kit: InkKit,
    pickups: Query<(Entity, &Pickup), Added<Pickup>>,
) {
    for (entity, pickup) in &pickups {
        let (light, ink) = (kit.ink(1.0, 2.0), kit.ink(0.0, 0.0));
        let mut batch = InkBatch::default();
        let mut add = |ink: &_, mesh: Mesh, at: Transform| {
            let turn = Transform::from_rotation(Quat::from_rotation_y(0.5));
            batch.add_mesh(ink, mesh, turn * at);
        };
        for (pale, shape, at) in pickup_shapes(pickup.0.item) {
            add(if pale { &light } else { &ink }, shape, at);
        }
        commands
            .entity(entity)
            .insert(Visibility::default())
            .with_children(|parent| batch.spawn_under(parent, &mut kit));
    }
}

/// Pièces d'un objet posé, un peu plus grand que nature : vrai pour le ton clair, forme, place.
fn pickup_shapes(item: ItemKind) -> Vec<(bool, Mesh, Transform)> {
    let v = Vec3::new;
    let at = |x, y, z| Transform::from_xyz(x, y, z);
    let cube = |size: Vec3| Cuboid::from_size(size).mesh().build();
    let rod =
        |radius: f32, length: f32| Cylinder::new(radius, length).mesh().resolution(14).build();
    // Couché le long de X.
    let lying = |x, y, z| at(x, y, z).with_rotation(Quat::from_rotation_z(PI / 2.0));
    match item {
        ItemKind::PistolAmmo => {
            // Boîte ouverte, balles dressées.
            let mut parts = vec![
                (true, cube(v(0.2, 0.09, 0.13)), at(0.0, 0.045, 0.0)),
                (false, cube(v(0.205, 0.022, 0.135)), at(0.0, 0.045, 0.0)),
                (false, cube(v(0.18, 0.004, 0.11)), at(0.0, 0.091, 0.0)),
            ];
            for row in 0..2 {
                for column in 0..4 {
                    let (x, z) = (column as f32 * 0.044 - 0.066, row as f32 * 0.05 - 0.025);
                    parts.push((true, rod(0.015, 0.04), at(x, 0.11, z)));
                    let tip = Cone::new(0.014, 0.024).mesh().resolution(10).build();
                    parts.push((true, tip, at(x, 0.142, z)));
                }
            }
            parts
        }
        ItemKind::Shells => {
            let mut parts = Vec::new();
            // Trois cartouches debout, une couchée.
            for (x, z) in [(-0.06, 0.0), (0.0, 0.045), (0.055, -0.01)] {
                parts.push((false, rod(0.027, 0.035), at(x, 0.0175, z)));
                parts.push((true, rod(0.025, 0.105), at(x, 0.085, z)));
            }
            parts.push((false, rod(0.027, 0.035), lying(-0.05, 0.027, 0.11)));
            parts.push((true, rod(0.025, 0.105), lying(0.02, 0.027, 0.11)));
            parts
        }
        ItemKind::Bandage => vec![
            // Rouleau couché, bande qui se défait.
            (true, rod(0.065, 0.12), lying(0.0, 0.065, 0.0)),
            (false, rod(0.022, 0.126), lying(0.0, 0.065, 0.0)),
            (true, cube(v(0.12, 0.008, 0.14)), at(0.0, 0.005, 0.07)),
        ],
        ItemKind::MedKit => vec![
            (true, cube(v(0.36, 0.22, 0.14)), at(0.0, 0.11, 0.0)),
            (false, cube(v(0.05, 0.14, 0.15)), at(0.0, 0.11, 0.0)),
            (false, cube(v(0.14, 0.05, 0.15)), at(0.0, 0.11, 0.0)),
            (false, cube(v(0.02, 0.05, 0.03)), at(-0.06, 0.24, 0.0)),
            (false, cube(v(0.02, 0.05, 0.03)), at(0.06, 0.24, 0.0)),
            (false, cube(v(0.14, 0.02, 0.03)), at(0.0, 0.265, 0.0)),
        ],
        // Clé et badge se dressent sur un socle : à plat sur une table, on ne les voyait pas.
        ItemKind::PharmacyKey => {
            let ring = Torus::new(0.03, 0.058).mesh().build();
            let upright = Quat::from_rotation_x(PI / 2.0);
            vec![
                (false, cube(v(0.11, 0.02, 0.07)), at(0.0, 0.01, 0.0)),
                (true, ring, at(0.0, 0.235, 0.0).with_rotation(upright)),
                (true, cube(v(0.028, 0.17, 0.026)), at(0.0, 0.105, 0.0)),
                (true, cube(v(0.05, 0.026, 0.026)), at(0.036, 0.045, 0.0)),
                (true, cube(v(0.038, 0.026, 0.026)), at(0.03, 0.09, 0.0)),
            ]
        }
        ItemKind::StairsBadge => vec![
            (false, cube(v(0.13, 0.02, 0.07)), at(0.0, 0.01, 0.0)),
            (true, cube(v(0.15, 0.22, 0.014)), at(0.0, 0.13, 0.0)),
            (false, cube(v(0.06, 0.075, 0.018)), at(-0.03, 0.165, 0.0)),
            (false, cube(v(0.152, 0.026, 0.018)), at(0.0, 0.06, 0.0)),
            (false, cube(v(0.045, 0.01, 0.018)), at(0.04, 0.18, 0.0)),
            (false, cube(v(0.045, 0.01, 0.018)), at(0.04, 0.155, 0.0)),
        ],
        ItemKind::Satchel => vec![
            (true, cube(v(0.38, 0.26, 0.15)), at(0.0, 0.13, 0.0)),
            (false, cube(v(0.39, 0.012, 0.16)), at(0.0, 0.14, 0.0)),
            (false, cube(v(0.05, 0.1, 0.165)), at(-0.1, 0.14, 0.0)),
            (false, cube(v(0.05, 0.1, 0.165)), at(0.1, 0.14, 0.0)),
            (false, cube(v(0.2, 0.025, 0.03)), at(0.0, 0.28, 0.0)),
        ],
        ItemKind::Shotgun => vec![
            (true, rod(0.018, 0.56), lying(0.22, 0.045, -0.018)),
            (true, rod(0.016, 0.44), lying(0.16, 0.045, 0.018)),
            (false, rod(0.03, 0.17), lying(0.2, 0.045, 0.018)),
            (true, cube(v(0.24, 0.045, 0.075)), at(-0.16, 0.04, 0.0)),
            (
                true,
                cube(v(0.28, 0.04, 0.085)),
                at(-0.4, 0.035, 0.035).with_rotation(Quat::from_rotation_y(0.2)),
            ),
            (false, cube(v(0.025, 0.045, 0.1)), at(-0.545, 0.035, 0.065)),
        ],
        ItemKind::Pistol => vec![
            (true, cube(v(0.24, 0.032, 0.04)), at(0.0, 0.02, -0.03)),
            (
                true,
                cube(v(0.05, 0.03, 0.13)),
                at(-0.09, 0.02, 0.04).with_rotation(Quat::from_rotation_y(0.2)),
            ),
            (false, cube(v(0.04, 0.034, 0.03)), at(-0.03, 0.02, 0.005)),
        ],
    }
}
