//! Présence de Ressac à l'écran : corps, annonces des coups, gravats, secousses.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{light::NotShadowCaster, prelude::*};
use game_core::{
    AppState,
    level::{BlockBroken, BlockKind, LevelData},
    monster::{
        AttackKind, Encounter, Exploded, GiantStep, GiantStruck, MonsterPhase, MonsterTuning,
        StrikeLanded,
    },
};

use crate::render::{
    InkCamera, InkKit, PaletteBlend,
    effects::{Debris, Gust, Lifetime},
};

pub mod body;

pub struct GiantPlugin;

impl Plugin for GiantPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Tremor>()
            .add_message::<Rumble>()
            .add_systems(
                Update,
                (
                    (body::dress, body::animate, spread_from_mouth).chain(),
                    (omen, clear_view),
                    feel_impacts,
                    (show_warnings, fly_boulders, blow, show_impacts, show_wounds)
                        .run_if(resource_exists::<MonsterTuning>),
                )
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

/// Secousse à ressentir par la caméra. `strength` vaut 1 pour un choc violent à bout portant.
#[derive(Message, Clone, Copy, Debug)]
pub struct Tremor {
    pub at: Vec3,
    pub strength: f32,
}

/// Grondement du présage, entendu de partout.
#[derive(Message, Clone, Copy, Debug)]
pub struct Rumble {
    pub at: Vec3,
}

/// L'encre de la palette se répand depuis sa gueule.
fn spread_from_mouth(giants: Query<&body::Shown>, mut blend: ResMut<PaletteBlend>) {
    if let Some(shown) = giants.iter().next() {
        blend.origin = shown.0.mouth();
    }
}

fn hash(seed: f32) -> f32 {
    ((seed * 12.9898).sin() * 43_758.547).fract().abs()
}

struct Burst {
    at: Vec3,
    /// Étendue de départ des morceaux.
    spread: Vec3,
    count: usize,
    size: f32,
    speed: f32,
    seconds: f32,
}

/// Gerbe de morceaux. Quelques clartés différentes suffisent à la rendre lisible.
fn burst(commands: &mut Commands, kit: &mut InkKit, cube: &Mesh3d, seed: f32, burst: Burst) {
    let inks = [kit.ink(0.25, 0.0), kit.ink(0.9, 0.0), kit.ink(1.5, 0.2)];
    for index in 0..burst.count {
        let h = |salt: f32| hash(seed + index as f32 * 1.37 + salt);
        let angle = h(0.1) * TAU;
        let out = Vec3::new(angle.cos(), 0.6 + 1.5 * h(0.2), angle.sin());
        let offset = Vec3::new(h(0.3) - 0.5, h(0.4) - 0.5, h(0.5) - 0.5) * burst.spread;
        let size = burst.size * (0.35 + 0.9 * h(0.6));
        let seconds = burst.seconds * (0.6 + 0.4 * h(0.7));
        commands.spawn((
            cube.clone(),
            inks[index % inks.len()].clone(),
            NotShadowCaster,
            Transform::from_translation(burst.at + offset)
                .with_rotation(Quat::from_rotation_y(angle) * Quat::from_rotation_x(angle * 2.0))
                .with_scale(Vec3::new(size * 1.5, size * 0.7, size)),
            Debris(out * burst.speed * (0.4 + 0.8 * h(0.8))),
            Lifetime::fading(seconds),
            DespawnOnExit(AppState::InGame),
        ));
    }
}

/// Un gravat collé à l'objectif cacherait tout l'écran.
fn clear_view(
    cameras: Query<&GlobalTransform, With<InkCamera>>,
    mut debris: Query<(&Transform, &mut Visibility), With<Debris>>,
) {
    let Some(eye) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for (piece, mut visibility) in &mut debris {
        let close = piece.translation.distance(eye) < 2.5 + piece.scale.x;
        visibility.set_if_neq(if close {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

/// Secousses espacées, poussière qui tombe : rien ne dit encore d'où vient le danger.
fn omen(
    mut commands: Commands,
    phase: Res<MonsterPhase>,
    encounter: Res<Encounter>,
    time: Res<Time>,
    level: Option<Res<LevelData>>,
    mut kit: InkKit,
    cameras: Query<&GlobalTransform, With<InkCamera>>,
    mut tremors: MessageWriter<Tremor>,
    mut rumbles: MessageWriter<Rumble>,
) {
    /// Instants des secousses, de plus en plus rapprochées.
    const TIMES: [f32; 6] = [0.4, 5.0, 8.6, 11.4, 13.8, 16.0];
    let Some(eye) = cameras
        .iter()
        .next()
        .filter(|_| *phase == MonsterPhase::Omen)
    else {
        return;
    };
    // À l'intérieur, la poussière se détache du plafond.
    let ceiling = level.filter(|level| level.roof).map(|level| level.height);
    let (height, thickness) = ceiling.map_or((8.5, 3.0), |top| (top - 0.1, 0.1));
    let (now, before) = (encounter.elapsed, encounter.elapsed - time.delta_secs());
    for (index, at) in TIMES.iter().enumerate() {
        if !(before < *at && now >= *at) {
            continue;
        }
        let here = eye.translation();
        tremors.write(Tremor {
            at: here,
            strength: 0.28 + 0.07 * index as f32,
        });
        rumbles.write(Rumble { at: here });
        let ahead = here + eye.forward() * 9.0;
        let cube = kit.cube(Vec3::ONE);
        burst(
            &mut commands,
            &mut kit,
            &cube,
            index as f32 * 7.0,
            Burst {
                at: ahead.with_y(height),
                spread: Vec3::new(17.0, thickness, 22.0),
                count: 26 + 8 * index,
                size: 0.09,
                speed: 0.25,
                seconds: 1.5,
            },
        );
    }
}

/// Tout ce qui pèse fait trembler la caméra.
fn feel_impacts(
    mut steps: MessageReader<GiantStep>,
    mut strikes: MessageReader<StrikeLanded>,
    mut blocks: MessageReader<BlockBroken>,
    mut explosions: MessageReader<Exploded>,
    mut tremors: MessageWriter<Tremor>,
) {
    for step in steps.read() {
        tremors.write(Tremor {
            at: step.at,
            strength: 0.5,
        });
    }
    for strike in strikes.read() {
        tremors.write(Tremor {
            at: strike.at,
            strength: match strike.kind {
                AttackKind::Hurl => 0.6,
                AttackKind::Blast => 0.9,
                AttackKind::Slam => 1.1,
            },
        });
    }
    for block in blocks.read() {
        if block.kind == BlockKind::Building {
            tremors.write(Tremor {
                at: block.at,
                strength: 1.6,
            });
        }
    }
    for explosion in explosions.read() {
        tremors.write(Tremor {
            at: explosion.at,
            strength: 1.2,
        });
    }
}

/// Ombre au sol d'un impact annoncé : elle grandit jusqu'à l'anneau, puis le coup tombe.
#[derive(Component)]
struct Warning {
    attack: usize,
    rank: usize,
}

/// Débris en vol vers un impact annoncé.
#[derive(Component)]
struct Boulder {
    attack: usize,
    rank: usize,
    from: Vec3,
}

fn flat(at: Vec3, height: f32) -> Transform {
    Transform::from_translation(at.with_y(height)).with_rotation(Quat::from_rotation_x(-FRAC_PI_2))
}

fn show_warnings(
    mut commands: Commands,
    encounter: Res<Encounter>,
    tuning: Res<MonsterTuning>,
    mut kit: InkKit,
    giants: Query<&body::Shown>,
    mut shown: Query<(Entity, &Warning, &mut Transform, &Children)>,
    mut discs: Query<&mut Transform, Without<Warning>>,
) {
    let current = encounter
        .attack
        .as_ref()
        .and_then(|attack| Some((attack, tuning.attacks.get(&attack.kind)?)));
    let attack_id = encounter.count();
    let mut known = 0;
    for (entity, warning, _, children) in &mut shown {
        let strike = current
            .filter(|_| warning.attack == attack_id)
            .and_then(|(attack, rules)| Some((attack, rules, attack.strikes.get(warning.rank)?)));
        let Some((attack, rules, strike)) = strike.filter(|(.., strike)| !strike.landed) else {
            if warning.attack != attack_id || current.is_none() {
                commands.entity(entity).despawn();
            } else {
                // L'impact est passé : l'anneau disparaît, le rang reste compté.
                known = known.max(warning.rank + 1);
                commands.entity(entity).insert(Visibility::Hidden);
            }
            continue;
        };
        known = known.max(warning.rank + 1);
        let left = (strike.lands - attack.elapsed) / rules.warning;
        if let Some(mut disc) = children.first().and_then(|disc| discs.get_mut(*disc).ok()) {
            disc.scale = Vec3::splat((1.0 - left).clamp(0.12, 1.0));
        }
    }
    let Some((attack, rules)) = current else {
        return;
    };
    for (rank, strike) in attack.strikes.iter().enumerate().skip(known) {
        let radius = rules.radius;
        let disc = Mesh3d(kit.meshes.add(Circle::new(radius).mesh().resolution(40)));
        let ring = Mesh3d(
            kit.meshes
                .add(Annulus::new(radius - 0.16, radius).mesh().resolution(48)),
        );
        let (dark, bright) = (kit.ink(0.0, 0.0), kit.ink(1.0, 2.0));
        commands
            .spawn((
                Warning {
                    attack: attack_id,
                    rank,
                },
                flat(strike.at, 0.03),
                Visibility::default(),
                DespawnOnExit(AppState::InGame),
            ))
            .with_children(|parent| {
                parent.spawn((
                    disc,
                    dark,
                    NotShadowCaster,
                    Transform::from_scale(Vec3::splat(0.12)),
                ));
                parent.spawn((
                    ring,
                    bright,
                    NotShadowCaster,
                    Transform::from_xyz(0.0, 0.0, 0.02),
                ));
            });
        if attack.kind == AttackKind::Hurl
            && let Some(giant) = giants.iter().next()
        {
            let from = giant.0.hands[attack.hand] + Vec3::Y * 2.0;
            let rock = kit.cube(Vec3::new(3.4, 2.2, 2.6));
            let ink = kit.ink(0.7, 0.0);
            commands.spawn((
                Boulder {
                    attack: attack_id,
                    rank,
                    from,
                },
                rock,
                ink,
                Transform::from_translation(from),
                DespawnOnExit(AppState::InGame),
            ));
        }
    }
}

fn fly_boulders(
    mut commands: Commands,
    encounter: Res<Encounter>,
    tuning: Res<MonsterTuning>,
    mut boulders: Query<(Entity, &Boulder, &mut Transform)>,
) {
    for (entity, boulder, mut transform) in &mut boulders {
        let flight = encounter
            .attack
            .as_ref()
            .filter(|_| boulder.attack == encounter.count())
            .and_then(|attack| {
                let rules = tuning.attacks.get(&attack.kind)?;
                let strike = attack.strikes.get(boulder.rank)?;
                let left = (strike.lands - attack.elapsed) / rules.warning;
                (!strike.landed).then_some((strike.at, 1.0 - left))
            });
        let Some((to, t)) = flight else {
            commands.entity(entity).despawn();
            continue;
        };
        let arc = 4.0 * t * (1.0 - t) * 13.0;
        transform.translation = boulder.from.lerp(to, t) + Vec3::Y * arc;
        let spin = boulder.rank as f32 + t * 5.0;
        transform.rotation = Quat::from_euler(EulerRot::YXZ, spin, spin * 1.3, 0.4);
    }
}

/// Traits d'air : aspirés vers la gueule pendant l'inspiration, puis chassés dans la rue.
fn blow(
    mut commands: Commands,
    time: Res<Time>,
    encounter: Res<Encounter>,
    tuning: Res<MonsterTuning>,
    mut kit: InkKit,
    mut cube: Local<Option<Mesh3d>>,
    mut due: Local<f32>,
    mut seed: Local<f32>,
    giants: Query<&body::Shown>,
    cameras: Query<&GlobalTransform, With<InkCamera>>,
) {
    let (Some(giant), Some(eye)) = (giants.iter().next(), cameras.iter().next()) else {
        return;
    };
    let Some(attack) = &encounter.attack else {
        return;
    };
    let Some(rules) = tuning.attacks.get(&attack.kind) else {
        return;
    };
    let inhaling = attack.kind == AttackKind::Blast && attack.elapsed < rules.windup;
    if !inhaling && !attack.is_blowing(rules) {
        return;
    }
    let per_second = if inhaling { 45.0 } else { 230.0 };
    *due += per_second * time.delta_secs();
    let cube = cube.get_or_insert_with(|| kit.cube(Vec3::ONE)).clone();
    let ink = kit.ink(1.0, 2.0);
    let mouth = giant.0.mouth();
    let eye = eye.translation();
    while *due >= 1.0 {
        *due -= 1.0;
        *seed += 1.0;
        let h = |salt: f32| hash(*seed + salt);
        // Autour de la caméra, là où le joueur regarde passer l'air.
        let along = (mouth - eye).normalize_or(Vec3::NEG_Z);
        let near = eye
            + along * (4.0 + 34.0 * h(0.1))
            + Vec3::new(15.0 * (h(0.2) - 0.5), 5.5 * h(0.3) - 1.2, 0.0);
        let (heading, speed, length) = if inhaling {
            (mouth - near, 16.0, 1.3)
        } else {
            (near - mouth, 70.0, 5.0)
        };
        let heading = heading.normalize_or(along);
        commands.spawn((
            cube.clone(),
            ink.clone(),
            NotShadowCaster,
            Transform::from_translation(near)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, heading))
                .with_scale(Vec3::new(0.045, length, 0.045)),
            Gust(heading * speed),
            Lifetime::fading(0.32),
            DespawnOnExit(AppState::InGame),
        ));
    }
}

fn show_impacts(
    mut commands: Commands,
    mut kit: InkKit,
    tuning: Res<MonsterTuning>,
    mut strikes: MessageReader<StrikeLanded>,
    mut blocks: MessageReader<BlockBroken>,
    mut explosions: MessageReader<Exploded>,
    mut count: Local<f32>,
) {
    for strike in strikes.read() {
        *count += 1.0;
        let (pieces, size, speed) = match strike.kind {
            AttackKind::Hurl => (26, 0.32, 8.0),
            AttackKind::Slam => (48, 0.4, 10.0),
            AttackKind::Blast => continue,
        };
        let radius = tuning.attacks.get(&strike.kind).map_or(3.0, |a| a.radius);
        let cube = kit.cube(Vec3::ONE);
        burst(
            &mut commands,
            &mut kit,
            &cube,
            *count * 3.1,
            Burst {
                at: strike.at + Vec3::Y * 0.3,
                spread: Vec3::new(radius * 1.2, 0.4, radius * 1.2),
                count: pieces,
                size,
                speed,
                seconds: 1.5,
            },
        );
        // Cratère : il reste, pour que la rue raconte le passage.
        let crater = kit
            .meshes
            .add(Circle::new(radius * 0.72).mesh().resolution(9));
        commands.spawn((
            Mesh3d(crater),
            kit.ink(0.12, 0.0),
            NotShadowCaster,
            flat(strike.at, 0.012 + 0.0007 * (*count % 12.0))
                * Transform::from_rotation(Quat::from_rotation_z(*count)),
            DespawnOnExit(AppState::InGame),
        ));
    }
    for block in blocks.read() {
        *count += 1.0;
        let building = block.kind == BlockKind::Building;
        let cube = kit.cube(Vec3::ONE);
        burst(
            &mut commands,
            &mut kit,
            &cube,
            *count * 5.3,
            if building {
                Burst {
                    at: block.at + Vec3::Y * 10.0,
                    spread: Vec3::new(30.0, 20.0, 9.0),
                    count: 150,
                    size: 2.6,
                    speed: 9.0,
                    seconds: 3.0,
                }
            } else {
                Burst {
                    at: block.at + Vec3::Y * 0.8,
                    spread: Vec3::new(3.0, 1.0, 3.0),
                    count: 22,
                    size: 0.4,
                    speed: 6.0,
                    seconds: 1.1,
                }
            },
        );
    }
    for explosion in explosions.read() {
        *count += 1.0;
        let fire = kit.ink(1.0, 2.0);
        for index in 0..9 {
            let angle = index as f32 * 2.4;
            let offset = Vec3::new(angle.cos(), 0.5 + 0.5 * hash(angle), angle.sin());
            let ball = kit.meshes.add(Sphere::new(2.2 + 1.6 * hash(angle + 0.4)));
            commands.spawn((
                Mesh3d(ball),
                fire.clone(),
                NotShadowCaster,
                Transform::from_translation(explosion.at + offset * 2.4),
                Gust(offset * 5.0),
                Lifetime::fading(0.5 + 0.35 * hash(angle + 0.9)),
                DespawnOnExit(AppState::InGame),
            ));
        }
        commands.spawn((
            PointLight {
                intensity: 2.2 * 4.0 * PI,
                range: 34.0,
                ..default()
            },
            Transform::from_translation(explosion.at + Vec3::Y * 2.0),
            Lifetime::lasting(0.7),
            DespawnOnExit(AppState::InGame),
        ));
        let cube = kit.cube(Vec3::ONE);
        burst(
            &mut commands,
            &mut kit,
            &cube,
            *count * 9.1,
            Burst {
                at: explosion.at,
                spread: Vec3::splat(3.0),
                count: 60,
                size: 0.7,
                speed: 13.0,
                seconds: 1.8,
            },
        );
    }
}

/// Une balle qui ricoche fait une étincelle claire ; une balle qui blesse, une gerbe sombre.
fn show_wounds(
    mut commands: Commands,
    mut kit: InkKit,
    mut struck: MessageReader<GiantStruck>,
    mut count: Local<f32>,
) {
    for hit in struck.read() {
        *count += 1.0;
        let wounding = hit.kept > 0.0;
        let cube = kit.cube(Vec3::ONE);
        if wounding {
            burst(
                &mut commands,
                &mut kit,
                &cube,
                *count,
                Burst {
                    at: hit.at,
                    spread: Vec3::splat(1.0),
                    count: 16,
                    size: 0.9,
                    speed: 7.0,
                    seconds: 1.0,
                },
            );
        } else {
            let spark = kit.ink(1.0, 2.0);
            for index in 0..5 {
                let angle = *count + index as f32 * 1.9;
                let heading = Vec3::new(angle.cos(), 0.4 + hash(angle), angle.sin().abs());
                commands.spawn((
                    cube.clone(),
                    spark.clone(),
                    NotShadowCaster,
                    Transform::from_translation(hit.at)
                        .with_rotation(Quat::from_rotation_arc(Vec3::Y, heading.normalize()))
                        .with_scale(Vec3::new(0.07, 1.1, 0.07)),
                    Gust(heading * 12.0),
                    Lifetime::fading(0.18),
                    DespawnOnExit(AppState::InGame),
                ));
            }
        }
    }
}
