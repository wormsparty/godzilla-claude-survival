//! Caméra d'épaule : suit un joueur, se resserre à la visée et reste hors des murs.

use bevy::prelude::*;
use game_core::{
    AppState,
    avian3d::prelude::*,
    combat::{Aim, ShotFired},
    data::RonAssetPlugin,
    level::GameLayer,
    player::{Dodge, Momentum, PlayerId, PlayerTuning},
};
use serde::Deserialize;

use crate::{
    animation::CharacterModel,
    monster::Tremor,
    render::InkCamera,
    settings::{Settings, fraction},
};

pub struct ClientCameraPlugin;

impl Plugin for ClientCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<CameraTuning>::new("camera.ron"))
            .add_systems(
                Update,
                (kick, follow, shake, hide_close_model)
                    .chain()
                    .in_set(CameraSystems)
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<CameraTuning>)
                    .run_if(resource_exists::<PlayerTuning>),
            );
    }
}

/// Optique de départ. `follow` règle ensuite le champ de vision.
pub fn lens() -> Projection {
    Projection::Perspective(PerspectiveProjection {
        fov: 52f32.to_radians(),
        // L'épaule d'Inès passe très près de la caméra.
        near: 0.05,
        far: 2000.0,
        ..default()
    })
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CameraSystems;

/// Réglages chargés depuis `assets/data/main.camera.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct CameraTuning {
    explore: Framing,
    aim: Framing,
    sprint_fov: f32,
    aim_rate: f32,
    follow_rate: f32,
    recover_rate: f32,
    pitch: (f32, f32),
    collision_radius: f32,
    skin: f32,
    side_rate: f32,
    approach_rate: f32,
    turn_slope: f32,
    hide_distance: (f32, f32),
    recoil: Recoil,
    shake: Shake,
}

/// Secousses du monstre. Rotation seule : la caméra ne peut donc pas entrer dans un mur.
#[derive(Clone, Debug, Deserialize)]
struct Shake {
    /// Réglage de confort : 0 les supprime.
    intensity: f32,
    degrees: f32,
    decay: f32,
    /// Distance où une secousse ne compte plus que pour moitié.
    falloff: f32,
}

#[derive(Clone, Debug, Deserialize)]
struct Framing {
    offset: Vec3,
    fov: f32,
}

#[derive(Clone, Debug, Deserialize)]
struct Recoil {
    kick: f32,
    sideways: f32,
    rate: f32,
    recovery: f32,
}

#[derive(Component, Debug)]
#[require(InkCamera)]
pub struct ShoulderCamera {
    pub target: PlayerId,
    /// Orientation voulue par le joueur, en radians.
    pub yaw: f32,
    pub pitch: f32,
    /// 0 = exploration, 1 = visée.
    pub aim_blend: f32,
    /// Pieds du joueur, lissés.
    anchor: Option<Vec3>,
    /// Écart latéral retenu, en mètres : il se réduit quand un mur gêne le recul.
    side: f32,
    /// Part du recul disponible avant de toucher un mur.
    reach: f32,
    /// Part de course dans le champ de vision, lissée.
    running: f32,
    /// Distance de ce que montre le centre de l'écran, lissée, en mètres.
    focus: f32,
    /// Recul de l'arme : objectif puis valeur affichée (lacet, tangage).
    recoil_goal: Vec2,
    recoil: Vec2,
    shots: u32,
    /// Secousse restante, 0 à 1.
    tremor: f32,
}

impl ShoulderCamera {
    pub fn new(target: PlayerId, yaw: f32) -> Self {
        Self {
            target,
            yaw,
            pitch: 0.0,
            aim_blend: 0.0,
            anchor: None,
            side: 0.0,
            reach: 1.0,
            running: 0.0,
            focus: FOCUS.1,
            recoil_goal: Vec2::ZERO,
            recoil: Vec2::ZERO,
            shots: 0,
            tremor: 0.0,
        }
    }

    /// Tourne de `degrees` (droite, haut).
    pub fn turn(&mut self, degrees: Vec2, tuning: &CameraTuning) {
        let (low, high) = tuning.pitch;
        self.yaw = (self.yaw - degrees.x.to_radians()).rem_euclid(std::f32::consts::TAU);
        self.pitch =
            (self.pitch + degrees.y.to_radians()).clamp(low.to_radians(), high.to_radians());
    }

    fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw + self.recoil.x)
            * Quat::from_rotation_x(self.pitch + self.recoil.y)
    }

    pub fn direction(&self) -> Dir3 {
        Dir3::new(self.rotation() * Vec3::NEG_Z).unwrap_or(Dir3::NEG_Z)
    }

    /// Point montré par le viseur. Sa distance varie en douceur : le corps et la lampe, orientés
    /// vers lui, ne sautent pas quand le viseur passe d'un meuble proche au mur du fond.
    pub fn focus_point(&self, view: &Transform) -> Vec3 {
        view.translation + self.direction() * self.focus
    }
}

fn kick(
    time: Res<Time>,
    tuning: Res<CameraTuning>,
    mut shots: MessageReader<ShotFired>,
    mut cameras: Query<&mut ShoulderCamera>,
) {
    let recoil = &tuning.recoil;
    let dt = time.delta_secs();
    for mut camera in &mut cameras {
        camera
            .recoil_goal
            .smooth_nudge(&Vec2::ZERO, recoil.recovery, dt);
        let goal = camera.recoil_goal;
        camera.recoil.smooth_nudge(&goal, recoil.rate, dt);
    }
    for shot in shots.read() {
        for mut camera in cameras.iter_mut().filter(|c| c.target == shot.player) {
            camera.shots += 1;
            // Alternance irrégulière mais reproductible.
            let side = (camera.shots as f32 * 2.4).sin() * recoil.sideways;
            camera.recoil_goal += Vec2::new(side, recoil.kick) * std::f32::consts::PI / 180.0;
        }
    }
}

