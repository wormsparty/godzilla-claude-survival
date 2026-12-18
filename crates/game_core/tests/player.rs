//! Déplacement et tir, pilotés par des intentions artificielles.

use std::time::Duration;

use bevy::{
    ecs::message::Messages, mesh::MeshPlugin, prelude::*, state::app::StatesPlugin,
    time::TimeUpdateStrategy, transform::TransformPlugin,
};
use game_core::{
    GameCorePlugin, NetId,
    avian3d::prelude::*,
    combat::{DryFired, Health, ShotFired, Weapon, WeaponCatalog, WeaponKind},
    inventory::{Inventory, ItemCatalog, ItemKind, Stack},
    level::GameLayer,
    player::{Dodge, Momentum, PlayerId, PlayerIntent, PlayerTuning},
};

struct Arena {
    app: App,
    players: Vec<Entity>,
}

impl Arena {
    /// Sol plat, joueurs espacés de 3 m sur X, tournés vers -Z.
    fn new(count: u8) -> Self {
        let tuning: PlayerTuning =
            ron::from_str(include_str!("../../../assets/data/main.player.ron")).unwrap();
        let weapons: WeaponCatalog =
            ron::from_str(include_str!("../../../assets/data/main.weapons.ron")).unwrap();
        let items: ItemCatalog =
            ron::from_str(include_str!("../../../assets/data/main.items.ron")).unwrap();
        let stack = |item, count, charge| Stack {
            item,
            count,
            charge,
        };
        let kit = [
            stack(ItemKind::Pistol, 1, 12),
            stack(ItemKind::PistolAmmo, 24, 0),
            stack(ItemKind::PistolAmmo, 12, 0),
        ];
        let inventory = Inventory::new(8, &kit, &items);
        let height = tuning.body.center_height();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            StatesPlugin,
            GameCorePlugin { seed: 7 },
        ))
        .insert_resource(tuning)
        .insert_resource(weapons)
        .insert_resource(items)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        app.finish();
        app.cleanup();
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(80.0, 1.0, 80.0),
            Transform::from_xyz(0.0, -0.5, 0.0),
        ));
        let players = (0..count)
            .map(|id| {
                app.world_mut()
                    .spawn((
                        PlayerId(id),
                        inventory.clone(),
                        Transform::from_xyz(f32::from(id) * 3.0, height, 0.0),
                    ))
                    .id()
            })
            .collect();
        let mut arena = Self { app, players };
        arena.run(0.5);
        arena
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0).round() as u32 {
            self.app.update();
        }
    }

    fn intend(&mut self, player: usize, change: impl FnOnce(&mut PlayerIntent)) {
        let mut entity = self.app.world_mut().entity_mut(self.players[player]);
        change(&mut entity.get_mut::<PlayerIntent>().unwrap());
    }

    fn get<C: Component>(&self, player: usize) -> &C {
        self.app.world().get(self.players[player]).unwrap()
    }

    fn position(&self, player: usize) -> Vec3 {
        self.get::<Position>(player).0
    }

    fn fire(&mut self, player: usize) {
        self.intend(player, |intent| intent.fire = true);
        self.run(0.3);
    }

    fn reserve(&self, player: usize) -> u32 {
        self.get::<Inventory>(player).count(ItemKind::PistolAmmo)
    }

    fn tuning(&self) -> &PlayerTuning {
        self.app.world().resource()
    }
}

#[test]
fn players_move_independently_at_the_tuned_speeds() {
    let mut arena = Arena::new(2);
    let (walk, sprint) = (
        arena.tuning().movement.walk_speed,
        arena.tuning().movement.sprint_speed,
    );
    arena.intend(0, |intent| intent.movement = Vec2::NEG_Y);
    arena.intend(1, |intent| {
        intent.movement = Vec2::NEG_Y;
        intent.sprinting = true;
    });
    arena.run(1.0);
    let before = [arena.position(0), arena.position(1)];
    arena.run(1.0);
    let covered = [0, 1].map(|p| before[p].z - arena.position(p).z);
    assert!((covered[0] - walk).abs() < 0.1, "marche : {}", covered[0]);
    assert!((covered[1] - sprint).abs() < 0.2, "course : {}", covered[1]);

    arena.intend(0, |intent| intent.movement = Vec2::ZERO);
    arena.run(0.5);
    let stopped = arena.position(0);
    arena.run(0.5);
    assert!(arena.position(0).distance(stopped) < 0.01, "elle glisse");
    let height = arena.tuning().body.center_height();
    assert!((arena.position(0).y - height).abs() < 0.05);
}

#[test]
fn an_oversized_intent_is_not_faster() {
    let mut arena = Arena::new(1);
    arena.intend(0, |intent| intent.movement = Vec2::new(0.0, -50.0));
    arena.run(2.0);
    assert!(arena.get::<LinearVelocity>(0).length() < arena.tuning().movement.walk_speed + 0.1);
}

#[test]
fn walls_stop_a_dodge() {
    let mut arena = Arena::new(1);
    arena.app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(10.0, 3.0, 0.2),
        Transform::from_xyz(0.0, 1.5, -1.5),
    ));
    arena.run(0.1);
    arena.intend(0, |intent| {
        intent.movement = Vec2::NEG_Y;
        intent.dodge = true;
    });
    arena.run(0.2);
    assert!(arena.get::<Dodge>(0).is_active());
    arena.run(1.5);
    assert!(!arena.get::<Dodge>(0).is_active());
    let z = arena.position(0).z;
    assert!((-1.2..-0.9).contains(&z), "z = {z}");
}

