//! Modèle d'Inès et mélange de ses animations, à partir de l'état de la simulation.
//!
//! Le corps est coupé à la taille : les jambes suivent le déplacement, le buste suit l'arme.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::{
    animation::{AnimationTargetId, graph::AnimationNodeIndex},
    app::AnimationSystems,
    gltf::{Gltf, GltfMaterialName},
    platform::collections::HashMap,
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use bevy_asset_loader::prelude::*;
use game_core::{
    AppState,
    combat::{Aim, Health, ShotFired, Switch, Weapon, WeaponCatalog, WeaponKind},
    data::RonAssetPlugin,
    inventory::Inventory,
    player::{Condition, Dodge, Facing, Momentum, PlayerId, PlayerIntent, PlayerTuning, Vitals},
};
use serde::Deserialize;

use crate::{
    camera::{CameraSystems, ShoulderCamera},
    render::InkKit,
};

pub struct ClientAnimationPlugin;

impl Plugin for ClientAnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<CharacterLook>::new("character.ron"))
            .add_message::<Footstep>()
            .add_systems(
                Update,
                (attach_models, animate, show_held)
                    .chain()
                    .after(CameraSystems)
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                PostUpdate,
                twist_waist
                    .after(AnimationSystems)
                    .before(TransformSystems::Propagate),
            );
    }
}

#[derive(AssetCollection, Resource)]
pub struct CharacterAssets {
    #[asset(path = "models/ines.glb")]
    body: Handle<Gltf>,
    #[asset(path = "models/pistol.glb")]
    pistol: Handle<Gltf>,
    #[asset(path = "models/shotgun.glb")]
    shotgun: Handle<Gltf>,
    #[asset(path = "data/ines.character.ron")]
    look: Handle<CharacterLook>,
}

/// Réglages chargés depuis `assets/data/ines.character.ron`.
#[derive(Asset, TypePath, Clone, Debug, Deserialize)]
pub struct CharacterLook {
    surfaces: HashMap<String, f32>,
    strides: Strides,
    cadence: Cadence,
    footfalls: (f32, f32),
    leg_twist: f32,
    blend_rate: f32,
    dodge_span: (f32, f32),
    recoil: ArmRecoil,
    /// Buste penché vers l'avant, en degrés : blessée, critique, au moment d'un coup reçu.
    stoop: (f32, f32, f32),
}

/// Allure à une vitesse donnée : parts de course et de sprint, puis cycles par seconde.
struct Gait {
    jog: f32,
    sprint: f32,
    cadence: f32,
}

impl CharacterLook {
    fn surface(&self, name: &str) -> Option<(f32, f32)> {
        self.surfaces.get(name).map(|brightness| (*brightness, 0.0))
    }

