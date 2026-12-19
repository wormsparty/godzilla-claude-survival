//! Ennemis provisoires : formes encrées articulées, animées à partir de l'état de la simulation.
//! Les modèles définitifs viendront en M6 ; les poses d'annonce, elles, doivent déjà se lire.

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    ecs::entity::EntityHashMap,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use game_core::{
    AppState,
    avian3d::prelude::LinearVelocity,
    enemies::{Body, Brain, Climb, Enemy, EnemyCatalog, EnemyKind, EnemyState},
    player::Facing,
};

use crate::render::{InkBatch, InkCamera, InkKit, InkMaterial};

pub struct CreaturesPlugin;

impl Plugin for CreaturesPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CreatureStep>().add_systems(
            Update,
            (dress, pose, clear_view)
                .chain()
                .run_if(in_state(AppState::InGame))
                .run_if(resource_exists::<EnemyCatalog>),
        );
    }
}

/// Un membre touche le sol, ou le plafond.
#[derive(Message, Clone, Copy, Debug)]
pub struct CreatureStep {
    pub kind: EnemyKind,
    pub at: Vec3,
}

/// Articulations, dans l'ordre de création.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Joint {
    Hips,
    Chest,
    Head,
    /// Côté : -1 à gauche, 1 à droite.
    UpperArm(i8),
    Forearm(i8),
    Thigh(i8),
    Shin(i8),
}

#[derive(Component)]
struct Creature {
    enemy: Entity,
    joints: Vec<(Joint, Entity)>,
    phase: f32,
    /// Poses fondues entre 0 et 1.
    moving: f32,
    windup: f32,
    strike: f32,
    stunned: f32,
    down: f32,
    crawling: f32,
    seed: f32,
}

type Ink = MeshMaterial3d<InkMaterial>;

struct Builder<'a, 'w, 's, 'k> {
    commands: &'a mut Commands<'w, 's>,
    kit: &'a mut InkKit<'k>,
    /// Formes de chaque articulation, fondues ensemble : un Noyé en compte une cinquantaine, et
    /// chaque vue d'ombre redessinait chacune.
    shapes: EntityHashMap<InkBatch>,
}

impl Builder<'_, '_, '_, '_> {
    fn joint(&mut self, parent: Entity, at: Vec3) -> Entity {
        self.commands
            .spawn((
                Transform::from_translation(at),
                Visibility::default(),
                ChildOf(parent),
            ))
            .id()
    }

    /// Tronc de cône entre deux points, terminé par une boule.
    fn limb(&mut self, parent: Entity, ink: &Ink, from: (Vec3, f32), to: (Vec3, f32)) {
        let path = to.0 - from.0;
        let mesh = ConicalFrustum {
            radius_bottom: from.1,
            radius_top: to.1,
            height: path.length(),
        }
        .mesh()
        .resolution(10)
        .build();
        let at = Transform::from_translation((from.0 + to.0) / 2.0)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, path.normalize_or(Vec3::Y)));
        self.add(parent, ink, mesh, at);
        self.blob(parent, ink, to.0, Vec3::splat(to.1));
    }

    /// Volume continu passant par des anneaux (centre, demi-largeur, demi-profondeur), de bas en haut.
    fn hull(&mut self, parent: Entity, ink: &Ink, rings: &[(Vec3, f32, f32)]) {
        const SIDES: usize = 16;
        let mut positions = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        for (center, wide, deep) in rings {
            for side in 0..SIDES {
                let (sin, cos) = (side as f32 / SIDES as f32 * TAU).sin_cos();
                positions.push((*center + Vec3::new(cos * wide, 0.0, sin * deep)).to_array());
            }
        }
        let at = |ring: usize, side: usize| (ring * SIDES + side % SIDES) as u32;
        for ring in 0..rings.len() - 1 {
            for side in 0..SIDES {
                let (a, b) = (at(ring, side), at(ring, side + 1));
                let (c, d) = (at(ring + 1, side), at(ring + 1, side + 1));
                indices.extend([a, c, b, b, c, d]);
            }
        }
        // Couvercles, pour que l'ombre portée soit pleine.
        for (ring, flip) in [(0, false), (rings.len() - 1, true)] {
            for side in 1..SIDES - 1 {
                let (a, b, c) = (at(ring, 0), at(ring, side), at(ring, side + 1));
                indices.extend(if flip { [a, c, b] } else { [a, b, c] });
            }
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U32(indices));
        mesh.compute_smooth_normals();
        self.add(parent, ink, mesh, Transform::default());
    }

    fn blob(&mut self, parent: Entity, ink: &Ink, at: Vec3, size: Vec3) {
        let mesh = Sphere::new(1.0).mesh().uv(14, 9);
        let at = Transform::from_translation(at).with_scale(size);
        self.add(parent, ink, mesh, at);
    }

    fn add(&mut self, joint: Entity, ink: &Ink, mesh: Mesh, at: Transform) {
        self.shapes
            .entry(joint)
            .or_default()
            .add_mesh(ink, mesh, at);
    }

    fn finish(self) {
        for (joint, shapes) in self.shapes {
            self.commands
                .entity(joint)
                .with_children(|parent| shapes.spawn_under(parent, self.kit));
        }
    }
}

