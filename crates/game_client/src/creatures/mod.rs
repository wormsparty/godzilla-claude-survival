//! Modèles des ennemis. La simulation choisit la posture (`enemies::anatomy`), l'affichage la
//! reproduit telle quelle : la tête que l'on voit est celle que les balles touchent.

use bevy::{
    animation::graph::AnimationNodeIndex,
    app::AnimationSystems,
    gltf::{Gltf, GltfMaterialName},
    platform::collections::HashMap,
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use bevy_asset_loader::prelude::*;
use game_core::{
    AppState, NetId,
    data::RonAssetPlugin,
    enemies::{
        Anatomies, Climb, Enemy, EnemyKind, Posture,
        anatomy::{Anatomy, Clip, attitude, shown},
    },
    player::Facing,
};
use serde::Deserialize;

use crate::{
    animation::dress,
    render::{InkCamera, InkKit},
};

mod strands;

use strands::{StrandTuning, Strands};

pub struct CreaturesPlugin;

impl Plugin for CreaturesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<CreatureLook>::new("creatures.ron"))
            .init_resource::<Graphs>()
            .add_message::<CreatureStep>()
            .add_systems(
                Update,
                (embody, attach, animate, clear_view)
                    .chain()
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<CreatureAssets>),
            )
            .add_systems(
                PostUpdate,
                strands::swing_strands
                    .after(AnimationSystems)
                    .before(TransformSystems::Propagate),
            );
    }
}

#[derive(AssetCollection, Resource)]
pub struct CreatureAssets {
    #[asset(path = "models/drowned.glb")]
    drowned: Handle<Gltf>,
    #[asset(path = "models/crawler.glb")]
    crawler: Handle<Gltf>,
    #[asset(path = "data/drowned.anatomy.ron")]
    drowned_anatomy: Handle<Anatomy>,
    #[asset(path = "data/crawler.anatomy.ron")]
    crawler_anatomy: Handle<Anatomy>,
    #[asset(path = "data/main.creatures.ron")]
    look: Handle<CreatureLook>,
}

impl CreatureAssets {
    fn model(&self, kind: EnemyKind) -> &Handle<Gltf> {
        match kind {
            EnemyKind::Drowned => &self.drowned,
            EnemyKind::Crawler => &self.crawler,
        }
    }
}

/// La simulation lit les corps dans une ressource, sans connaître l'`AssetServer`.
pub fn publish_anatomies(
    mut commands: Commands,
    handles: Option<Res<CreatureAssets>>,
    assets: Res<Assets<Anatomy>>,
) {
    let Some(handles) = handles else {
        return;
    };
    let found = [
        (EnemyKind::Drowned, &handles.drowned_anatomy),
        (EnemyKind::Crawler, &handles.crawler_anatomy),
    ];
    commands.insert_resource(Anatomies(
        found
            .into_iter()
            .filter_map(|(kind, handle)| Some((kind, assets.get(handle)?.clone())))
            .collect(),
    ));
}

/// Réglages chargés depuis `assets/data/main.creatures.ron`.
#[derive(Asset, TypePath, Clone, Debug, Deserialize)]
pub struct CreatureLook {
    surfaces: HashMap<String, (f32, f32)>,
    strands: StrandTuning,
}

/// Un membre touche le sol, ou le plafond.
#[derive(Message, Clone, Copy, Debug)]
pub struct CreatureStep {
    pub kind: EnemyKind,
    pub at: Vec3,
}

/// Corps à afficher : celui d'un ennemi, ou une figure immobile des scènes de test. Suit le
/// `Facing`, le `Climb` et la `Posture` de la même entité.
#[derive(Component, Clone, Copy, Debug)]
#[require(Posture, Facing, Climb, Visibility)]
pub struct Figure(pub EnemyKind);

/// Modèle, enfant de la figure.
#[derive(Component)]
struct Model {
    figure: Entity,
    ready: bool,
}

#[derive(Component)]
struct Puppet {
    figure: Entity,
    step: f32,
}