    fn gait(&self, speed: f32, walk_speed: f32, sprint_speed: f32) -> Gait {
        let strides = &self.strides;
        let stride = speed / (self.cadence.base + self.cadence.per_speed * speed);
        let jog = ((stride - strides.walk) / (strides.jog - strides.walk)).clamp(0.0, 1.0);
        let sprint = ((speed - walk_speed) / (sprint_speed - walk_speed)).clamp(0.0, 1.0);
        let stride = strides
            .walk
            .lerp(strides.jog, jog)
            .lerp(strides.sprint, sprint);
        Gait {
            jog,
            sprint,
            cadence: speed / stride * 1f32.lerp(self.cadence.sprint, sprint),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct Strides {
    walk: f32,
    jog: f32,
    sprint: f32,
}

#[derive(Clone, Debug, Deserialize)]
struct Cadence {
    base: f32,
    per_speed: f32,
    sprint: f32,
}

#[derive(Clone, Debug, Deserialize)]
struct ArmRecoil {
    angle: f32,
    shotgun_angle: f32,
    recovery: f32,
}

/// Un pied touche le sol.
#[derive(Message, Clone, Copy, Debug)]
pub struct Footstep {
    pub at: Vec3,
    /// Vitesse du joueur, pour doser le volume.
    pub speed: f32,
}

/// Apparence d'un joueur, enfant de son entité de simulation.
#[derive(Component)]
pub struct CharacterModel {
    pub player: Entity,
    /// Faux tant que les matériaux encrés ne sont pas posés.
    pub dressed: bool,
    /// En visant : écart restant entre le corps et le regard, en radians.
    lag: Option<f32>,
}

/// Arme d'un joueur : dans sa main, ou rangée sur lui. Une seule des deux places est visible.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponMount {
    pub kind: WeaponKind,
    pub stowed: bool,
}

impl WeaponMount {
    /// Bouche du canon dans le repère de l'arme.
    pub fn muzzle(self) -> Vec3 {
        match self.kind {
            WeaponKind::Shotgun => Vec3::new(0.0, 0.056, -0.575),
            WeaponKind::Pistol => Vec3::new(0.0, 0.052, -0.155),
        }
    }
}

/// Garde-main du fusil, qui coulisse avec la main gauche.
#[derive(Component)]
struct Pump(Entity);

#[derive(Component)]
struct Rig {
    player: Entity,
    nodes: Nodes,
    pelvis: Entity,
    waist: Entity,
    durations: HashMap<&'static str, f32>,
    phase: f32,
    moving: f32,
    armed: f32,
    reloading: f32,
    dodging: f32,
    recoil: f32,
    /// 0 = pistolet en main, 1 = fusil.
    long: f32,
    /// Geste pour ranger ou sortir une arme.
    stowing: f32,
    /// Temps depuis le dernier coup de fusil, tant que la pompe n'est pas revenue.
    pumping: Option<f32>,
    dying: f32,
    stoop: f32,
    /// Torsion des jambes par rapport au buste, en radians.
    twist: f32,
}

struct Nodes {
    lower: HashMap<&'static str, AnimationNodeIndex>,
    upper: HashMap<&'static str, AnimationNodeIndex>,
}

const LOWER_CLIPS: [&str; 7] = [
    "idle",
    "walk",
    "jog",
    "sprint",
    "pistol_idle",
    "dodge",
    "death",
];
const UPPER_CLIPS: [&str; 18] = [
    "idle",
    "walk",
    "jog",
    "sprint",
    "aim",
    "aim_up",
    "aim_down",
    "reload",
    "dodge",
    "death",
    "shotgun_carry",
    "shotgun_aim",
    "shotgun_aim_up",
    "shotgun_aim_down",
    "shotgun_reload",
    "shotgun_pump",
    "stow_pistol",
    "stow_shotgun",
];
/// Inclinaison des poses « haut » et « bas » du fusil, en degrés : `SHOTGUN_PITCH` dans `ines.py`.
const SHOTGUN_PITCH: f32 = 60.0;

/// Recul du garde-main, en mètres. Les instants sont ceux des mains dans `ines.py`.
fn pump_offset(weapon: &Weapon, since_shot: Option<f32>, reload: f32, pump_seconds: f32) -> f32 {
    const TRAVEL: f32 = 0.075;
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let pulled = match since_shot {
        _ if weapon.is_reloading() => {
            ease((reload - 0.84) / 0.04) * (1.0 - ease((reload - 0.88) / 0.05))
        }
        Some(elapsed) => {
            let t = elapsed / pump_seconds;
            ease((t - 0.32) / 0.2) * (1.0 - ease((t - 0.58) / 0.22))
        }
        None => 0.0,
    };
    pulled * TRAVEL
}
/// Groupes de masque : un nœud qui porte ce bit n'anime pas ces os.
const UPPER_GROUP: u32 = 0;
const LOWER_GROUP: u32 = 1;

fn attach_models(
    mut commands: Commands,
    assets: Res<CharacterAssets>,
    gltfs: Res<Assets<Gltf>>,
    players: Query<Entity, Added<PlayerId>>,
) {
    for player in &players {
        let Some(scene) = gltfs
            .get(&assets.body)
            .and_then(|g| g.default_scene.clone())
        else {
            error!("modèle d'Inès illisible");
            continue;
        };
        commands.entity(player).insert(Visibility::default());
        commands
            .spawn((
                CharacterModel {
                    player,
                    dressed: false,
                    lag: None,
                },
                // Les matériaux d'origine donneraient des couleurs absurdes : voir InkMaterial.
                Visibility::Hidden,
                WorldAssetRoot(scene),
                ChildOf(player),
            ))
            .observe(assemble);
    }
}

fn assemble(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    assets: Res<CharacterAssets>,
    looks: Res<Assets<CharacterLook>>,
    gltfs: Res<Assets<Gltf>>,
    clips: Res<Assets<AnimationClip>>,
    mut kit: InkKit,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut models: Query<&mut CharacterModel>,
    children: Query<&Children>,
    names: Query<&Name>,
    targets: Query<&AnimationTargetId>,
    mut animators: Query<(Entity, &mut AnimationPlayer)>,
    materials_of: Query<&GltfMaterialName>,
) {
    let (Some(look), Some(gltf), Ok(mut model)) = (
        looks.get(&assets.look),
        gltfs.get(&assets.body),
        models.get_mut(ready.entity),
    ) else {
        return;
    };
    dress(
        &mut commands,
        &mut kit,
        ready.entity,
        |name| look.surface(name),
        &children,
        &materials_of,
    );
    model.dressed = true;

    let named = |name: &str| {
        children
            .iter_descendants(ready.entity)
            .find(|entity| names.get(*entity).is_ok_and(|n| n.as_str() == name))
    };
    let (Some(pelvis), Some(waist), Some(hand), Some(holster), Some(sling)) = (
        named("pelvis"),
        named("spine_01"),
        named("weapon"),
        named("stow_pistol"),
        named("stow_shotgun"),
    ) else {
        error!("squelette d'Inès incomplet");
        return;
    };

    let mut graph = AnimationGraph::new();
    for bone in children.iter_descendants(ready.entity) {
        if let Ok(target) = targets.get(bone) {
            graph.add_target_to_mask_group(*target, LOWER_GROUP);
        }
    }
    for bone in std::iter::once(waist).chain(children.iter_descendants(waist)) {
        if let Ok(target) = targets.get(bone) {
            graph.mask_groups.insert(*target, 1 << UPPER_GROUP);
        }
    }
    let root = graph.root;
    let lower = graph.add_blend_with_mask(1 << UPPER_GROUP, 1.0, root);
    let upper = graph.add_blend_with_mask(1 << LOWER_GROUP, 1.0, root);
    let mut durations = HashMap::default();
    let mut layer = |clip_names: &[&'static str], parent| {
        let mut nodes = HashMap::default();
        for name in clip_names {
            let Some(clip) = gltf.named_animations.get(*name) else {
                error!("animation absente : {name}");
                continue;
            };
            durations.insert(*name, clips.get(clip).map_or(1.0, |c| c.duration()));
            nodes.insert(*name, graph.add_clip(clip.clone(), 1.0, parent));
        }
        nodes
    };
    let nodes = Nodes {
        lower: layer(&LOWER_CLIPS, lower),
        upper: layer(&UPPER_CLIPS, upper),
    };

    for entity in children.iter_descendants(ready.entity) {
        let Ok((animator, mut player)) = animators.get_mut(entity) else {
            continue;
        };
        for index in nodes.lower.values().chain(nodes.upper.values()) {
            // `animate` fixe lui-même la position de lecture.
            player.play(*index).set_speed(0.0).set_weight(0.0);
        }
        commands.entity(animator).insert((
            AnimationGraphHandle(graphs.add(graph)),
            Rig {
                player: model.player,
                nodes,
                pelvis,
                waist,
                durations,
                phase: 0.0,
                moving: 0.0,
                armed: 0.0,
                reloading: 0.0,
                dodging: 0.0,
                recoil: 0.0,
                long: 0.0,
                stowing: 0.0,
                pumping: None,
                dying: 0.0,
                stoop: 0.0,
                twist: 0.0,
            },
        ));
        break;
    }

    for (kind, handle, place) in [
        (WeaponKind::Pistol, &assets.pistol, holster),
        (WeaponKind::Shotgun, &assets.shotgun, sling),
    ] {
        let Some(scene) = gltfs.get(handle).and_then(|g| g.default_scene.clone()) else {
            error!("arme illisible : {kind:?}");
            continue;
        };
        for (stowed, bone) in [(false, hand), (true, place)] {
            commands
                .spawn((
                    WeaponMount { kind, stowed },
                    Visibility::Hidden,
                    WorldAssetRoot(scene.clone()),
                    // L'axe Y de l'os suit le canon, Z est le haut. Le modèle pointe vers -Z.
                    Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    ChildOf(bone),
                ))
                .observe(dress_weapon);
        }
    }
}

/// Les armes possédées se voient toutes : l'une en main, l'autre à la hanche ou dans le dos.
fn show_held(
    players: Query<(&Weapon, &Inventory)>,
    models: Query<&CharacterModel>,
    parents: Query<&ChildOf>,
    mut mounts: Query<(Entity, &WeaponMount, &mut Visibility)>,
) {
    for (entity, mount, mut visibility) in &mut mounts {
        let Some((weapon, inventory)) = parents
            .iter_ancestors(entity)
            .find_map(|parent| models.get(parent).ok())
            .and_then(|model| players.get(model.player).ok())
        else {
            continue;
        };
        let shown = if mount.kind == weapon.kind {
            !mount.stowed
        } else {
            mount.stowed && inventory.find(mount.kind.item()).is_some()
        };
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn dress_weapon(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    assets: Res<CharacterAssets>,
    looks: Res<Assets<CharacterLook>>,
    mut kit: InkKit,
    children: Query<&Children>,
    names: Query<&Name>,
    materials_of: Query<&GltfMaterialName>,
    parents: Query<&ChildOf>,
    models: Query<&CharacterModel>,
) {
    let player = parents
        .iter_ancestors(ready.entity)
        .find_map(|parent| models.get(parent).ok())
        .map(|model| model.player);
    let pump = children
        .iter_descendants(ready.entity)
        .find(|part| names.get(*part).is_ok_and(|name| name.as_str() == "pump"));
    if let (Some(player), Some(pump)) = (player, pump) {
        commands.entity(pump).insert(Pump(player));
    }
    if let Some(look) = looks.get(&assets.look) {
        dress(
            &mut commands,
            &mut kit,
            ready.entity,
            |name| look.surface(name),
            &children,
            &materials_of,
        );
    }
}

/// Remplace les matériaux du glTF par des matériaux encrés, hachurés selon les UV. `surface`
/// donne la clarté et la lueur de chaque nom de matériau.
pub fn dress(
    commands: &mut Commands,
    kit: &mut InkKit,
    root: Entity,
    surface: impl Fn(&str) -> Option<(f32, f32)>,
    children: &Query<&Children>,
    materials_of: &Query<&GltfMaterialName>,
) {
    for part in children.iter_descendants(root) {
        let Ok(name) = materials_of.get(part) else {
            continue;
        };
        let (brightness, glow) = surface(&name.0).unwrap_or_else(|| {
            warn!("matériau sans clarté : {}", name.0);
            (1.0, 0.0)
        });
        commands
            .entity(part)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(kit.skin(brightness, glow));
    }
}

fn animate(
    time: Res<Time>,
    assets: Res<CharacterAssets>,
    looks: Res<Assets<CharacterLook>>,
    tuning: Res<PlayerTuning>,
    catalog: Res<WeaponCatalog>,
    players: Query<(
        &PlayerId,
        &PlayerIntent,
        &Facing,
        &Momentum,
        &Aim,
        &Dodge,
        &Weapon,
        &Transform,
        &Vitals,
        &Health,
    )>,
    cameras: Query<(&ShoulderCamera, &Transform), Without<PlayerId>>,
    mut models: Query<
        (&mut CharacterModel, &mut Transform),
        (Without<PlayerId>, Without<ShoulderCamera>),
    >,
    mut pumps: Query<
        (&Pump, &mut Transform),
        (
            Without<PlayerId>,
            Without<ShoulderCamera>,
            Without<CharacterModel>,
        ),
    >,
    mut rigs: Query<(&mut Rig, &mut AnimationPlayer)>,
    mut shots: MessageReader<ShotFired>,
    mut footsteps: MessageWriter<Footstep>,
) {
    let Some(look) = looks.get(&assets.look) else {
        return;
    };
    let dt = time.delta_secs();
    // La visée du joueur local suit la caméra à chaque image. La simulation, elle, avance à 60 Hz :
    // sur un écran plus rapide, l'arme tremblerait devant le viseur.
    let sight = |id: &PlayerId, body: &Transform| {
        let (camera, view) = cameras.iter().find(|(camera, _)| camera.target == *id)?;
        let path = camera.focus_point(view) - tuning.body.eye(body.translation);
        path.try_normalize()
    };
    for (mut model, mut transform) in &mut models {
        let Ok((id, intent, facing, _, _, dodge, weapon, at, vitals, _)) =
            players.get(model.player)
        else {
            continue;
        };
        // Le modèle regarde vers +Z.
        let flip = Quat::from_rotation_y(PI);
        let aiming =
            intent.aiming && !dodge.is_active() && vitals.hands_free() && !weapon.is_switching();
        if let Some(direction) = sight(id, at).filter(|_| aiming) {
            let goal = Facing(Facing::yaw_of(direction)).rotation();
            let mut lag = model.lag.unwrap_or_else(|| {
                Facing::yaw_of(goal.inverse() * transform.rotation * flip * Vec3::NEG_Z)
            });
            lag.smooth_nudge(&0.0, 22.0, dt);
            model.lag = Some(lag);
            transform.rotation = Quat::from_rotation_y(lag) * goal * flip;
        } else {
            model.lag = None;
            // La simulation tourne par pas fixes : on lisse l'affichage.
            let goal = facing.rotation() * flip;
            transform.rotation.smooth_nudge(&goal, 30.0, dt);
        }
        transform.translation.y = -tuning.body.center_height();
    }
    let fired: Vec<PlayerId> = shots.read().map(|shot| shot.player).collect();

    for (mut rig, mut animator) in &mut rigs {
        let Ok((id, intent, facing, momentum, aim, dodge, weapon, at, vitals, health)) =
            players.get(rig.player)
        else {
            continue;
        };
        let rig = &mut *rig;
        let speed = momentum.0.length();
        let ease = |value: &mut f32, goal: f32| value.smooth_nudge(&goal, look.blend_rate, dt);
        ease(&mut rig.moving, (speed / 0.6).min(1.0));
        ease(&mut rig.armed, f32::from(aim.raised > 0.0));
        // Le bandage emprunte les gestes du rechargement : les deux mains s'affairent devant elle.
        let busy = weapon.is_reloading() || vitals.treatment.is_some();
        ease(&mut rig.reloading, f32::from(busy));
        ease(&mut rig.dying, f32::from(vitals.is_dead()));
        let (hurt, critical, struck) = look.stoop;
        let stoop = match tuning.vitals.condition(health) {
            _ if vitals.is_staggered() => struck,
            Condition::Good => 0.0,
            Condition::Hurt => hurt,
            Condition::Critical => critical,
        };
        // Se tenir droite pour viser.
        let stoop = stoop * (1.0 - 0.7 * rig.armed) * f32::from(!vitals.is_dead());
        ease(&mut rig.stoop, stoop);
        rig.dodging
            .smooth_nudge(&f32::from(dodge.is_active()), look.blend_rate * 2.0, dt);
        rig.recoil.smooth_nudge(&0.0, look.recoil.recovery, dt);
        let long = weapon.kind == WeaponKind::Shotgun;
        let pump_seconds = rig.durations.get("shotgun_pump").copied().unwrap_or(0.7);
        rig.pumping = rig
            .pumping
            .map(|elapsed| elapsed + dt)
            .filter(|elapsed| *elapsed < pump_seconds && long && !weapon.is_reloading());
        if fired.contains(id) {
            rig.recoil = 1.0;
            rig.pumping = long.then_some(0.0);
        }
        // Le changement d'arme passe par un geste qui couvre la bascule d'une tenue à l'autre.
        rig.stowing
            .smooth_nudge(&f32::from(weapon.is_switching()), 18.0, dt);
        rig.long.smooth_nudge(&f32::from(u8::from(long)), 18.0, dt);

        // En visant, les jambes s'orientent vers le déplacement, à reculons s'il le faut.
        // Sinon le corps entier se tourne : y mêler les jambes les ferait reculer à chaque demi-tour.
        let mut backwards = false;
        let mut twist = 0.0;
        if speed > 0.2 && aim.raised > 0.0 && !dodge.is_active() {
            let local = facing.rotation().inverse() * momentum.0;
            let mut angle = Facing::yaw_of(local);
            if angle.abs() > 100f32.to_radians() {
                backwards = true;
                angle -= angle.signum() * PI;
            }
            let limit = look.leg_twist.to_radians();
            twist = angle.clamp(-limit, limit);
        }
        ease(&mut rig.twist, twist);

        // La foulée visée fixe la part de course dans la marche, pour que les pieds ne glissent pas.
        let Gait {
            jog,
            sprint,
            cadence,
        } = look.gait(
            speed,
            tuning.movement.walk_speed,
            tuning.movement.sprint_speed,
        );
        let turn = cadence * dt * if backwards { -1.0 } else { 1.0 };
        let before = rig.phase;
        rig.phase = (rig.phase + turn).rem_euclid(1.0);
        for footfall in [look.footfalls.0, look.footfalls.1] {
            let crossed = (footfall - before.min(before + turn)).rem_euclid(1.0) < turn.abs();
            if crossed && speed > 0.4 && !dodge.is_active() {
                footsteps.write(Footstep {
                    at: tuning.body.feet(at.translation),
                    speed,
                });
            }
        }

        let calm = time.elapsed_secs();
        let reload_progress = match (weapon.reloading, catalog.weapons.get(&weapon.kind)) {
            (Some(elapsed), Some(spec)) => elapsed / spec.reload_seconds,
            _ => vitals.treatment.map_or(1.0, |(_, elapsed)| {
                elapsed / tuning.vitals.treatment_seconds
            }),
        };
        // La chute garde son rythme, puis elle reste à terre.
        let death_seek = vitals.dead_for.unwrap_or(0.0);
        let dodge_progress = dodge
            .current
            .map_or(1.0, |(_, elapsed)| elapsed / tuning.dodge.total_seconds());
        let (first, last) = look.dodge_span;
        let dodge_progress = first.lerp(last, dodge_progress);

        let walk = (1.0 - jog) * (1.0 - sprint);
        let jog = jog * (1.0 - sprint);
        let standing = 1.0 - rig.moving;
        let gaze = sight(id, at).unwrap_or(intent.aim_direction.normalize_or(Vec3::NEG_Z));
        let rise = gaze.y.clamp(-1.0, 1.0).asin();
        let pitch = rise / FRAC_PI_2;
        let tilt = (rise.to_degrees() / SHOTGUN_PITCH).clamp(-1.0, 1.0);
        let whole = (1.0 - rig.dodging) * (1.0 - rig.dying);
        let (long, short) = (rig.long, 1.0 - rig.long);
        let steady = (1.0 - rig.reloading) * (1.0 - rig.stowing);
        let hold = rig.armed * steady;
        let free = (1.0 - rig.armed) * steady;
        // Pomper ne se montre qu'à plat : incliné, le geste ferait perdre la visée.
        let pumping = f32::from(u8::from(rig.pumping.is_some())) * (1.0 - tilt.abs());
        let shells = long * f32::from(u8::from(vitals.treatment.is_none()));
        let stow_progress = match (weapon.switching, catalog.weapons.get(&weapon.kind)) {
            (Some(Switch::Stow { elapsed, .. }), Some(spec)) => elapsed / spec.stow_seconds,
            (Some(Switch::Draw { elapsed }), Some(spec)) => 1.0 - elapsed / spec.draw_seconds,
            // Le geste s'efface par un fondu, arme en main.
            _ => 0.0,
        };
        let stow = |kind| f32::from(u8::from(weapon.kind == kind)) * rig.stowing;

        let weight_of = |name: &str, upper: bool| {
            let share = if upper { free * short } else { 1.0 };
            match name {
                "idle" if upper => standing * share,
                "idle" => standing * (1.0 - rig.armed),
                "pistol_idle" => standing * rig.armed,
                "walk" => rig.moving * walk * share,
                "jog" => rig.moving * jog * share,
                "sprint" => rig.moving * sprint * share,
                "aim" => hold * short * (1.0 - pitch.abs()),
                "aim_up" => hold * short * pitch.max(0.0),
                "aim_down" => hold * short * (-pitch).max(0.0),
                "reload" => rig.reloading * (1.0 - shells),
                "shotgun_carry" => free * long,
                "shotgun_aim" => hold * long * (1.0 - tilt.abs()) * (1.0 - pumping),
                "shotgun_aim_up" => hold * long * tilt.max(0.0),
                "shotgun_aim_down" => hold * long * (-tilt).max(0.0),
                "shotgun_pump" => hold * long * (1.0 - tilt.abs()) * pumping,
                "shotgun_reload" => rig.reloading * shells,
                "stow_pistol" => stow(WeaponKind::Pistol),
                "stow_shotgun" => stow(WeaponKind::Shotgun),
                _ => 0.0,
            }
        };
        for (upper, nodes) in [(false, &rig.nodes.lower), (true, &rig.nodes.upper)] {
            for (name, index) in nodes {
                let duration = rig.durations[name];
                let (weight, seek) = match *name {
                    "dodge" => (rig.dodging * (1.0 - rig.dying), dodge_progress * duration),
                    "death" => (rig.dying, death_seek.min(duration - 0.02)),
                    "walk" | "jog" | "sprint" => {
                        (weight_of(name, upper) * whole, rig.phase * duration)
                    }
                    "reload" | "shotgun_reload" => (
                        weight_of(name, upper) * whole,
                        reload_progress.min(0.999) * duration,
                    ),
                    "shotgun_pump" => (
                        weight_of(name, upper) * whole,
                        rig.pumping.unwrap_or(0.0).min(duration),
                    ),
                    "stow_pistol" | "stow_shotgun" => (
                        weight_of(name, upper) * whole,
                        stow_progress.clamp(0.0, 0.999) * duration,
                    ),
                    _ => (weight_of(name, upper) * whole, calm % duration),
                };
                if let Some(active) = animator.animation_mut(*index) {
                    active.set_weight(weight).set_seek_time(seek);
                }
            }
        }
        let pulled = pump_offset(weapon, rig.pumping, reload_progress, pump_seconds);
        for (pump, mut transform) in &mut pumps {
            if pump.0 == rig.player && transform.translation.z != pulled {
                transform.translation.z = pulled;
            }
        }
    }
}

/// Tourne les jambes vers le déplacement et compense à la taille, puis ajoute le recul du buste.
fn twist_waist(
    assets: Option<Res<CharacterAssets>>,
    looks: Res<Assets<CharacterLook>>,
    rigs: Query<&Rig>,
    parents: Query<&ChildOf>,
    models: Query<(), With<CharacterModel>>,
    mut bones: Query<&mut Transform>,
) {
    let Some(look) = assets.and_then(|assets| looks.get(&assets.look)) else {
        return;
    };
    for rig in &rigs {
        let angle = look.recoil.angle.lerp(look.recoil.shotgun_angle, rig.long);
        let kick = (rig.stoop - rig.recoil * rig.armed * angle).to_radians();
        let bend = |yaw: f32, pitch: f32| Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
        for (bone, turn) in [
            (rig.pelvis, bend(rig.twist, 0.0)),
            (rig.waist, bend(-rig.twist, kick)),
        ] {
            // Axes du modèle exprimés dans le repère du parent de l'os.
            let mut to_model = Quat::IDENTITY;
            for parent in parents.iter_ancestors(bone) {
                if models.contains(parent) {
                    break;
                }
                if let Ok(transform) = bones.get(parent) {
                    to_model = transform.rotation * to_model;
                }
            }
            if let Ok(mut transform) = bones.get_mut(bone) {
                transform.rotation = to_model.inverse() * turn * to_model * transform.rotation;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_look_is_valid() {
        let look: CharacterLook =
            ron::from_str(include_str!("../../../../assets/data/ines.character.ron")).unwrap();
        assert!(look.strides.walk < look.strides.jog && look.strides.jog < look.strides.sprint);
        assert!(look.surfaces.contains_key("coat"));
    }

    /// Une marche trop lente pour sa vitesse paraît pâteuse.
    #[test]
    fn steps_keep_up_with_the_speed() {
        let look: CharacterLook =
            ron::from_str(include_str!("../../../../assets/data/ines.character.ron")).unwrap();
        let tuning: PlayerTuning =
            ron::from_str(include_str!("../../../../assets/data/main.player.ron")).unwrap();
        let (walk, sprint) = (tuning.movement.walk_speed, tuning.movement.sprint_speed);
        let steps = |speed| look.gait(speed, walk, sprint).cadence * 120.0;
        assert!((135.0..165.0).contains(&steps(walk)), "{}", steps(walk));
        assert!(steps(sprint) >= steps(walk), "{}", steps(sprint));
        assert!(steps(tuning.movement.aim_speed) < steps(walk));
    }
}
