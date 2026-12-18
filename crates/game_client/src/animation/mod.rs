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
    combat::{Aim, ShotFired, Weapon, WeaponCatalog},
    data::RonAssetPlugin,
    player::{Dodge, Facing, Momentum, PlayerId, PlayerIntent, PlayerTuning},
};
use serde::Deserialize;

use crate::render::{InkMaterial, InkParams, InkStyle, StyleAssets, ink_material::HatchTexture};

pub struct ClientAnimationPlugin;

impl Plugin for ClientAnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<CharacterLook>::new("character.ron"))
            .add_message::<Footstep>()
            .add_systems(
                Update,
                (attach_models, animate)
                    .chain()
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
}

#[derive(Clone, Debug, Deserialize)]
struct ArmRecoil {
    angle: f32,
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
}

/// Point d'ancrage de l'arme, dans la main droite.
#[derive(Component)]
pub struct WeaponMount;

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
    /// Torsion des jambes par rapport au buste, en radians.
    twist: f32,
}

struct Nodes {
    lower: HashMap<&'static str, AnimationNodeIndex>,
    upper: HashMap<&'static str, AnimationNodeIndex>,
}

const LOWER_CLIPS: [&str; 6] = ["idle", "walk", "jog", "sprint", "pistol_idle", "dodge"];
const UPPER_CLIPS: [&str; 9] = [
    "idle", "walk", "jog", "sprint", "aim", "aim_up", "aim_down", "reload", "dodge",
];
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
    ink: InkParts,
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
    let mut ink = ink;
    ink.dress(&mut commands, ready.entity, look, &children, &materials_of);
    model.dressed = true;

    let named = |name: &str| {
        children
            .iter_descendants(ready.entity)
            .find(|entity| names.get(*entity).is_ok_and(|n| n.as_str() == name))
    };
    let (Some(pelvis), Some(waist), Some(weapon)) =
        (named("pelvis"), named("spine_01"), named("weapon"))
    else {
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
                twist: 0.0,
            },
        ));
        break;
    }

    if let Some(scene) = gltfs
        .get(&assets.pistol)
        .and_then(|g| g.default_scene.clone())
    {
        commands
            .spawn((
                WeaponMount,
                Visibility::Hidden,
                WorldAssetRoot(scene),
                // L'axe Y de l'os suit le canon, Z est le haut. Le modèle pointe vers -Z.
                Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ChildOf(weapon),
            ))
            .observe(dress_weapon);
    }
}

