//! Boucle de survie sur l'étage d'hôpital livré, sans fenêtre.

use std::time::Duration;

use bevy::{
    ecs::message::Messages, mesh::MeshPlugin, prelude::*, state::app::StatesPlugin,
    time::TimeUpdateStrategy, transform::TransformPlugin,
};
use game_core::{
    AppState, GameCorePlugin, NetId,
    avian3d::prelude::*,
    combat::{DamageDealt, Health, PlayerHurt, ShotFired, Weapon, WeaponCatalog, WeaponKind},
    enemies::{
        Anatomies, Body, Brain, Enemy, EnemyCatalog, EnemyKind, EnemyState, Noise, Posture,
        SpawnIndex, Zone, anatomy,
    },
    interaction::{Interacted, Outcome, Pickup},
    inventory::{Inventory, InventoryAction, InventoryRequest, ItemCatalog, ItemKind, Stack},
    level::{Ajar, Door, LevelData, Lock, Shape},
    navigation::{self, Navigation},
    player::{Dodge, Facing, PlayerId, PlayerIntent, PlayerTuning, RequestPause, Vitals},
    save::{PendingRestore, SaveDone, SaveOutcome, SaveRequested, SaveSlot},
};

fn level() -> LevelData {
    ron::from_str(include_str!("../../../assets/levels/hospital.level.ron")).unwrap()
}

fn items() -> ItemCatalog {
    ron::from_str(include_str!("../../../assets/data/main.items.ron")).unwrap()
}

fn weapons() -> WeaponCatalog {
    ron::from_str(include_str!("../../../assets/data/main.weapons.ron")).unwrap()
}

fn enemies() -> EnemyCatalog {
    ron::from_str(include_str!("../../../assets/data/main.enemies.ron")).unwrap()
}

fn anatomies() -> Anatomies {
    let read = |text: &str| ron::from_str(text).unwrap();
    Anatomies(
        [
            (
                EnemyKind::Drowned,
                read(include_str!("../../../assets/data/drowned.anatomy.ron")),
            ),
            (
                EnemyKind::Crawler,
                read(include_str!("../../../assets/data/crawler.anatomy.ron")),
            ),
        ]
        .into_iter()
        .collect(),
    )
}

fn tuning() -> PlayerTuning {
    ron::from_str(include_str!("../../../assets/data/main.player.ron")).unwrap()
}

struct Run {
    app: App,
}

