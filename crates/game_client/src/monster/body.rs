//! Ressac provisoire : silhouette de 55 m en formes simples, remplacée par Blender en M6.
//! Elle suit `Stance`, que la simulation calcule.

use std::f32::consts::TAU;

use bevy::prelude::*;
use game_core::monster::{
    Scar, Stance, Wounds,
    stance::{FOREARM, HAND_REST, SIDES, UPPER_ARM, with_side},
};

use crate::render::{InkKit, InkMaterial};

/// Posture affichée : celle de la simulation, lissée entre deux pas.
#[derive(Component)]
pub struct Shown(pub Stance);

/// Pièce mobile du corps. Toutes sont filles de l'entité qui porte `Stance`.
#[derive(Component, Clone, Copy)]
pub enum Joint {
    Torso,
    UpperArm(usize),
    Forearm(usize),
    Elbow(usize),
    Hand(usize),
}

/// Pièces du buste.
#[derive(Component, Clone, Copy)]
pub enum Detail {
    /// Côté, puis rang dans l'éventail.
    Gill(usize, usize),
    Crest(usize),
    Eye(usize),
}

const FAN: usize = 4;
/// Tiges de la crête que l'explosion brise.
const BREAKABLE: std::ops::RangeInclusive<usize> = 1..=2;

/// Formes fondues en un seul maillage.
#[derive(Default)]
struct Sculpture(Option<Mesh>);

impl Sculpture {
    fn add(&mut self, mesh: Mesh, at: Transform) {
        let mesh = mesh.transformed_by(at);
        match &mut self.0 {
            None => self.0 = Some(mesh),
            Some(whole) => {
                if let Err(error) = whole.merge(&mesh) {
                    error!("corps incomplet : {error}");
                }
            }
        }
    }

    fn ball(&mut self, center: Vec3, size: Vec3, turn: Quat) {
        let ball = Sphere::new(1.0).mesh().uv(20, 12);
        self.add(
            ball,
            Transform::from_translation(center)
                .with_rotation(turn)
                .with_scale(size),
        );
    }

    /// Membre effilé, passant par des points de rayons donnés.
    fn limb(&mut self, points: &[(Vec3, f32)]) {
        for pair in points.windows(2) {
            let [(a, ra), (b, rb)] = [pair[0], pair[1]];
            let bone = ConicalFrustum {
                radius_top: rb,
                radius_bottom: ra,
                height: a.distance(b),
            };
            let turn = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize());
            self.add(
                bone.mesh().resolution(20).build(),
                Transform::from_translation((a + b) / 2.0).with_rotation(turn),
            );
        }
        for (center, radius) in points {
            self.ball(*center, Vec3::splat(*radius), Quat::IDENTITY);
        }
    }

    /// Lame de corail : cône à cinq faces, aplati.
    fn blade(&mut self, base: Vec3, lean: Quat, size: Vec3) {
        self.add(
            Cone::new(1.0, 1.0).mesh().resolution(5).build(),
            Transform::from_translation(base + lean * Vec3::Y * size.y * 0.5)
                .with_rotation(lean)
                .with_scale(size),
        );
    }

    fn finish(self, meshes: &mut Assets<Mesh>) -> Mesh3d {
        Mesh3d(self.0.map(|mesh| meshes.add(mesh)).unwrap_or_default())
    }
}

type Ink = MeshMaterial3d<InkMaterial>;