fn follow(
    time: Res<Time>,
    tuning: Res<CameraTuning>,
    body: Res<PlayerTuning>,
    settings: Res<Settings>,
    space: SpatialQuery,
    players: Query<(&PlayerId, &Transform, &Aim, &Momentum, &Dodge), Without<ShoulderCamera>>,
    mut cameras: Query<(&mut ShoulderCamera, &mut Transform, &mut Projection)>,
) {
    let dt = time.delta_secs();
    for (mut camera, mut view, mut projection) in &mut cameras {
        let Some((_, transform, aim, momentum, dodge)) =
            players.iter().find(|player| *player.0 == camera.target)
        else {
            continue;
        };
        let feet = body.body.feet(transform.translation);
        let mut anchor = camera.anchor.unwrap_or(feet);
        anchor.smooth_nudge(&feet, tuning.follow_rate, dt);
        if camera.anchor.is_none() {
            camera.side = tuning.explore.offset.x;
        }
        camera.anchor = Some(anchor);

        let wanted = if aim.raised > 0.0 && !dodge.is_active() {
            1.0
        } else {
            0.0
        };
        camera.aim_blend.smooth_nudge(&wanted, tuning.aim_rate, dt);
        let blend = camera.aim_blend;
        let offset = tuning.explore.offset.lerp(tuning.aim.offset, blend);

        // En visant, la position ne dépend plus que du regard : avec un lissage dans le temps, la
        // vue continuerait de glisser après l'arrêt de la souris, et le viseur avec elle.
        let firm = |rate: f32| rate / (1.0 - blend).max(0.01);

        // D'abord le décalage sur l'épaule, puis le recul : chacun s'arrête au premier mur.
        let rotation = camera.rotation();
        // L'ancre lissée peut couper un coin de mur : on part toujours du corps, qui est libre.
        let spine = feet + Vec3::Y * offset.y;
        let lag = anchor - feet;
        // La sphère rétrécit à chaque étape. À rayon égal, elle repartirait au contact du mur
        // précédent, et le recul basculerait entre rien et tout au moindre arrondi.
        let radius = tuning.collision_radius;
        let (neck, _) = slide(&space, spine, lag, radius + 2.0 * tuning.skin);
        let right = Quat::from_rotation_y(camera.yaw) * Vec3::X;
        let back = rotation * Vec3::Z * offset.z;
        // Au ras d'un mur, quelques degrés suffisent à le rencontrer. On sonde donc aussi ce que la
        // caméra heurterait en tournant encore, pour s'approcher en douceur, à l'avance.
        let probes: Vec<Probe> = AHEAD
            .iter()
            .flat_map(|degrees| [-degrees, *degrees])
            .chain([0.0])
            .map(|degrees: f32| {
                let angle = degrees.to_radians();
                let turn = Quat::from_rotation_y(angle);
                let right = turn * right;
                let (_, open) = slide(&space, neck, right * offset.x, radius + tuning.skin);
                Probe {
                    right,
                    back: turn * back,
                    widest: offset.x * open,
                    slack: tuning.turn_slope * angle.abs() / offset.z,
                }
            })
            .collect();
        let reach_at = |side: f32| {
            probes
                .iter()
                .map(|probe| {
                    let shoulder = neck + probe.right * side.min(probe.widest);
                    slide(&space, shoulder, probe.back, radius).1 + probe.slack
                })
                .fold(1.0, f32::min)
        };
        let widest = probes.last().map_or(0.0, |straight| straight.widest);
        let goal = best_side(widest, |side| reach_at(side) * offset.z);
        camera.side.smooth_nudge(&goal, firm(tuning.side_rate), dt);
        camera.side = camera.side.min(widest);
        let shoulder = neck + right * camera.side;
        let (_, free) = slide(&space, shoulder, back, radius);
        let goal = reach_at(camera.side);
        let rate = if goal < camera.reach {
            tuning.approach_rate
        } else {
            tuning.recover_rate
        };
        camera.reach.smooth_nudge(&goal, firm(rate), dt);
        camera.reach = camera.reach.min(free);
        view.translation = shoulder + back * camera.reach;
        view.rotation = rotation;

        // On ignore ce qui se trouve entre la caméra et Inès.
        let skip = offset.z * camera.reach;
        let sight = camera.direction();
        let hit = space.cast_ray(
            view.translation + sight * skip,
            sight,
            FOCUS.1,
            true,
            &SpatialQueryFilter::from_mask([GameLayer::World, GameLayer::Hostile]),
        );
        let seen = hit.map_or(FOCUS.1, |hit| hit.distance) + skip;
        camera
            .focus
            .smooth_nudge(&seen.clamp(FOCUS.0, FOCUS.1), FOCUS_RATE, dt);

        if let Projection::Perspective(lens) = &mut *projection {
            let running = (momentum.0.length() - body.movement.walk_speed)
                / (body.movement.sprint_speed - body.movement.walk_speed);
            camera
                .running
                .smooth_nudge(&running.clamp(0.0, 1.0), tuning.aim_rate, dt);
            // `blend` est déjà lissé : un second lissage retarderait la fin du zoom.
            let fov =
                tuning.explore.fov.lerp(tuning.aim.fov, blend) + tuning.sprint_fov * camera.running;
            lens.fov = (fov + settings.field_of_view as f32).to_radians();
        }
    }
}

/// Oscillation lente et douce plutôt qu'un bruit nerveux : on sent la masse, sans nausée.
fn shake(
    time: Res<Time>,
    tuning: Res<CameraTuning>,
    settings: Res<Settings>,
    mut tremors: MessageReader<Tremor>,
    mut cameras: Query<(&mut ShoulderCamera, &mut Transform)>,
) {
    let rules = &tuning.shake;
    let t = time.elapsed_secs();
    for tremor in tremors.read() {
        for (mut camera, view) in &mut cameras {
            let distance = view.translation.distance(tremor.at);
            let felt = tremor.strength / (1.0 + distance / rules.falloff);
            camera.tremor = camera.tremor.max(felt.min(1.0));
        }
    }
    for (mut camera, mut view) in &mut cameras {
        let size = camera.tremor
            * rules.intensity
            * fraction(settings.camera_shake)
            * rules.degrees.to_radians();
        let sway = Vec3::new(
            (t * 31.0).sin() + 0.6 * (t * 47.0 + 1.0).sin(),
            0.7 * (t * 27.0 + 2.0).sin() + 0.4 * (t * 41.0).sin(),
            0.5 * (t * 23.0 + 0.5).sin(),
        ) * size;
        view.rotation *= Quat::from_euler(EulerRot::YXZ, sway.y, sway.x, sway.z);
        camera
            .tremor
            .smooth_nudge(&0.0, rules.decay, time.delta_secs());
    }
}