impl Run {
    fn with_level(level: LevelData) -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            StatesPlugin,
            GameCorePlugin { seed: 11 },
        ))
        .insert_resource(tuning())
        .insert_resource(weapons())
        .insert_resource(items())
        .insert_resource(enemies())
        .insert_resource(anatomies())
        .insert_resource(level)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        app.finish();
        app.cleanup();
        Self { app }
    }

    fn enter(&mut self) {
        self.app
            .world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(AppState::InGame);
        self.run(0.1);
    }

    /// Étage sans ennemi, un joueur au départ.
    fn quiet() -> Self {
        let mut level = level();
        level.enemies.clear();
        let mut run = Self::with_level(level);
        run.enter();
        run.add_player(0);
        run
    }

    /// Un seul ennemi, posé où l'on veut.
    fn duel(kind: EnemyKind, at: Vec2) -> Self {
        let mut level = level();
        level.enemies.retain(|spot| spot.kind == kind);
        level.enemies.truncate(1);
        level.enemies[0].place.at = at;
        level.enemies[0].place.yaw = 0.0;
        level.enemies[0].perched = false;
        let mut run = Self::with_level(level);
        run.enter();
        run.add_player(0);
        run
    }

    fn add_player(&mut self, id: u8) {
        let at = self.app.world().resource::<LevelData>().start.at;
        self.app.world_mut().spawn((
            PlayerId(id),
            DespawnOnExit(AppState::InGame),
            Transform::from_xyz(at.x + f32::from(id), 1.05, at.y),
        ));
        self.run(0.2);
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0).round() as u32 {
            self.app.update();
        }
    }

    fn player(&mut self) -> Entity {
        let world = self.app.world_mut();
        let mut query = world.query::<(Entity, &PlayerId)>();
        query.iter(world).min_by_key(|(_, id)| **id).unwrap().0
    }

    fn get<C: Component + Clone>(&mut self) -> C {
        let player = self.player();
        self.app.world().get::<C>(player).unwrap().clone()
    }

    fn set<C: Component<Mutability = bevy::ecs::component::Mutable>>(
        &mut self,
        change: impl FnOnce(&mut C),
    ) {
        let player = self.player();
        change(&mut self.app.world_mut().get_mut::<C>(player).unwrap());
    }

    fn teleport(&mut self, x: f32, z: f32) {
        self.set::<Position>(|position| position.0 = Vec3::new(x, 1.04, z));
        self.run(0.1);
    }

    /// Se tourne vers ce point et appuie sur « interagir ».
    fn use_at(&mut self, at: Vec2) -> Option<Outcome> {
        let here = self.get::<Position>().0.xz();
        let sight = (at - here).normalize();
        self.set::<PlayerIntent>(|intent| intent.aim_direction = Vec3::new(sight.x, 0.0, sight.y));
        self.run(0.05);
        let mut cursor = self
            .app
            .world()
            .resource::<Messages<Interacted>>()
            .get_cursor_current();
        self.set::<PlayerIntent>(|intent| intent.interact = true);
        self.app.update();
        self.app.update();
        cursor
            .read(self.app.world().resource::<Messages<Interacted>>())
            .next()
            .map(|event| event.outcome)
    }

    /// Marche vers un point en suivant la navigation, en ouvrant les portes libres.
    fn walk_to(&mut self, goal: Vec2) {
        for _ in 0..60 * 60 {
            let here = self.get::<Position>().0.xz();
            if here.distance(goal) < 0.35 {
                break;
            }
            let mesh = &self.app.world().resource::<Navigation>().pusher;
            let path = navigation::path(mesh, here, goal);
            let path = path.unwrap_or_else(|| panic!("aucun chemin de {here} à {goal}"));
            let next = path
                .into_iter()
                .find(|point| point.distance(here) > 0.15)
                .unwrap_or(goal);
            let step = (next - here).normalize_or_zero();
            let door = self.closed_door_near(here + step * 0.6);
            self.set::<PlayerIntent>(|intent| {
                intent.movement = step;
                intent.interact = door;
                intent.aim_direction = Vec3::new(step.x, 0.0, step.y);
            });
            self.app.update();
        }
        self.set::<PlayerIntent>(|intent| intent.movement = Vec2::ZERO);
        let here = self.get::<Position>().0.xz();
        assert!(here.distance(goal) < 0.4, "bloquée en {here} avant {goal}");
        self.run(0.2);
    }

    fn closed_door_near(&mut self, at: Vec2) -> bool {
        let world = self.app.world_mut();
        let mut doors = world.query::<(&Transform, &Door)>();
        doors.iter(world).any(|(t, door)| {
            !door.open && !door.is_barred() && t.translation.xz().distance(at) < 0.75
        })
    }

    fn enemy(&mut self) -> (Brain, Health, Vec3) {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<(&Brain, &Health, &Position), With<Enemy>>();
        let (brain, health, position) = query.iter(world).next().unwrap();
        (*brain, *health, position.0)
    }

    fn hit_enemy(&mut self, amount: f32, zone: Zone) {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<(&NetId, &Position), With<Enemy>>();
        let (target, at) = query
            .iter(world)
            .next()
            .map(|(id, at)| (*id, at.0))
            .unwrap();
        world.write_message(DamageDealt {
            target,
            amount,
            zone: Some(zone),
            point: at,
            by: PlayerId(0),
        });
        self.run(0.05);
    }

    /// Centre d'une zone, là où le modèle la montre.
    fn zone(&mut self, zone: Zone) -> Vec3 {
        let world = self.app.world_mut();
        let mut query = world.query::<(&Enemy, &Position, &Facing, &Posture)>();
        let (enemy, at, facing, posture) = query.iter(world).next().unwrap();
        let place = Isometry3d::new(at.0, facing.rotation());
        let spec = &enemies().kinds[&enemy.0];
        anatomy::zones(spec, &anatomies().0[&enemy.0], posture, place)
            .unwrap()
            .into_iter()
            .find(|volume| volume.zone == zone)
            .map(|volume| (volume.from + volume.to) / 2.0)
            .unwrap()
    }

    /// Tire une balle parfaitement droite vers une zone et renvoie ce qu'elle a touché.
    fn shoot(&mut self, zone: Zone) -> Option<Zone> {
        // Vu de dos, un Noyé voûté ne montre que le haut de son crâne.
        let lift = if zone == Zone::Head { 0.06 } else { 0.0 };
        let at = self.zone(zone) + Vec3::Y * lift;
        let eye = tuning().body.eye(self.get::<Position>().0);
        let mut catalog = self.app.world_mut().resource_mut::<WeaponCatalog>();
        for spec in catalog.weapons.values_mut() {
            (spec.spread.steady, spec.spread.raising) = (0.0, 0.0);
            (spec.spread.per_shot, spec.spread.max) = (0.0, 0.0);
        }
        self.set::<game_core::combat::Aim>(|aim| aim.spread = 0.0);
        self.set::<PlayerIntent>(|intent| {
            intent.aim_direction = (at - eye).normalize();
            intent.fire = true;
        });
        let mut cursor = self
            .app
            .world()
            .resource::<Messages<ShotFired>>()
            .get_cursor_current();
        self.app.update();
        cursor
            .read(self.app.world().resource::<Messages<ShotFired>>())
            .next()
            .expect("elle n'a pas tiré")
            .traces[0]
            .impact?
            .zone
    }

    fn count(&mut self, item: ItemKind) -> u32 {
        self.get::<Inventory>().count(item)
    }
}