/// Un corps collé à l'objectif boucherait toute l'image : on l'efface le temps qu'il s'écarte.
const CLEARANCE: f32 = 1.1;

fn clear_view(
    cameras: Query<&GlobalTransform, With<InkCamera>>,
    mut creatures: Query<(&GlobalTransform, &mut Visibility), With<Creature>>,
) {
    let Some(eye) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for (at, mut visibility) in &mut creatures {
        let gap = eye - at.translation();
        let blocking = gap.xz().length() < CLEARANCE && (-0.5..2.5).contains(&gap.y);
        visibility.set_if_neq(if blocking {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

fn dress(
    mut commands: Commands,
    mut kit: InkKit,
    enemies: Query<(Entity, &Enemy, &Facing), Added<Enemy>>,
) {
    for (entity, enemy, facing) in &enemies {
        commands.entity(entity).insert(Visibility::default());
        let root = commands
            .spawn((
                Transform::from_rotation(facing.rotation()),
                Visibility::default(),
                ChildOf(entity),
            ))
            .id();
        let mut builder = Builder {
            commands: &mut commands,
            kit: &mut kit,
            shapes: default(),
        };
        let joints = match enemy.0 {
            EnemyKind::Drowned => drowned(&mut builder, root),
            EnemyKind::Crawler => crawler(&mut builder, root),
        };
        builder.finish();
        commands.entity(root).insert(Creature {
            enemy: entity,
            joints,
            phase: 0.0,
            moving: 0.0,
            windup: 0.0,
            strike: 0.0,
            stunned: 0.0,
            down: 0.0,
            crawling: 0.0,
            seed: entity.index_u32() as f32 * 1.7,
        });
    }
}

/// Noyé : masse voûtée, ventre gonflé, bras trop longs, algues qui pendent.
fn drowned(b: &mut Builder, root: Entity) -> Vec<(Joint, Entity)> {
    let v = Vec3::new;
    let (cloth, skin, weed, eye) = (
        b.kit.ink(0.5, 0.0),
        b.kit.ink(1.15, 0.0),
        b.kit.ink(0.12, 0.0),
        b.kit.ink(0.5, 1.2),
    );
    let hips = b.joint(root, v(0.0, 0.92, 0.0));
    b.hull(
        hips,
        &cloth,
        &[
            (v(0.0, -0.16, 0.0), 0.12, 0.1),
            (v(0.0, -0.08, 0.0), 0.19, 0.14),
            (v(0.0, 0.06, -0.01), 0.19, 0.15),
            (v(0.0, 0.16, -0.02), 0.15, 0.12),
        ],
    );
    let chest = b.joint(hips, v(0.0, 0.08, 0.0));
    // Veste trempée : elle pend sur le ventre gonflé et s'effile vers un cou cassé.
    b.hull(
        chest,
        &cloth,
        &[
            (v(0.0, -0.16, -0.02), 0.235, 0.19),
            (v(0.0, -0.02, -0.04), 0.215, 0.195),
            (v(0.0, 0.14, -0.05), 0.21, 0.2),
            (v(0.0, 0.3, -0.02), 0.215, 0.175),
            (v(0.0, 0.44, 0.03), 0.245, 0.165),
            (v(0.0, 0.54, 0.05), 0.25, 0.145),
            (v(0.0, 0.62, 0.05), 0.17, 0.11),
            (v(0.0, 0.67, 0.01), 0.07, 0.07),
        ],
    );
    let head = b.joint(chest, v(0.0, 0.62, -0.06));
    b.limb(
        head,
        &skin,
        (v(0.0, -0.06, 0.04), 0.065),
        (v(0.0, 0.05, -0.02), 0.06),
    );
    b.blob(head, &skin, v(0.0, 0.15, -0.05), v(0.095, 0.135, 0.12));
    b.blob(head, &skin, v(0.0, 0.05, -0.1), v(0.06, 0.07, 0.07));
    for side in [-1.0, 1.0] {
        b.blob(
            head,
            &eye,
            v(side * 0.04, 0.16, -0.155),
            v(0.017, 0.013, 0.012),
        );
    }
    // Cheveux et algues collés au crâne et aux épaules.
    for (index, (x, z, length)) in [
        (-0.08, -0.03, 0.34),
        (0.085, -0.01, 0.42),
        (-0.05, 0.06, 0.3),
        (0.04, 0.07, 0.5),
        (0.02, -0.12, 0.2),
    ]
    .into_iter()
    .enumerate()
    {
        let bend = 0.03 * (index as f32 * 2.1).sin();
        b.limb(
            head,
            &weed,
            (v(x * 0.6, 0.25, z * 0.5), 0.035),
            (v(x * 1.35 + bend, 0.25 - length, z * 1.3), 0.008),
        );
    }
    let mut joints = vec![
        (Joint::Hips, hips),
        (Joint::Chest, chest),
        (Joint::Head, head),
    ];
    for (tag, side) in [(-1, -1.0), (1, 1.0)] {
        let arm = b.joint(chest, v(side * 0.25, 0.52, 0.02));
        b.limb(
            arm,
            &cloth,
            (Vec3::ZERO, 0.075),
            (v(0.0, -0.33, 0.0), 0.052),
        );
        let forearm = b.joint(arm, v(0.0, -0.33, 0.0));
        b.limb(
            forearm,
            &skin,
            (Vec3::ZERO, 0.047),
            (v(0.0, -0.33, 0.0), 0.034),
        );
        for finger in -1..=1 {
            let spread = finger as f32 * 0.03;
            b.limb(
                forearm,
                &skin,
                (v(spread * 0.6, -0.34, 0.0), 0.016),
                (v(spread * 1.6, -0.51, -0.03), 0.006),
            );
        }
        if side > 0.0 {
            b.limb(
                arm,
                &weed,
                (v(0.05, 0.0, 0.0), 0.03),
                (v(0.08, -0.5, 0.02), 0.006),
            );
        }
        let thigh = b.joint(hips, v(side * 0.11, -0.04, 0.0));
        b.limb(
            thigh,
            &cloth,
            (Vec3::ZERO, 0.095),
            (v(0.0, -0.42, 0.0), 0.062),
        );
        let shin = b.joint(thigh, v(0.0, -0.42, 0.0));
        b.limb(shin, &cloth, (Vec3::ZERO, 0.06), (v(0.0, -0.4, 0.0), 0.045));
        b.blob(shin, &weed, v(0.0, -0.42, -0.06), v(0.055, 0.045, 0.13));
        joints.extend([
            (Joint::UpperArm(tag), arm),
            (Joint::Forearm(tag), forearm),
            (Joint::Thigh(tag), thigh),
            (Joint::Shin(tag), shin),
        ]);
    }
    joints
}

/// Rampant : corps plat et pâle, coudes au-dessus du dos, crâne sans yeux.
fn crawler(b: &mut Builder, root: Entity) -> Vec<(Joint, Entity)> {
    let v = Vec3::new;
    let (skin, dark, maw) = (
        b.kit.ink(1.5, 0.0),
        b.kit.ink(0.3, 0.0),
        b.kit.ink(0.05, 0.0),
    );
    let hips = b.joint(root, v(0.0, 0.3, 0.28));
    b.blob(hips, &skin, Vec3::ZERO, v(0.13, 0.09, 0.14));
    let chest = b.joint(hips, v(0.0, 0.02, -0.1));
    b.limb(
        chest,
        &skin,
        (v(0.0, 0.0, 0.1), 0.09),
        (v(0.0, 0.02, -0.24), 0.14),
    );
    for rib in 0..5 {
        let z = 0.06 - rib as f32 * 0.08;
        b.limb(
            chest,
            &dark,
            (v(0.0, 0.1, z), 0.018),
            (v(0.0, 0.17, z + 0.05), 0.004),
        );
    }
    let head = b.joint(chest, v(0.0, 0.03, -0.36));
    b.blob(head, &skin, v(0.0, 0.0, -0.1), v(0.085, 0.075, 0.16));
    b.blob(head, &maw, v(0.0, -0.035, -0.2), v(0.05, 0.03, 0.07));
    for side in [-1.0, 1.0] {
        // De grandes ouïes : c'est à l'oreille qu'il chasse.
        b.limb(
            head,
            &dark,
            (v(side * 0.07, 0.02, -0.04), 0.035),
            (v(side * 0.2, 0.1, 0.1), 0.006),
        );
    }
    let mut joints = vec![
        (Joint::Hips, hips),
        (Joint::Chest, chest),
        (Joint::Head, head),
    ];
    for (tag, side) in [(-1, -1.0), (1, 1.0)] {
        for (root, at, upper, lower) in [
            (
                chest,
                v(side * 0.12, 0.02, -0.2),
                Joint::UpperArm(tag),
                Joint::Forearm(tag),
            ),
            (
                hips,
                v(side * 0.1, 0.0, 0.04),
                Joint::Thigh(tag),
                Joint::Shin(tag),
            ),
        ] {
            let elbow = v(side * 0.3, 0.24, 0.0);
            let first = b.joint(root, at);
            b.limb(first, &skin, (Vec3::ZERO, 0.05), (elbow, 0.034));
            let second = b.joint(first, elbow);
            let hand = v(side * 0.16, -0.54, -0.06);
            b.limb(second, &skin, (Vec3::ZERO, 0.034), (hand, 0.018));
            for claw in -1..=1 {
                let spread = v(claw as f32 * 0.05, -0.015, -0.11);
                b.limb(second, &dark, (hand, 0.016), (hand + spread, 0.004));
            }
            joints.extend([(upper, first), (lower, second)]);
        }
    }
    joints
}

fn pose(
    time: Res<Time>,
    catalog: Res<EnemyCatalog>,
    enemies: Query<(
        &Enemy,
        &Brain,
        &Body,
        &Climb,
        &Facing,
        &LinearVelocity,
        &GlobalTransform,
    )>,
    mut creatures: Query<(Entity, &mut Creature)>,
    mut transforms: Query<&mut Transform, Without<Enemy>>,
    mut steps: MessageWriter<CreatureStep>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (root, mut creature) in &mut creatures {
        let Ok((enemy, brain, body, climb, facing, velocity, at)) = enemies.get(creature.enemy)
        else {
            continue;
        };
        let Some(spec) = catalog.kinds.get(&enemy.0) else {
            continue;
        };
        let c = &mut *creature;
        let speed = velocity.0.xz().length();
        let attack = &spec.attack;
        let (mut windup, mut strike) = (0.0, 0.0);
        if let EnemyState::Attack { elapsed, .. } = brain.state {
            if elapsed < attack.windup {
                windup = 1.0;
            } else if elapsed < attack.windup + attack.lunge_seconds + 0.25 {
                strike = 1.0;
            }
        }
        let down = !Enemy::is_alive(&brain.state);
        let stunned = matches!(brain.state, EnemyState::Stunned { .. });
        for (value, goal, rate) in [
            (&mut c.moving, (speed / 0.5).min(1.0), 8.0),
            (&mut c.windup, windup, 7.0),
            (&mut c.strike, strike, 22.0),
            (&mut c.stunned, f32::from(stunned), 12.0),
            (&mut c.down, f32::from(down), 6.0),
            (&mut c.crawling, f32::from(body.crippled && !down), 6.0),
        ] {
            value.smooth_nudge(&goal, rate, dt);
        }
        // Une foulée couvre toujours la même distance : les pieds ne glissent pas.
        let stride = match enemy.0 {
            EnemyKind::Drowned => 1.0,
            EnemyKind::Crawler => 1.1,
        };
        let before = c.phase;
        c.phase = (c.phase + speed / stride * dt).fract();
        for footfall in [0.25, 0.75] {
            if (before < footfall) != (c.phase < footfall) && speed > 0.2 && c.phase >= footfall {
                steps.write(CreatureStep {
                    kind: enemy.0,
                    at: at.translation(),
                });
            }
        }

        let (body_pose, rotations) = match enemy.0 {
            EnemyKind::Drowned => drowned_pose(c, t),
            EnemyKind::Crawler => crawler_pose(c, t),
        };
        if let Ok(mut transform) = transforms.get_mut(root) {
            // Au plafond, tout le corps pend à l'envers.
            let flip = Quat::from_rotation_z(climb.0 * PI);
            let goal = facing.rotation() * flip * body_pose.rotation;
            transform.rotation.smooth_nudge(&goal, 14.0, dt);
            transform.translation = body_pose.translation;
        }
        for (joint, entity) in &c.joints {
            let rotation = rotations(*joint);
            if let Ok(mut transform) = transforms.get_mut(*entity) {
                transform.rotation = rotation;
            }
        }
    }
}

type Rotations = Box<dyn Fn(Joint) -> Quat>;

/// Rotation autour de X : positive, un membre pendant part vers l'avant (-Z).
fn forward(degrees: f32) -> Quat {
    Quat::from_rotation_x(degrees.to_radians())
}

fn drowned_pose(c: &Creature, t: f32) -> (Transform, Rotations) {
    let swing = (c.phase * TAU).sin();
    let idle = (t * 0.9 + c.seed).sin();
    let (moving, windup, strike, stunned, down, crawling) =
        (c.moving, c.windup, c.strike, c.stunned, c.down, c.crawling);
    let low = down.max(crawling);
    let body = Transform {
        // À plat ventre, l'épaisseur du corps le tient au-dessus du sol.
        translation: Vec3::Y * (0.2 * low - 0.02 * moving * (1.0 - low)),
        rotation: forward(-86.0 * low) * Quat::from_rotation_z(0.05 * swing * moving),
        ..default()
    };
    let upright = 1.0 - low;
    let rotations: Rotations = Box::new(move |joint| match joint {
        Joint::Hips => Quat::from_rotation_y(0.12 * swing * moving * upright),
        Joint::Chest => {
            // Arqué en arrière pour annoncer, jeté en avant pour frapper.
            let lean = -22.0 + 26.0 * windup - 22.0 * strike + 34.0 * stunned;
            forward(lean * upright + 12.0 * crawling)
                * Quat::from_rotation_z((0.07 * idle + 0.1 * swing * moving) * upright)
        }
        Joint::Head => {
            forward((8.0 + 10.0 * windup) * upright + 48.0 * crawling)
                * Quat::from_rotation_z(0.32 + 0.1 * idle + 0.4 * stunned)
        }
        Joint::UpperArm(side) => {
            let s = f32::from(side);
            let alternate = swing * s;
            let reach = 24.0 + 4.0 * idle * s + 26.0 * moving + 9.0 * alternate * moving;
            let raised = reach
                .lerp(168.0, windup)
                .lerp(58.0, strike)
                .lerp(-18.0, stunned);
            forward(raised * upright + (150.0 + 24.0 * alternate) * crawling + 150.0 * down)
                * Quat::from_rotation_z(s * (0.14 + 0.3 * windup + 0.3 * down))
        }
        Joint::Forearm(side) => {
            let alternate = swing * f32::from(side);
            forward(
                (18.0 + 20.0 * moving + 22.0 * windup) * upright
                    + (26.0 - 24.0 * alternate) * crawling,
            )
        }
        Joint::Thigh(side) => forward((8.0 - 27.0 * swing * f32::from(side) * moving) * upright),
        Joint::Shin(side) => {
            // Le genou se plie pendant que la jambe revient vers l'avant.
            let lift = (swing * f32::from(side)).max(0.0) * moving;
            forward(-(12.0 + 34.0 * lift) * upright - 12.0 * crawling)
        }
    });
    (body, rotations)
}

fn crawler_pose(c: &Creature, t: f32) -> (Transform, Rotations) {
    let phase = c.phase * TAU;
    let tremble = (t * 23.0 + c.seed).sin() * c.windup;
    let (moving, windup, strike, stunned, down) = (c.moving, c.windup, c.strike, c.stunned, c.down);
    let body = Transform {
        translation: Vec3::Y * (-0.1 * windup + 0.22 * strike + 0.36 * down),
        // Mort, il se recroqueville sur le dos.
        rotation: Quat::from_rotation_z(PI * down + 0.02 * tremble) * forward(14.0 * strike),
        ..default()
    };
    let seed = c.seed;
    let rotations: Rotations = Box::new(move |joint| match joint {
        Joint::Hips => Quat::from_rotation_y(0.16 * phase.sin() * moving),
        Joint::Chest => {
            Quat::from_rotation_y(-0.22 * phase.sin() * moving) * forward(16.0 * windup)
        }
        Joint::Head => {
            // Au repos, la tête tourne par saccades lentes : il écoute.
            let listen = ((t * 0.7 + seed).sin() * 2.2).clamp(-1.0, 1.0) * (1.0 - moving);
            Quat::from_rotation_y(0.7 * listen + 0.03 * tremble)
                * Quat::from_rotation_z(0.5 * listen + 0.6 * stunned)
                * forward(-10.0 * windup + 26.0 * strike)
        }
        Joint::UpperArm(side) | Joint::Thigh(side) => {
            let s = f32::from(side);
            let front = matches!(joint, Joint::UpperArm(_));
            // Trot : les membres en diagonale avancent ensemble.
            let offset = if (side > 0) == front { 0.0 } else { PI };
            let sweep = 0.55 * (phase + offset).sin() * moving;
            let lift = 0.35 * (phase + offset).cos().max(0.0) * moving;
            let reach = if front { 0.8 } else { -0.8 };
            Quat::from_rotation_y(s * (sweep + reach * strike + 0.35 * windup))
                * Quat::from_rotation_z(s * (lift + 0.3 * windup + 0.8 * down))
        }
        Joint::Forearm(side) | Joint::Shin(side) => {
            let s = f32::from(side);
            Quat::from_rotation_z(s * (-0.35 * windup + 0.7 * strike - 1.5 * down))
        }
    });
    (body, rotations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hanging_limb_swings_toward_the_front() {
        let hand = forward(90.0) * Vec3::NEG_Y;
        assert!(hand.distance(Vec3::NEG_Z) < 1e-5, "{hand}");
    }
}