pub fn dress(
    mut commands: Commands,
    mut kit: InkKit,
    giants: Query<(Entity, &Stance), Added<Stance>>,
) {
    for (entity, stance) in &giants {
        let hide = kit.ink(0.62, 0.0);
        let coral = kit.ink(0.9, 0.0);
        let gill = kit.ink(0.5, 1.4);
        commands
            .entity(entity)
            .insert((Shown(*stance), Visibility::default()))
            .with_children(|body| {
                let meshes = &mut *kit.meshes;
                let (lower, fan) = lower_body();
                body.spawn((lower.finish(meshes), hide.clone()));
                body.spawn((fan.finish(meshes), coral.clone()));
                for (hand, side) in SIDES.into_iter().enumerate() {
                    arm(body, meshes, hand, side, &hide);
                }
                body.spawn((Joint::Torso, Transform::default(), Visibility::default()))
                    .with_children(|torso| upper_body(torso, meshes, &hide, &coral, &gill));
            });
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Bassin, pattes et queue : ce qui ne bascule pas avec le buste.
fn lower_body() -> (Sculpture, Sculpture) {
    let (mut flesh, mut fan) = (Sculpture::default(), Sculpture::default());
    flesh.limb(&[(v(0.0, 20.0, -9.0), 4.6)]);
    for side in SIDES {
        // Pattes arrière courtes, pliées à l'envers.
        let stride = side * 4.0;
        flesh.limb(&[
            (v(side * 3.6, 19.5, -9.0), 4.2),
            (v(side * 6.4, 12.0, -3.5 - stride), 2.5),
            (v(side * 6.2, 5.5, -10.0 - stride), 1.5),
            (v(side * 6.6, 1.0, -5.5 - stride), 1.2),
        ]);
    }
    // Queue terminée en éventail.
    let tail = [
        (v(0.0, 19.0, -11.0), 3.8),
        (v(-2.0, 12.0, -19.0), 2.7),
        (v(-5.0, 8.0, -29.0), 1.8),
        (v(-8.0, 10.0, -39.0), 1.2),
        (v(-10.0, 15.0, -46.0), 0.8),
    ];
    flesh.limb(&tail);
    // Ouvert dans le plan du corps pour se lire de profil.
    for ray in 0..7 {
        let lean = Quat::from_rotation_y(0.2) * Quat::from_rotation_x(-1.75 + ray as f32 * 0.3);
        let length = 14.0 - (ray as f32 - 3.0).abs() * 1.7;
        fan.blade(tail[4].0, lean, v(0.4, length, 1.1));
    }
    (flesh, fan)
}

fn upper_body(
    torso: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    hide: &Ink,
    coral: &Ink,
    gill: &Ink,
) {
    let mut flesh = Sculpture::default();
    // Dos cassé en arche : le sommet du corps est la bosse, la tête pend en avant, plus bas.
    flesh.limb(&[
        (v(0.0, 20.0, -9.0), 4.6),
        (v(0.0, 28.5, -8.0), 5.0),
        (v(0.0, 37.0, -3.0), 6.6),
        (v(0.0, 39.0, 4.0), 5.6),
        (v(0.0, 36.0, 11.0), 2.9),
        (v(0.0, 32.0, 16.5), 2.1),
        (v(0.0, 30.5, 19.5), 2.3),
        (v(0.0, 26.0, 27.0), 1.1),
        (v(0.0, 22.5, 31.5), 0.35),
    ]);
    // Mâchoire en lame, décollée du museau.
    flesh.limb(&[
        (v(0.0, 28.8, 18.5), 1.4),
        (v(0.0, 23.0, 23.5), 0.7),
        (v(0.0, 19.8, 26.5), 0.2),
    ]);
    torso.spawn((flesh.finish(meshes), hide.clone()));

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
        let mut crest = Sculpture::default();
        crest.blade(
            Vec3::ZERO,
            Quat::IDENTITY,
            v(height * 0.06, height, height * 0.13),
        );
        for branch in 0..4 {
            let b = branch as f32;
            let sign = if branch % 2 == 0 { 1.0 } else { -1.0 };
            let fork =
                Quat::from_rotation_x(sign * (0.62 - b * 0.06)) * Quat::from_rotation_z(sign * 0.3);
            let length = height * (0.58 - b * 0.09);
            crest.blade(
                Vec3::Y * height * (0.16 + b * 0.13),
                fork,
                v(length * 0.07, length, length * 0.13),
            );
        }
        // Deux tiges latérales plus courtes : la crête se lit aussi de face.
        for side in SIDES {
            let lean = Quat::from_rotation_z(-side * 0.62) * Quat::from_rotation_x(0.12);
            let length = height * 0.66;
            crest.blade(
                v(side * 1.2, -0.6, 0.0),
                lean,
                v(length * 0.08, length, length * 0.12),
            );
        }
        let roll = 0.16 * (index as f32 * 2.4).sin();
        torso.spawn((
            Detail::Crest(index),
            crest.finish(meshes),
            coral.clone(),
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_z(roll) * Quat::from_rotation_x(pitch)),
        ));
    }

    // Fentes lumineuses du cou et des flancs : elles se devinent même fermées.
    let mut slits = Sculpture::default();
    for side in SIDES {
        for i in 0..3 {
            let s = i as f32;
            slits.ball(
                v(side * (4.0 - s * 0.75), 37.4 - s * 1.3, 8.0 + s * 2.2),
                v(0.5, 1.7 - s * 0.3, 0.3),
                Quat::from_rotation_x(0.5),
            );
        }
        for i in 0..5 {
            let s = i as f32;
            slits.ball(
                v(side * (6.1 - s * 0.32), 35.5 - s * 1.9, -1.5 - s * 1.35),
                v(0.5, 2.2 - s * 0.2, 0.36),
                Quat::from_rotation_x(0.35),
            );
        }
    }
    torso.spawn((slits.finish(meshes), gill.clone()));
    for hand in 0..2 {
        let mut eye = Sculpture::default();
        eye.ball(
            with_side(v(2.1, 31.0, 20.2), hand),
            v(0.3, 0.28, 0.8),
            Quat::from_rotation_x(0.55),
        );
        torso.spawn((Detail::Eye(hand), eye.finish(meshes), gill.clone()));
        // Éventail de branchies, articulé au cou et replié en temps normal.
        for rank in 0..FAN {
            let mut plume = Sculpture::default();
            plume.ball(Vec3::Y * 3.4, v(0.75, 3.4, 0.3), Quat::IDENTITY);
            torso.spawn((
                Detail::Gill(hand, rank),
                plume.finish(meshes),
                gill.clone(),
                Transform::from_translation(with_side(v(3.2, 35.8, 8.0), hand)),
            ));
        }
    }
}