/// Bornes de la distance visée, en mètres, et vitesse à laquelle elle s'ajuste.
const FOCUS: (f32, f32) = (1.8, 30.0);
const FOCUS_RATE: f32 = 12.0;

/// Angles sondés de chaque côté, en degrés, pour anticiper un mur.
const AHEAD: [f32; 5] = [2.0, 5.0, 10.0, 17.0, 26.0];

/// Trajet de la caméra si elle tournait d'un petit angle.
struct Probe {
    right: Vec3,
    back: Vec3,
    /// Écart latéral possible avant un mur, en mètres.
    widest: f32,
    /// Part de recul tolérée en plus, car il reste à tourner.
    slack: f32,
}

/// Écart latéral qui garde à la fois du recul et une vue dégagée par-dessus l'épaule.
///
/// Moyenne très contrastée de plusieurs essais, et non le meilleur d'entre eux : le résultat
/// varie ainsi sans saut quand la caméra tourne.
fn best_side(widest: f32, reach_at: impl Fn(f32) -> f32) -> f32 {
    const TRIES: u8 = 6;
    const CONTRAST: i32 = 24;
    let tries: Vec<(f32, f32)> = (0..=TRIES)
        .map(|index| {
            let side = widest * f32::from(index) / f32::from(TRIES);
            (side, (reach_at(side) + 0.1) * (side + 0.3))
        })
        .collect();
    let best = tries.iter().fold(f32::EPSILON, |best, t| best.max(t.1));
    let (sum, total) = tries
        .iter()
        .fold((0.0, 0.0), |(sum, total), (side, score)| {
            let weight = (score / best).powi(CONTRAST);
            (sum + side * weight, total + weight)
        });
    if total > 0.0 { sum / total } else { 0.0 }
}

/// Déplace une sphère jusqu'au premier mur. Renvoie le point atteint et la part parcourue.
fn slide(space: &SpatialQuery, from: Vec3, path: Vec3, radius: f32) -> (Vec3, f32) {
    let Ok((direction, length)) = Dir3::new_and_length(path) else {
        return (from, 1.0);
    };
    let hit = space.cast_shape(
        &Collider::sphere(radius),
        from,
        Quat::IDENTITY,
        direction,
        &ShapeCastConfig::from_max_distance(length),
        &SpatialQueryFilter::from_mask(GameLayer::World),
    );
    let free = hit.map_or(1.0, |hit| (hit.distance / length).clamp(0.0, 1.0));
    (from + path * free, free)
}