#[test]
fn shooting_requires_aiming_and_spends_ammunition() {
    let mut arena = Arena::new(1);
    arena.fire(0);
    assert_eq!(arena.get::<Weapon>(0).loaded, 12, "arme basse");

    arena.intend(0, |intent| intent.aiming = true);
    arena.run(0.5);
    for _ in 0..4 {
        arena.fire(0);
    }
    assert_eq!(arena.get::<Weapon>(0).loaded, 8);

    arena.intend(0, |intent| intent.reload = true);
    arena.run(0.5);
    assert_eq!(arena.get::<Weapon>(0).loaded, 8, "rechargement en cours");
    arena.run(1.5);
    assert_eq!(arena.get::<Weapon>(0).loaded, 12);
    assert_eq!(arena.reserve(0), 32);
}

#[test]
fn an_empty_magazine_reloads_on_the_trigger_and_clicks_only_without_ammunition() {
    let mut arena = Arena::new(1);
    let clicks = |arena: &Arena| arena.app.world().resource::<Messages<DryFired>>().len();
    arena.intend(0, |intent| intent.aiming = true);
    arena.run(0.5);
    for _ in 0..12 {
        arena.fire(0);
    }
    assert_eq!(arena.get::<Weapon>(0).loaded, 0);
    assert!(!arena.get::<Weapon>(0).is_reloading(), "pas sans appuyer");

    arena.intend(0, |intent| intent.fire = true);
    arena.run(0.02);
    assert!(arena.get::<Weapon>(0).is_reloading());
    assert_eq!(clicks(&arena), 0);
    arena.run(1.7);
    assert_eq!((arena.get::<Weapon>(0).loaded, arena.reserve(0)), (12, 24));

    let mut entity = arena.app.world_mut().entity_mut(arena.players[0]);
    entity.get_mut::<Weapon>().unwrap().loaded = 0;
    let mut bag = entity.get_mut::<Inventory>().unwrap();
    assert_eq!(bag.take(ItemKind::PistolAmmo, 24), 24);
    arena.intend(0, |intent| intent.fire = true);
    arena.run(0.02);
    assert!(!arena.get::<Weapon>(0).is_reloading());
    assert_eq!(clicks(&arena), 1, "plus aucune balle : le clic");
}

#[test]
fn a_dodge_cancels_the_reload_without_losing_ammunition() {
    let mut arena = Arena::new(1);
    arena.intend(0, |intent| intent.aiming = true);
    arena.run(0.5);
    arena.fire(0);
    arena.intend(0, |intent| intent.reload = true);
    arena.run(0.5);
    assert!(arena.get::<Weapon>(0).is_reloading());
    arena.intend(0, |intent| intent.dodge = true);
    arena.run(2.0);
    let weapon = arena.get::<Weapon>(0);
    assert!(!weapon.is_reloading());
    assert_eq!((weapon.loaded, arena.reserve(0)), (11, 36));
}

#[test]
fn bullets_hurt_targets_and_stop_at_walls() {
    let mut arena = Arena::new(2);
    let target = |app: &mut App, id: u32, x: f32| {
        app.world_mut()
            .spawn((
                NetId(id),
                Health::full(60.0),
                RigidBody::Static,
                Collider::cuboid(1.0, 2.0, 0.2),
                CollisionLayers::new(GameLayer::Hostile, LayerMask::ALL),
                Transform::from_xyz(x, 1.0, -8.0),
            ))
            .id()
    };
    let exposed = target(&mut arena.app, 1, 0.0);
    let sheltered = target(&mut arena.app, 2, 3.0);
    arena.app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(1.5, 3.0, 0.2),
        Transform::from_xyz(3.0, 1.5, -5.0),
    ));
    for player in 0..2 {
        arena.intend(player, |intent| intent.aiming = true);
    }
    arena.run(1.5);
    let mut seen = arena
        .app
        .world()
        .resource::<Messages<ShotFired>>()
        .get_cursor_current();
    for player in 0..2 {
        arena.intend(player, |intent| intent.fire = true);
    }
    arena.app.update();
    let world = arena.app.world();
    let shots: Vec<_> = seen.read(world.resource::<Messages<ShotFired>>()).collect();
    assert_eq!(shots.len(), 2);
    assert_eq!(shots[0].weapon, WeaponKind::Pistol);
    assert_eq!(shots[0].traces[0].impact.unwrap().target, Some(NetId(1)));
    assert_eq!(shots[1].traces[0].impact.unwrap().target, None);
    arena.run(0.1);
    let health = |entity| arena.app.world().get::<Health>(entity).unwrap().current;
    assert_eq!(health(exposed), 35.0);
    assert_eq!(health(sheltered), 60.0);
}

/// Tourner la caméra en courant fait tourner l'intention : la course ne doit pas s'arrêter.
#[test]
fn turning_does_not_break_a_sprint() {
    for degrees_per_second in [90.0f32, 250.0, 600.0] {
        let mut arena = Arena::new(1);
        let sprint = arena.tuning().movement.sprint_speed;
        arena.intend(0, |intent| {
            intent.movement = Vec2::NEG_Y;
            intent.sprinting = true;
        });
        arena.run(1.0);
        let mut slowest = f32::MAX;
        for frame in 1..=90 {
            let angle = (degrees_per_second * frame as f32 / 60.0).to_radians();
            arena.intend(0, |intent| {
                intent.movement = Vec2::from_angle(angle).rotate(Vec2::NEG_Y);
            });
            arena.run(1.0 / 60.0);
            slowest = slowest.min(arena.get::<Momentum>(0).0.length());
        }
        assert!(
            slowest > sprint * 0.95,
            "{degrees_per_second} degrés/s : elle tombe à {slowest} m/s"
        );
    }
}