/// Bras démesurés : il avance appuyé sur les mains. Chaque os pointe vers +Y depuis son origine.
fn arm(
    body: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    hand: usize,
    side: f32,
    hide: &Ink,
) {
    let mut upper = Sculpture::default();
    upper.limb(&[(Vec3::ZERO, 3.9), (Vec3::Y * UPPER_ARM, 2.0)]);
    let mut fore = Sculpture::default();
    fore.limb(&[
        (Vec3::ZERO, 2.0),
        (Vec3::Y * FOREARM * 0.68, 1.5),
        (Vec3::Y * FOREARM, 1.9),
    ]);
    let mut elbow = Sculpture::default();
    // Éperon du coude.
    elbow.blade(Vec3::ZERO, Quat::IDENTITY, v(0.7, 5.5, 1.1));
    let mut palm = Sculpture::default();
    palm.limb(&[(v(0.0, 3.0, -2.0), 2.0)]);
    for finger in -1..=1 {
        let spread = finger as f32 * 1.7;
        palm.limb(&[
            (v(spread, 3.0, -1.5), 0.9),
            (v(spread * 1.9 + side * 0.2, 2.2, 2.0), 0.6),
            (v(spread * 2.1, 0.2, 4.5), 0.12),
        ]);
    }
    for (joint, shape) in [
        (Joint::UpperArm(hand), upper),
        (Joint::Forearm(hand), fore),
        (Joint::Elbow(hand), elbow),
        (Joint::Hand(hand), palm),
    ] {
        body.spawn((joint, shape.finish(meshes), hide.clone()));
    }
}

/// Place un os entre deux points, étiré au besoin.
fn bone(from: Vec3, to: Vec3, length: f32) -> Transform {
    let path = to - from;
    Transform::from_translation(from)
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, path.normalize_or(Vec3::Y)))
        .with_scale(v(1.0, path.length() / length, 1.0))
}