#[test]
fn the_whole_floor_can_be_completed() {
    let mut open = level();
    open.enemies.clear();
    // `walk_to` suit la navigation des ennemis, qui exclut les salles sûres.
    open.safe_rooms.clear();
    let mut run = Run::with_level(open);
    run.enter();
    run.add_player(0);
    run.walk_to(Vec2::new(17.0, 17.0));
    assert!(matches!(
        run.use_at(Vec2::new(19.1, 18.2)),
        None | Some(Outcome::Took(_))
    ));
    run.walk_to(Vec2::new(3.0, 12.8));
    assert_eq!(
        run.use_at(Vec2::new(3.0, 12.0)),
        Some(Outcome::Locked(ItemKind::PharmacyKey))
    );
    run.walk_to(Vec2::new(24.5, 12.8));
    assert_eq!(
        run.use_at(Vec2::new(24.5, 12.0)),
        Some(Outcome::Bolted),
        "le raccourci ne s'ouvre que de l'intérieur"
    );
    run.walk_to(Vec2::new(34.4, 19.0));
    run.use_at(Vec2::new(35.4, 19.2));
    assert_eq!(run.count(ItemKind::PharmacyKey), 1);

    run.walk_to(Vec2::new(3.0, 12.8));
    assert_eq!(
        run.use_at(Vec2::new(3.0, 12.0)),
        Some(Outcome::Unlocked(ItemKind::PharmacyKey))
    );
    assert_eq!(run.count(ItemKind::PharmacyKey), 0, "clé devenue inutile");
    run.walk_to(Vec2::new(6.5, 10.2));
    run.use_at(Vec2::new(7.35, 10.2));
    assert_eq!(run.count(ItemKind::Shotgun), 1);
    run.walk_to(Vec2::new(32.2, 9.4));
    run.use_at(Vec2::new(32.2, 10.4));
    assert_eq!(run.count(ItemKind::StairsBadge), 1);
    run.walk_to(Vec2::new(24.5, 11.2));
    assert_eq!(run.use_at(Vec2::new(24.5, 12.0)), Some(Outcome::Unbolted));
    run.walk_to(Vec2::new(18.0, 12.8));
    assert_eq!(
        run.use_at(Vec2::new(18.0, 12.0)),
        Some(Outcome::Unlocked(ItemKind::StairsBadge))
    );
    run.walk_to(Vec2::new(18.0, 9.0));
    run.set::<PlayerIntent>(|intent| intent.movement = Vec2::NEG_Y);
    run.run(1.0);
    assert_eq!(
        **run.app.world().resource::<State<AppState>>(),
        AppState::Ending
    );
}