fn hide_close_model(
    tuning: Res<CameraTuning>,
    cameras: Query<(&ShoulderCamera, &Transform)>,
    players: Query<(&PlayerId, &Transform)>,
    mut models: Query<(&CharacterModel, &mut Visibility)>,
) {
    for (model, mut visibility) in &mut models {
        let Ok((id, player)) = players.get(model.player) else {
            continue;
        };
        let covered = cameras.iter().any(|(camera, view)| {
            let gap = (view.translation - player.translation).xz().length();
            // Deux seuils, pour ne pas clignoter à la limite.
            let (hide, show) = tuning.hide_distance;
            let limit = if *visibility == Visibility::Hidden {
                show
            } else {
                hide
            };
            camera.target == *id && gap < limit
        });
        visibility.set_if_neq(if covered || !model.dressed {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{
        mesh::MeshPlugin, state::app::StatesPlugin, time::TimeUpdateStrategy,
        transform::TransformPlugin,
    };

    use super::*;

    const HALF_ROOM: f32 = 2.0;
    const CEILING: f32 = 2.6;

    fn room() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            StatesPlugin,
            PhysicsPlugins::default(),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(
            ron::from_str::<CameraTuning>(include_str!("../../../../assets/data/main.camera.ron"))
                .unwrap(),
        )
        .insert_resource(
            ron::from_str::<PlayerTuning>(include_str!("../../../../assets/data/main.player.ron"))
                .unwrap(),
        )
        .init_resource::<Settings>()
        .add_systems(Update, follow);
        app.finish();
        app.cleanup();
        let span = 2.0 * HALF_ROOM + 0.4;
        let wall = HALF_ROOM + 0.1;
        for (center, size) in [
            (Vec3::new(wall, 1.3, 0.0), Vec3::new(0.2, 3.0, span)),
            (Vec3::new(-wall, 1.3, 0.0), Vec3::new(0.2, 3.0, span)),
            (Vec3::new(0.0, 1.3, wall), Vec3::new(span, 3.0, 0.2)),
            (Vec3::new(0.0, 1.3, -wall), Vec3::new(span, 3.0, 0.2)),
            (Vec3::new(0.0, -0.1, 0.0), Vec3::new(span, 0.2, span)),
            (
                Vec3::new(0.0, CEILING + 0.1, 0.0),
                Vec3::new(span, 0.2, span),
            ),
            // Un pilier au milieu, pour les angles saillants.
            (Vec3::new(0.0, 1.3, 0.0), Vec3::new(0.5, 3.0, 0.5)),
        ] {
            app.world_mut().spawn((
                RigidBody::Static,
                Collider::cuboid(size.x, size.y, size.z),
                Transform::from_translation(center),
            ));
        }
        app
    }

    /// Le plan proche de la caméra ne doit jamais entamer un mur, même quand Inès file le long
    /// des angles pendant que le joueur tourne la tête.
    #[test]
    fn the_camera_never_enters_a_wall() {
        let mut app = room();
        let body = app.world().resource::<PlayerTuning>().body.clone();
        let player = app
            .world_mut()
            .spawn((PlayerId(0), Transform::default()))
            .id();
        let camera = app
            .world_mut()
            .spawn((ShoulderCamera::new(PlayerId(0), 0.0), Projection::default()))
            .id();
        app.update();
        app.update();

        // Distance du centre du plan proche à son coin, pour une image 16/9 et 59 degrés.
        let margin = 0.05 * (1.0 + (0.566f32 * 0.566) * (1.0 + 1.78 * 1.78)).sqrt();
        let reach = HALF_ROOM - body.radius;
        for step in 0..6000 {
            let t = step as f32;
            // Tour du pilier au ras des murs, à 7 m/s, en changeant de sens de rotation.
            let lap = (t * 7.0 / 60.0 / (8.0 * reach)).fract() * 4.0;
            let along = (lap.fract() * 2.0 - 1.0) * reach;
            let (x, z) = match lap as u32 {
                0 => (along, -reach),
                1 => (reach, along),
                2 => (-along, reach),
                _ => (-reach, -along),
            };
            let raised = if (step / 90) % 2 == 0 { 1.0 } else { 0.0 };
            let mut entity = app.world_mut().entity_mut(player);
            entity.get_mut::<Transform>().unwrap().translation =
                Vec3::new(x, body.center_height(), z);
            entity.get_mut::<Aim>().unwrap().raised = raised;
            let mut entity = app.world_mut().entity_mut(camera);
            let mut shoulder = entity.get_mut::<ShoulderCamera>().unwrap();
            shoulder.yaw = t * 0.037;
            shoulder.pitch = (t * 0.013).sin() * 1.08;
            app.update();

            let at = app.world().get::<Transform>(camera).unwrap().translation;
            let outside = at.x.abs().max(at.z.abs()) > HALF_ROOM - margin
                || at.y < margin
                || at.y > CEILING - margin;
            let in_pillar = at.x.abs().max(at.z.abs()) < 0.25 + margin;
            assert!(!outside && !in_pillar, "image {step} : caméra en {at}");
        }
    }

    /// Souris immobile, viseur immobile : sinon on ne peut pas ajuster un tir près d'un mur.
    #[test]
    fn the_aimed_view_stops_with_the_mouse() {
        let mut app = room();
        let body = app.world().resource::<PlayerTuning>().body.clone();
        let player = app
            .world_mut()
            .spawn((PlayerId(0), Transform::default()))
            .id();
        let camera = app
            .world_mut()
            .spawn((ShoulderCamera::new(PlayerId(0), 0.0), Projection::default()))
            .id();
        let mut worst = 0.0f32;
        for (x, z) in [(1.2, 1.2), (-1.5, 0.3), (0.8, -1.4)] {
            let mut entity = app.world_mut().entity_mut(player);
            entity.get_mut::<Transform>().unwrap().translation =
                Vec3::new(x, body.center_height(), z);
            entity.get_mut::<Aim>().unwrap().raised = 1.0;
            for _ in 0..60 {
                app.update();
            }
            for turn in 0..24 {
                let mut views = [Vec3::ZERO; 2];
                for step in 0..40 {
                    let mut entity = app.world_mut().entity_mut(camera);
                    let mut shoulder = entity.get_mut::<ShoulderCamera>().unwrap();
                    // Un geste vif d'un dixième de seconde, puis plus rien.
                    if step < 6 {
                        shoulder.yaw = (turn as f32 * 6.0 + step as f32 + 1.0) * 0.0436;
                    }
                    app.update();
                    let at = app.world().get::<Transform>(camera).unwrap().translation;
                    if step == 6 {
                        views[0] = at;
                    }
                    views[1] = at;
                }
                worst = worst.max(views[0].distance(views[1]));
            }
        }
        println!("glissement après l'arrêt : {worst:.4} m");
        assert!(worst < 0.01, "la vue glisse encore de {worst} m");
    }

    /// Tourner lentement la tête dans un couloir étroit ne doit provoquer ni à-coup ni va-et-vient.
    #[test]
    fn turning_in_a_corridor_is_steady() {
        let mut app = room();
        // Un second mur ramène le passage à 1,4 m, comme dans la salle d'essai.
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(0.2, 3.0, 4.0),
            Transform::from_xyz(HALF_ROOM - 1.5, 1.3, 0.0),
        ));
        let body = app.world().resource::<PlayerTuning>().body.clone();
        let player = app
            .world_mut()
            .spawn((PlayerId(0), Transform::default()))
            .id();
        let camera = app
            .world_mut()
            .spawn((ShoulderCamera::new(PlayerId(0), 0.0), Projection::default()))
            .id();
        let mut worst = (0.0f32, String::new());
        let mut reversals = 0;
        for raised in [0.0, 1.0] {
            for across in [-0.38, -0.2, 0.0, 0.2, 0.38] {
                for pitch in [-0.3, 0.0, 0.2] {
                    let at = Vec3::new(HALF_ROOM - 0.7 + across, body.center_height(), 0.0);
                    let mut entity = app.world_mut().entity_mut(player);
                    entity.get_mut::<Transform>().unwrap().translation = at;
                    entity.get_mut::<Aim>().unwrap().raised = raised;
                    let mut last: Option<(f32, f32)> = None;
                    // 90 degrés par seconde, après une demi-seconde de mise en place.
                    for step in 0..300 {
                        let turned = (step as f32 - 30.0).max(0.0) * 1.5f32.to_radians();
                        let mut entity = app.world_mut().entity_mut(camera);
                        let mut shoulder = entity.get_mut::<ShoulderCamera>().unwrap();
                        shoulder.yaw = turned;
                        shoulder.pitch = pitch;
                        app.update();
                        let view = app.world().get::<Transform>(camera).unwrap().translation;
                        let gap = view.distance(at.with_y(view.y));
                        let change = last.map_or(0.0, |(before, _)| gap - before);
                        if step > 30 {
                            let (_, previous) = last.unwrap();
                            // Passer d'un léger recul à un léger rapprochement est normal.
                            if change * previous < 0.0 && change.abs().min(previous.abs()) > 0.02 {
                                reversals += 1;
                            }
                            if change.abs() > worst.0 {
                                let turned = turned.to_degrees();
                                worst = (
                                    change.abs(),
                                    format!(
                                        "visée {raised}, écart {across}, tangage {pitch}, {turned} degrés"
                                    ),
                                );
                            }
                        }
                        last = Some((gap, change));
                    }
                }
            }
        }
        println!(
            "pire saut {:.3} m ({}), inversions {reversals}",
            worst.0, worst.1
        );
        assert!(reversals == 0, "{reversals} inversions brusques");
        assert!(worst.0 < 0.15, "saut de {} m : {}", worst.0, worst.1);
    }
}