pub fn animate(
    time: Res<Time>,
    wounds: Res<Wounds>,
    mut giants: Query<(&Stance, &mut Shown, &Children)>,
    mut joints: Query<(&Joint, &mut Transform, Option<&Children>), Without<Detail>>,
    mut details: Query<(&Detail, &mut Transform, &mut Visibility)>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (stance, mut shown, children) in &mut giants {
        const RATE: f32 = 28.0;
        let shown = &mut shown.0;
        shown.at.smooth_nudge(&stance.at, RATE, dt);
        shown.yaw.smooth_nudge(&stance.yaw, RATE, dt);
        // Respiration très lente : la masse se lit dans la durée du geste.
        let breath = 0.035 * (t * TAU / 7.0).sin();
        shown.bow.smooth_nudge(&(stance.bow + breath), RATE, dt);
        shown.gills.smooth_nudge(&stance.gills, RATE, dt);
        for hand in 0..2 {
            shown.hands[hand].smooth_nudge(&stance.hands[hand], RATE, dt);
        }

        // Les pièces sont posées dans le repère du corps, que la simulation déplace.
        let turn = Quat::from_rotation_y(-stance.yaw);
        let local = |point: Vec3| turn * (point - stance.at);
        for child in children {
            let Ok((joint, mut transform, parts)) = joints.get_mut(*child) else {
                continue;
            };
            *transform = match *joint {
                Joint::Torso => {
                    let torso = shown.torso();
                    Transform::from_translation(local(torso.translation))
                        .with_rotation(turn * torso.rotation)
                }
                Joint::UpperArm(hand) => bone(
                    local(shown.shoulder(hand)),
                    local(shown.elbow(hand)),
                    UPPER_ARM,
                ),
                Joint::Forearm(hand) => {
                    let wrist = shown.hands[hand] + shown.body().rotation * v(0.0, 3.0, -2.0);
                    bone(local(shown.elbow(hand)), local(wrist), FOREARM)
                }
                Joint::Elbow(hand) => {
                    let (shoulder, elbow) = (shown.shoulder(hand), shown.elbow(hand));
                    let away = (elbow - (shoulder + shown.hands[hand]) / 2.0).normalize_or(Vec3::Y);
                    bone(local(elbow), local(elbow + away), 1.0)
                }
                Joint::Hand(hand) => {
                    // En l'air, les griffes pendent.
                    let lift = (shown.hands[hand].y / 12.0).clamp(0.0, 1.0);
                    Transform::from_translation(local(shown.hands[hand]))
                        .with_rotation(Quat::from_rotation_x(0.9 * lift))
                }
            };
            for part in parts.into_iter().flatten() {
                let Ok((detail, mut transform, mut visibility)) = details.get_mut(*part) else {
                    continue;
                };
                match *detail {
                    Detail::Gill(hand, rank) => {
                        let spread = rank as f32 / (FAN - 1) as f32 * 2.0 - 1.0;
                        let folded = Quat::from_rotation_x(2.5 + 0.12 * spread);
                        // Palpitation lente des branchies ouvertes.
                        let pulse = 0.07 * (t * 3.1 + rank as f32).sin();
                        let open = Quat::from_rotation_z(
                            -SIDES[hand] * (TAU / 4.0 + spread * 0.75 + pulse),
                        ) * Quat::from_rotation_x(0.35);
                        transform.rotation = folded.slerp(open, shown.gills);
                        transform.scale = Vec3::splat(0.3 + 1.1 * shown.gills);
                    }
                    Detail::Crest(index) => {
                        let broken =
                            BREAKABLE.contains(&index) && wounds.scars.contains(&Scar::BrokenCrest);
                        transform.scale = v(1.0, if broken { 0.22 } else { 1.0 }, 1.0);
                    }
                    Detail::Eye(hand) => {
                        let blind = hand == 0 && wounds.scars.contains(&Scar::BlindEye);
                        visibility.set_if_neq(if blind {
                            Visibility::Hidden
                        } else {
                            Visibility::Inherited
                        });
                    }
                }
            }
        }
    }
}

/// Posture de la scène de style : de profil, un bras devant l'autre.
pub fn profile(at: Vec3) -> Stance {
    let mut stance = Stance::standing(at, -1.02);
    for (hand, side) in SIDES.into_iter().enumerate() {
        let step = with_side(HAND_REST, hand) + Vec3::Z * side * 4.0;
        stance.hands[hand] = stance.body() * step;
    }
    stance
}