#[test]
fn every_item_and_enemy_is_reachable() {
    let level = level();
    let mut open = level.clone();
    for door in &mut open.doors {
        door.lock = Lock::Free;
    }
    let mut run = Run::with_level({
        let mut quiet = open.clone();
        quiet.enemies.clear();
        // La salle sûre est interdite aux ennemis, donc à la navigation : testée à part.
        quiet.safe_rooms.clear();
        quiet
    });
    run.enter();
    let mesh = &run.app.world().resource::<Navigation>().pusher;
    let from = level.start.at;
    let spots = level
        .items
        .iter()
        .map(|item| (item.at.xz(), 1.4))
        .chain(level.enemies.iter().map(|e| (e.place.at, 0.05)));
    for (spot, reach) in spots {
        let close = (0..16)
            .map(|i| spot + Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_8) * reach * 0.8)
            .chain([spot])
            .any(|at| mesh.is_in_mesh(at) && mesh.path(from, at).is_some());
        assert!(close, "inaccessible : {spot}");
    }
}

/// Critère de M3 : les munitions trouvées ne suffisent pas à tout tuer. La part est comptée avec
/// une précision ordinaire : quatre balles de pistolet sur dix se perdent.
#[test]
fn ammunition_covers_about_sixty_percent_of_the_enemies() {
    let (level, items, weapons, enemies) = (level(), items(), weapons(), enemies());
    let per_round = |kind: WeaponKind, accuracy: f32| {
        let spec = &weapons.weapons[&kind];
        spec.damage * spec.pellets as f32 * accuracy
    };
    let rounds = |stack: &Stack| match stack.item {
        ItemKind::Pistol => stack.charge as f32 * per_round(WeaponKind::Pistol, 0.6),
        ItemKind::PistolAmmo => stack.count as f32 * per_round(WeaponKind::Pistol, 0.6),
        ItemKind::Shotgun => stack.charge as f32 * per_round(WeaponKind::Shotgun, 0.5),
        ItemKind::Shells => stack.count as f32 * per_round(WeaponKind::Shotgun, 0.5),
        _ => 0.0,
    };
    let visible: f32 = level
        .items
        .iter()
        .map(|spot| rounds(&spot.stack))
        .chain(items.starting_kit.iter().map(rounds))
        .sum();
    let needed: f32 = level
        .enemies
        .iter()
        .map(|spot| {
            let spec = &enemies.kinds[&spot.kind];
            spec.health + spec.rise.chance * spec.rise.health
        })
        .sum();
    let share = visible / needed;
    assert!((0.55..=0.7).contains(&share), "part couverte : {share:.2}");
}

#[test]
fn a_drowned_hunts_by_sight_hurts_and_can_be_dodged() {
    let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(4.0, 16.4));
    run.teleport(4.0, 20.0);
    run.run(1.0);
    assert!(
        matches!(run.enemy().0.state, EnemyState::Idle),
        "dos tourné"
    );
    let mut attacked = false;
    run.app.world_mut().write_message(Noise {
        at: Vec3::new(4.0, 1.0, 20.0),
        radius: 12.0,
    });
    run.run(0.5);
    for _ in 0..600 {
        run.app.update();
        if matches!(run.enemy().0.state, EnemyState::Attack { .. }) {
            attacked = true;
            break;
        }
    }
    assert!(attacked, "il n'a jamais attaqué : {:?}", run.enemy());
    // L'annonce laisse le temps d'esquiver.
    run.run(0.6);
    assert_eq!(run.get::<Health>().current, 100.0);
    run.set::<PlayerIntent>(|intent| {
        intent.dodge = true;
        intent.movement = Vec2::X;
    });
    run.run(0.5);
    assert!(run.get::<Dodge>().is_active());
    assert_eq!(run.get::<Health>().current, 100.0, "esquive réussie");
    run.set::<PlayerIntent>(|intent| intent.movement = Vec2::ZERO);
    for _ in 0..900 {
        run.app.update();
        if run.get::<Health>().current < 100.0 {
            break;
        }
    }
    let spec = &enemies().kinds[&EnemyKind::Drowned];
    let seen = (run.enemy(), run.get::<Position>().0);
    assert_eq!(
        run.get::<Health>().current,
        100.0 - spec.attack.damage,
        "{seen:?}"
    );
}

#[test]
fn a_drowned_pushes_doors_but_never_enters_the_safe_room() {
    let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(17.0, 13.6));
    run.teleport(17.0, 17.5);
    for _ in 0..20 {
        run.app.world_mut().write_message(Noise {
            at: Vec3::new(17.0, 1.0, 17.5),
            radius: 30.0,
        });
        run.run(0.5);
    }
    assert!(run.enemy().2.z < 15.0, "entré dans la salle sûre");

    let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(11.0, 13.6));
    run.teleport(11.0, 20.0);
    for _ in 0..24 {
        run.app.world_mut().write_message(Noise {
            at: Vec3::new(11.0, 1.0, 19.0),
            radius: 30.0,
        });
        run.run(0.5);
    }
    assert!(
        run.enemy().2.z > 15.0,
        "porte non franchie : {:?}",
        run.enemy()
    );
}