/// Les Noyés existent en deux tenues, dans le même modèle.
const OUTFITS: [&str; 2] = ["patient", "orderly"];

/// Graphe d'animation de chaque modèle, partagé par tous les corps du même type.
#[derive(Resource, Default)]
struct Graphs(HashMap<EnemyKind, Graph>);

#[derive(Clone)]
struct Graph {
    handle: Handle<AnimationGraph>,
    nodes: HashMap<Clip, AnimationNodeIndex>,
}

fn embody(mut commands: Commands, enemies: Query<(Entity, &Enemy), Added<Enemy>>) {
    for (entity, enemy) in &enemies {
        commands.entity(entity).insert(Figure(enemy.0));
    }
}

fn attach(
    mut commands: Commands,
    assets: Res<CreatureAssets>,
    gltfs: Res<Assets<Gltf>>,
    figures: Query<(Entity, &Figure, &Facing, &Climb), Added<Figure>>,
) {
    for (entity, figure, facing, climb) in &figures {
        let Some(scene) = gltfs
            .get(assets.model(figure.0))
            .and_then(|gltf| gltf.default_scene.clone())
        else {
            error!("modèle illisible : {:?}", figure.0);
            continue;
        };
        commands
            .spawn((
                Model {
                    figure: entity,
                    ready: false,
                },
                // Les matériaux d'origine donneraient des couleurs absurdes : voir InkMaterial.
                Visibility::Hidden,
                Transform::from_rotation(shown_attitude(*facing, *climb)),
                WorldAssetRoot(scene),
                ChildOf(entity),
            ))
            .observe(assemble);
    }
}

/// Les modèles regardent vers +Z.
fn shown_attitude(facing: Facing, climb: Climb) -> Quat {
    attitude(facing, climb) * Quat::from_rotation_y(std::f32::consts::PI)
}

fn assemble(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    assets: Res<CreatureAssets>,
    looks: Res<Assets<CreatureLook>>,
    gltfs: Res<Assets<Gltf>>,
    mut kit: InkKit,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut shared: ResMut<Graphs>,
    figures: Query<(&Figure, Option<&NetId>)>,
    mut models: Query<&mut Model>,
    children: Query<&Children>,
    names: Query<&Name>,
    bones: Query<(&Name, &Transform)>,
    animators: Query<(), With<AnimationPlayer>>,
    materials_of: Query<&GltfMaterialName>,
) {
    let Ok(mut model) = models.get_mut(ready.entity) else {
        return;
    };
    let Ok((figure, id)) = figures.get(model.figure) else {
        return;
    };
    let kind = figure.0;
    let (Some(look), Some(gltf)) = (looks.get(&assets.look), gltfs.get(assets.model(kind))) else {
        return;
    };
    dress(
        &mut commands,
        &mut kit,
        ready.entity,
        |name| look.surfaces.get(name).copied(),
        &children,
        &materials_of,
    );
    // Toujours la même tenue pour le même ennemi, partie rechargée comprise.
    let outfit = OUTFITS[id.map_or(0, |id| id.0 as usize) % OUTFITS.len()];
    for part in children.iter_descendants(ready.entity) {
        if names
            .get(part)
            .is_ok_and(|name| OUTFITS.contains(&name.as_str()) && name.as_str() != outfit)
        {
            commands.entity(part).despawn();
        }
    }
    let strands = Strands::find(ready.entity, &look.strands, &children, &bones);
    commands.entity(ready.entity).insert(strands);
    let graph = shared.0.entry(kind).or_insert_with(|| {
        let mut graph = AnimationGraph::new();
        let root = graph.root;
        let mut nodes = HashMap::default();
        for clip in Clip::of(kind) {
            match gltf.named_animations.get(clip.name()) {
                Some(animation) => {
                    nodes.insert(*clip, graph.add_clip(animation.clone(), 1.0, root));
                }
                None => error!("animation absente : {kind:?} {}", clip.name()),
            }
        }
        Graph {
            handle: graphs.add(graph),
            nodes,
        }
    });
    if let Some(animator) = children
        .iter_descendants(ready.entity)
        .find(|entity| animators.contains(*entity))
    {
        commands.entity(animator).insert((
            AnimationGraphHandle(graph.handle.clone()),
            Puppet {
                figure: model.figure,
                step: 0.0,
            },
        ));
    }
    model.ready = true;
}

fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    anatomies: Option<Res<Anatomies>>,
    graphs: Res<Graphs>,
    figures: Query<(
        &Figure,
        &Posture,
        &Facing,
        &Climb,
        &GlobalTransform,
        Has<Enemy>,
    )>,
    mut models: Query<(&Model, &mut Transform), Without<Figure>>,
    mut puppets: Query<(&mut Puppet, &mut AnimationPlayer)>,
    mut steps: MessageWriter<CreatureStep>,
) {
    let Some(anatomies) = anatomies else {
        return;
    };
    for (model, mut transform) in &mut models {
        if let Ok((_, _, facing, climb, ..)) = figures.get(model.figure) {
            let goal = shown_attitude(*facing, *climb);
            if transform.rotation.angle_between(goal) > 1e-4 {
                transform
                    .rotation
                    .smooth_nudge(&goal, 14.0, time.delta_secs());
            }
        }
    }
    for (mut puppet, mut player) in &mut puppets {
        let Ok((figure, posture, _, _, at, alive)) = figures.get(puppet.figure) else {
            continue;
        };
        let (Some(anatomy), Some(graph)) = (anatomies.0.get(&figure.0), graphs.0.get(&figure.0))
        else {
            continue;
        };
        // La simulation avance à 60 Hz : on prolonge son geste jusqu'à cette image.
        let ahead = if alive {
            fixed.overstep().as_secs_f32()
        } else {
            0.0
        };
        let (now, before) = (&posture.now, &posture.before);
        for (clip, node) in &graph.nodes {
            let (moment, weight) = match *clip {
                clip if clip == now.clip => (now, posture.blend),
                clip if clip == before.clip => (before, 1.0 - posture.blend),
                _ => (now, 0.0),
            };
            if weight <= 0.0 {
                player.stop(*node);
                continue;
            }
            let seek = shown(moment, anatomy.seconds(*clip), ahead);
            if player.animation(*node).is_none() {
                player.play(*node).set_speed(0.0);
            }
            if let Some(active) = player.animation_mut(*node) {
                active.set_weight(weight).set_seek_time(seek);
            }
        }
        // Les pieds se posent au début et au milieu du cycle.
        let cycle = match now.clip {
            Clip::Walk | Clip::Crawl => now.at / anatomy.seconds(now.clip),
            _ => 0.0,
        };
        let half = |phase: f32| ((phase + 0.95) * 2.0) as i32 % 2;
        if half(cycle) != half(puppet.step) && now.rate > 0.1 {
            steps.write(CreatureStep {
                kind: figure.0,
                at: at.translation(),
            });
        }
        puppet.step = cycle;
    }
}

/// Un corps collé à l'objectif boucherait toute l'image : on l'efface le temps qu'il s'écarte.
const CLEARANCE: f32 = 1.1;

fn clear_view(
    cameras: Query<&GlobalTransform, With<InkCamera>>,
    mut models: Query<(&Model, &GlobalTransform, &mut Visibility)>,
) {
    let Some(eye) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for (model, at, mut visibility) in &mut models {
        let gap = eye - at.translation();
        let blocking = gap.xz().length() < CLEARANCE && (-0.5..2.5).contains(&gap.y);
        visibility.set_if_neq(if blocking || !model.ready {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_look_is_valid() {
        let look: CreatureLook =
            ron::from_str(include_str!("../../../../assets/data/main.creatures.ron")).unwrap();
        for name in ["skin", "pale", "eye"] {
            assert!(look.surfaces.contains_key(name), "{name}");
        }
    }
}