fn dress_weapon(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    assets: Res<CharacterAssets>,
    looks: Res<Assets<CharacterLook>>,
    mut ink: InkParts,
    children: Query<&Children>,
    materials_of: Query<&GltfMaterialName>,
) {
    if let Some(look) = looks.get(&assets.look) {
        ink.dress(&mut commands, ready.entity, look, &children, &materials_of);
        commands.entity(ready.entity).insert(Visibility::Inherited);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct InkParts<'w> {
    materials: ResMut<'w, Assets<InkMaterial>>,
    styles: Res<'w, Assets<InkStyle>>,
    style: Res<'w, StyleAssets>,
    hatch: Res<'w, HatchTexture>,
}

impl InkParts<'_> {
    /// Remplace les matériaux du glTF par des matériaux encrés, hachurés selon les UV.
    fn dress(
        &mut self,
        commands: &mut Commands,
        root: Entity,
        look: &CharacterLook,
        children: &Query<&Children>,
        materials_of: &Query<&GltfMaterialName>,
    ) {
        let Some(style) = self.styles.get(&self.style.style) else {
            return;
        };
        for part in children.iter_descendants(root) {
            let Ok(name) = materials_of.get(part) else {
                continue;
            };
            let brightness = look.surfaces.get(&name.0).copied().unwrap_or_else(|| {
                warn!("matériau sans clarté : {}", name.0);
                1.0
            });
            let params = InkParams::new(style, brightness).with_uv_hatching();
            let mut material = params.material(&self.hatch);
            // Une veste ouverte montre son envers.
            material.base.cull_mode = None;
            commands
                .entity(part)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(self.materials.add(material)));
        }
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
    )>,
    mut models: Query<(&CharacterModel, &mut Transform), Without<PlayerId>>,
    mut rigs: Query<(&mut Rig, &mut AnimationPlayer)>,
    mut shots: MessageReader<ShotFired>,
    mut footsteps: MessageWriter<Footstep>,
) {
    let Some(look) = looks.get(&assets.look) else {
        return;
    };
    let dt = time.delta_secs();
    for (model, mut transform) in &mut models {
        if let Ok((_, _, facing, ..)) = players.get(model.player) {
            // Le modèle regarde vers +Z. La simulation tourne par pas fixes : on lisse l'affichage.
            let goal = facing.rotation() * Quat::from_rotation_y(PI);
            transform.rotation.smooth_nudge(&goal, 30.0, dt);
            transform.translation.y = -tuning.body.center_height();
        }
    }
    let fired: Vec<PlayerId> = shots.read().map(|shot| shot.player).collect();

    for (mut rig, mut animator) in &mut rigs {
        let Ok((id, intent, facing, momentum, aim, dodge, weapon, at)) = players.get(rig.player)
        else {
            continue;
        };
        let rig = &mut *rig;
        let speed = momentum.0.length();
        let ease = |value: &mut f32, goal: f32| value.smooth_nudge(&goal, look.blend_rate, dt);
        ease(&mut rig.moving, (speed / 0.6).min(1.0));
        ease(&mut rig.armed, f32::from(aim.raised > 0.0));
        ease(&mut rig.reloading, f32::from(weapon.is_reloading()));
        rig.dodging
            .smooth_nudge(&f32::from(dodge.is_active()), look.blend_rate * 2.0, dt);
        rig.recoil.smooth_nudge(&0.0, look.recoil.recovery, dt);
        if fired.contains(id) {
            rig.recoil = 1.0;
        }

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
        let cadence = look.cadence.base + look.cadence.per_speed * speed;
        let stride = speed / cadence;
        let strides = &look.strides;
        let jog = ((stride - strides.walk) / (strides.jog - strides.walk)).clamp(0.0, 1.0);
        let movement = &tuning.movement;
        let sprint = ((speed - movement.walk_speed)
            / (movement.sprint_speed - movement.walk_speed))
            .clamp(0.0, 1.0);
        let gait_stride = strides
            .walk
            .lerp(strides.jog, jog)
            .lerp(strides.sprint, sprint);
        let turn = speed / gait_stride * dt * if backwards { -1.0 } else { 1.0 };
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
            _ => 1.0,
        };
        let dodge_progress = dodge
            .current
            .map_or(1.0, |(_, elapsed)| elapsed / tuning.dodge.total_seconds());
        let (first, last) = look.dodge_span;
        let dodge_progress = first.lerp(last, dodge_progress);

        let walk = (1.0 - jog) * (1.0 - sprint);
        let jog = jog * (1.0 - sprint);
        let standing = 1.0 - rig.moving;
        let pitch = intent.aim_direction.normalize_or(Vec3::NEG_Z).y.asin() / FRAC_PI_2;
        let whole = 1.0 - rig.dodging;
        let hold = rig.armed * (1.0 - rig.reloading);
        let free = (1.0 - rig.armed) * (1.0 - rig.reloading);

        let weight_of = |name: &str, upper: bool| {
            let share = if upper { free } else { 1.0 };
            match name {
                "idle" if upper => standing * share,
                "idle" => standing * (1.0 - rig.armed),
                "pistol_idle" => standing * rig.armed,
                "walk" => rig.moving * walk * share,
                "jog" => rig.moving * jog * share,
                "sprint" => rig.moving * sprint * share,
                "aim" => hold * (1.0 - pitch.abs()),
                "aim_up" => hold * pitch.max(0.0),
                "aim_down" => hold * (-pitch).max(0.0),
                "reload" => rig.reloading,
                _ => 0.0,
            }
        };
        for (upper, nodes) in [(false, &rig.nodes.lower), (true, &rig.nodes.upper)] {
            for (name, index) in nodes {
                let duration = rig.durations[name];
                let (weight, seek) = match *name {
                    "dodge" => (rig.dodging, dodge_progress * duration),
                    "walk" | "jog" | "sprint" => {
                        (weight_of(name, upper) * whole, rig.phase * duration)
                    }
                    "reload" => (
                        weight_of(name, upper) * whole,
                        reload_progress.min(1.0) * duration,
                    ),
                    _ => (weight_of(name, upper) * whole, calm % duration),
                };
                if let Some(active) = animator.animation_mut(*index) {
                    active.set_weight(weight).set_seek_time(seek);
                }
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
        let kick = -rig.recoil * rig.armed * look.recoil.angle.to_radians();
        for (bone, yaw, pitch) in [(rig.pelvis, rig.twist, 0.0), (rig.waist, -rig.twist, kick)] {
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
            let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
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
}