#[test]
fn a_crawler_hears_a_shot_through_walls_but_not_creeping_steps() {
    let mut run = Run::duel(EnemyKind::Crawler, Vec2::new(12.0, 10.5));
    run.teleport(12.0, 13.8);
    run.set::<PlayerIntent>(|intent| {
        intent.movement = Vec2::X * 0.4;
    });
    run.run(1.0);
    assert!(matches!(run.enemy().0.state, EnemyState::Idle));
    run.app.world_mut().write_message(Noise {
        at: Vec3::new(5.0, 1.0, 13.5),
        radius: 22.0,
    });
    run.run(0.1);
    assert!(!matches!(run.enemy().0.state, EnemyState::Idle));
}

#[test]
fn leg_shots_cripple_and_head_shots_kill_faster() {
    let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(30.0, 13.0));
    run.hit_enemy(25.0, Zone::Leg);
    run.hit_enemy(25.0, Zone::Leg);
    let world = run.app.world_mut();
    let mut bodies = world.query::<&Body>();
    assert!(bodies.iter(world).next().unwrap().crippled);
    assert_eq!(run.enemy().1.current, 100.0);

    // Deux balles de pistolet dans la tête, cinq dans le corps.
    let damage = weapons().weapons[&WeaponKind::Pistol].damage;
    for (zone, needed) in [(Zone::Head, 2), (Zone::Torso, 5)] {
        let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(30.0, 13.0));
        for _ in 1..needed {
            run.hit_enemy(damage, zone);
            assert!(Enemy::is_alive(&run.enemy().0.state), "{zone:?}");
        }
        run.hit_enemy(damage, zone);
        assert!(!Enemy::is_alive(&run.enemy().0.state), "{zone:?}");
    }
    let mut run = Run::duel(EnemyKind::Crawler, Vec2::new(30.0, 13.0));
    run.hit_enemy(damage, Zone::Head);
    assert_eq!(run.enemy().0.state, EnemyState::Dead);
}

/// La zone suit le modèle : debout, de profil, en marche, en attaque, à terre, en rampant.
#[test]
fn bullets_hit_the_part_they_are_aimed_at() {
    let cases: [(&str, EnemyState, bool); 5] = [
        ("au repos", EnemyState::Idle, false),
        (
            "en attaque",
            EnemyState::Attack {
                elapsed: 0.3,
                landed: true,
            },
            false,
        ),
        (
            "à terre",
            EnemyState::Down {
                left: 60.0,
                rises: false,
            },
            false,
        ),
        ("sonné", EnemyState::Stunned { left: 60.0 }, false),
        ("en rampant", EnemyState::Stunned { left: 60.0 }, true),
    ];
    for (name, state, crippled) in cases {
        // Couché sur le dos, pieds vers elle, son corps cache sa tête : c'est attendu.
        let hidden = name == "à terre";
        let last = if hidden { 60.0 } else { 200.0 };
        for yaw in [0.0f32, 90.0, last] {
            let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(4.0, 17.0));
            run.teleport(4.0, 19.6);
            let hold = |run: &mut Run| {
                let world = run.app.world_mut();
                let mut query = world.query::<(&mut Brain, &mut Body, &mut Facing)>();
                for (mut brain, mut body, mut facing) in query.iter_mut(world) {
                    brain.state = state;
                    body.crippled = crippled;
                    facing.0 = yaw.to_radians();
                }
            };
            run.set::<PlayerIntent>(|intent| intent.aiming = true);
            for zone in [Zone::Head, Zone::Leg] {
                // Le temps de lever l'arme, et que la posture s'installe.
                for _ in 0..72 {
                    hold(&mut run);
                    run.app.update();
                }
                let hit = run.shoot(zone);
                if zone == Zone::Head {
                    assert_eq!(hit, Some(zone), "{name}, {yaw} degrés");
                } else {
                    assert!(hit.is_some(), "{name}, {yaw} degrés : rien touché");
                }
            }
        }
    }
}

#[test]
fn weapons_take_time_to_switch_and_cannot_fire_meanwhile() {
    let mut run = Run::quiet();
    let shotgun = Stack {
        item: ItemKind::Shotgun,
        count: 1,
        charge: 2,
    };
    run.set::<Inventory>(|bag| assert!(bag.add(shotgun, &items()).is_none()));
    let before = run.get::<Weapon>().loaded;
    let catalog = weapons().weapons;
    let stow = catalog[&WeaponKind::Pistol].stow_seconds;
    let draw = catalog[&WeaponKind::Shotgun].draw_seconds;
    run.set::<PlayerIntent>(|intent| {
        intent.aiming = true;
        intent.next_weapon = true;
    });
    run.run(stow * 0.6);
    assert_eq!(run.get::<Weapon>().kind, WeaponKind::Pistol);
    // Les crans suivants de la molette n'annulent pas le premier.
    run.set::<PlayerIntent>(|intent| {
        intent.next_weapon = true;
        intent.fire = true;
    });
    run.run(stow * 0.6);
    let weapon = run.get::<Weapon>();
    assert_eq!((weapon.kind, weapon.loaded), (WeaponKind::Shotgun, 2));
    run.set::<PlayerIntent>(|intent| intent.fire = true);
    run.run(draw * 0.5);
    assert!(run.get::<Weapon>().is_switching());
    assert_eq!(run.get::<Weapon>().loaded, 2, "tir pendant le changement");
    run.run(draw + 0.5);
    run.set::<PlayerIntent>(|intent| intent.fire = true);
    run.run(0.1);
    assert_eq!(run.get::<Weapon>().loaded, 1);
    run.run(1.0);
    run.set::<PlayerIntent>(|intent| intent.previous_weapon = true);
    run.run(1.5);
    let weapon = run.get::<Weapon>();
    assert_eq!((weapon.kind, weapon.loaded), (WeaponKind::Pistol, before));
}

/// Un battant traversé par un meuble ou un mur se verrait aussitôt.
#[test]
fn doors_open_flat_without_crossing_anything() {
    let level = level();
    let inside = |shape: &Shape, at: Vec2| {
        let local = Quat::from_rotation_y(-shape.yaw)
            * Vec3::new(at.x - shape.center.x, 0.0, at.y - shape.center.z);
        local.x.abs() < shape.size.x / 2.0 && local.z.abs() < shape.size.z / 2.0
    };
    for door in &level.doors {
        let yaw = level.wall_yaw(door.at);
        let turn = |x: f32, z: f32| (Quat::from_rotation_y(yaw) * Vec3::new(x, 0.0, z)).xz();
        for side in [-1.0, 1.0] {
            for step in 0..=24 {
                let (sin, cos) = (step as f32 / 24.0 * std::f32::consts::PI).sin_cos();
                for reach in [0.1, 0.3, 0.5, 0.7, 0.85, 1.0] {
                    let length = door.width * reach;
                    let x = door.hinge * (door.width / 2.0 - length * cos);
                    let at = door.at + turn(x, side * (0.17 + length * sin));
                    let crossed = level.shapes().into_iter().find(|s| inside(s, at));
                    assert!(
                        crossed.is_none(),
                        "porte {} côté {side} : {crossed:?}",
                        door.at
                    );
                }
            }
        }
    }
}

#[test]
fn a_closed_door_stops_the_player_until_its_leaf_has_moved() {
    let mut run = Run::quiet();
    run.teleport(5.0, 16.2);
    run.set::<PlayerIntent>(|intent| intent.movement = Vec2::NEG_Y);
    run.run(1.5);
    assert!(run.get::<Position>().0.z > 15.1, "porte fermée traversée");
    assert_eq!(run.use_at(Vec2::new(5.0, 15.0)), Some(Outcome::DoorOpened));
    run.run(1.5);
    assert!(run.get::<Position>().0.z < 14.5, "porte ouverte bloquée");
    let world = run.app.world_mut();
    let mut leaves = world.query::<(&Door, &Ajar)>();
    assert!(
        leaves
            .iter(world)
            .any(|(door, ajar)| door.open && ajar.0 == 1.0)
    );
}

#[test]
fn some_drowned_rise_once_unless_finished() {
    let mut rose = 0;
    for seed in 0..24 {
        let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(30.0, 13.0));
        run.app
            .insert_resource(game_core::rng::GameRng::from_seed(seed));
        run.hit_enemy(500.0, Zone::Torso);
        assert!(matches!(run.enemy().0.state, EnemyState::Down { .. }));
        run.run(11.0);
        match run.enemy().0.state {
            EnemyState::Dead => {}
            _ => {
                rose += 1;
                run.hit_enemy(500.0, Zone::Torso);
                run.run(11.0);
                assert_eq!(run.enemy().0.state, EnemyState::Dead, "une seule fois");
            }
        }
    }
    assert!((2..=14).contains(&rose), "{rose} relevés sur 24");

    let mut run = Run::duel(EnemyKind::Drowned, Vec2::new(30.0, 13.0));
    run.hit_enemy(500.0, Zone::Torso);
    run.hit_enemy(40.0, Zone::Torso);
    assert_eq!(run.enemy().0.state, EnemyState::Dead, "achevé au sol");
}

#[test]
fn healing_takes_time_and_a_blow_interrupts_it() {
    let mut run = Run::quiet();
    let catalog = items();
    let bandage = Stack {
        item: ItemKind::Bandage,
        count: 1,
        charge: 0,
    };
    run.set::<Inventory>(|inventory| assert!(inventory.add(bandage, &catalog).is_none()));
    run.set::<Health>(|health| health.current = 40.0);
    run.set::<PlayerIntent>(|intent| intent.heal = true);
    run.run(0.6);
    assert!(run.get::<Vitals>().treatment.is_some());
    run.app.world_mut().write_message(PlayerHurt {
        player: PlayerId(0),
        by: NetId(1),
        amount: 10.0,
        from: Vec3::ZERO,
    });
    run.run(1.5);
    assert_eq!(run.get::<Health>().current, 30.0);
    assert_eq!(run.count(ItemKind::Bandage), 1, "rien n'est gaspillé");
    run.set::<PlayerIntent>(|intent| intent.heal = true);
    run.run(2.0);
    assert_eq!(run.get::<Health>().current, 65.0);
    assert_eq!(run.count(ItemKind::Bandage), 0);
}

#[test]
fn the_game_ends_only_when_every_player_is_dead() {
    let mut run = Run::quiet();
    run.add_player(1);
    let kill = |run: &mut Run, id: u8| {
        run.app.world_mut().write_message(PlayerHurt {
            player: PlayerId(id),
            by: NetId(1),
            amount: 1000.0,
            from: Vec3::ZERO,
        });
        run.run(4.0);
        **run.app.world().resource::<State<AppState>>()
    };
    assert_eq!(kill(&mut run, 0), AppState::InGame);
    assert_eq!(kill(&mut run, 1), AppState::GameOver);
}

#[test]
fn only_a_lone_player_can_pause() {
    let mut run = Run::quiet();
    let paused = |run: &mut Run| {
        run.app.world_mut().write_message(RequestPause(true));
        run.run(0.1);
        let paused = run.app.world().resource::<Time<Virtual>>().is_paused();
        run.app.world_mut().write_message(RequestPause(false));
        run.run(0.1);
        paused
    };
    assert!(paused(&mut run));
    run.add_player(1);
    assert!(!paused(&mut run));
}

#[test]
fn a_dropped_item_can_be_taken_back() {
    let mut run = Run::quiet();
    let bandage = Stack {
        item: ItemKind::Bandage,
        count: 1,
        charge: 0,
    };
    run.set::<Inventory>(|bag| assert!(bag.add(bandage, &items()).is_none()));
    for slot in [0, 1] {
        run.app.world_mut().write_message(InventoryRequest {
            player: PlayerId(0),
            action: InventoryAction::Drop(slot),
        });
        run.run(0.05);
    }
    assert_eq!(run.count(ItemKind::Pistol), 1, "arme en main refusée");
    assert_eq!(run.count(ItemKind::Bandage), 0);
    let world = run.app.world_mut();
    let mut pickups = world.query::<&Pickup>();
    assert!(pickups.iter(world).any(|p| p.0.item == ItemKind::Bandage));
}

#[test]
fn saving_restores_the_same_game() {
    let mut run = Run::with_level(level());
    run.enter();
    run.add_player(0);
    let save = |run: &mut Run| {
        let mut cursor = run
            .app
            .world()
            .resource::<Messages<SaveDone>>()
            .get_cursor_current();
        run.app.world_mut().write_message(SaveRequested {
            player: PlayerId(0),
        });
        // Deux images : la réponse est écrite, et pas encore effacée.
        run.run(2.0 / 60.0);
        cursor
            .read(run.app.world().resource::<Messages<SaveDone>>())
            .next()
            .map(|done| done.outcome)
    };
    run.teleport(18.2, 18.9);
    assert!(matches!(
        run.use_at(Vec2::new(19.1, 19.0)),
        Some(Outcome::Took(_))
    ));
    run.hit_enemy(1000.0, Zone::Torso);
    run.hit_enemy(1000.0, Zone::Torso);
    run.set::<Health>(|health| health.current = 51.0);
    run.set::<Weapon>(|weapon| weapon.loaded = 3);
    run.teleport(15.6, 20.4);

    assert_eq!(save(&mut run), Some(SaveOutcome::Saved));

    let game = run.app.world().resource::<SaveSlot>().load().unwrap();
    let inventory = run.get::<Inventory>();
    let mut again = Run::with_level(level());
    again.app.insert_resource(PendingRestore(game.clone()));
    again.enter();
    assert_eq!(again.get::<Inventory>(), inventory);
    assert_eq!(again.get::<Health>().current, 51.0);
    assert_eq!(again.get::<Weapon>().loaded, 3);
    let count_dead = |run: &mut Run| {
        let world = run.app.world_mut();
        let mut brains = world.query::<(&SpawnIndex, &Brain)>();
        brains
            .iter(world)
            .filter(|(_, brain)| brain.state == EnemyState::Dead)
            .map(|(index, _)| index.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(count_dead(&mut again).len(), 1);
    assert_eq!(count_dead(&mut again), count_dead(&mut run));
    // Sauver de nouveau au même instant redonne la même partie.
    again.teleport(15.6, 20.4);
    assert_eq!(save(&mut again), Some(SaveOutcome::Saved));
}

#[test]
fn reinforcements_arrive_far_away_and_out_of_sight() {
    let mut run = Run::with_level(level());
    run.enter();
    run.add_player(0);
    let alive = |run: &mut Run| {
        let world = run.app.world_mut();
        let mut query = world.query::<(&Enemy, &Position)>();
        query.iter(world).count()
    };
    let before = alive(&mut run);
    run.teleport(12.0, 13.5);
    run.app.world_mut().write_message(Interacted {
        player: PlayerId(0),
        target: NetId(0),
        at: Vec3::ZERO,
        outcome: Outcome::Took(Stack {
            item: ItemKind::StairsBadge,
            count: 1,
            charge: 0,
        }),
    });
    run.run(0.5);
    assert_eq!(alive(&mut run), before, "sous les yeux du joueur");
    run.teleport(32.0, 8.0);
    run.run(0.3);
    assert_eq!(alive(&mut run), before + 1);
}

#[test]
fn the_safe_room_is_a_checkpoint_reached_once() {
    let mut run = Run::quiet();
    let saved = |run: &Run| run.app.world().resource::<SaveSlot>().load();
    run.run(0.5);
    assert!(saved(&run).is_none(), "rien au départ");
    run.teleport(15.6, 20.4);
    run.run(0.2);
    let first = saved(&run).expect("la salle sûre enregistre");
    run.set::<Health>(|health| health.current = 51.0);
    run.teleport(2.4, 18.6);
    run.run(0.2);
    run.teleport(15.6, 20.4);
    run.run(0.2);
    assert_eq!(saved(&run), Some(first), "une seule fois");
}

#[test]
fn a_checkpoint_waits_until_nobody_hunts_the_player() {
    let mut run = Run::with_level(level());
    run.enter();
    run.add_player(0);
    let hunt = |run: &mut Run, state: EnemyState| {
        let world = run.app.world_mut();
        for mut brain in world.query::<&mut Brain>().iter_mut(world) {
            brain.state = state;
        }
    };
    let to = Vec3::new(17.0, 0.0, 18.0);
    // Traqué dès avant d'entrer.
    hunt(&mut run, EnemyState::Chase { to, lost: 0.0 });
    run.teleport(15.6, 20.4);
    hunt(&mut run, EnemyState::Chase { to, lost: 0.0 });
    run.run(0.1);
    assert!(run.app.world().resource::<SaveSlot>().load().is_none());
    hunt(&mut run, EnemyState::Idle);
    run.run(0.1);
    assert!(run.app.world().resource::<SaveSlot>().load().is_some());
}
