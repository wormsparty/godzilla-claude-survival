//! Apparition scriptée de Ressac dans la rue livrée, sans fenêtre.

use std::time::Duration;

use bevy::{
    ecs::message::Messages, mesh::MeshPlugin, prelude::*, state::app::StatesPlugin,
    time::TimeUpdateStrategy, transform::TransformPlugin,
};
use game_core::{
    AppState, GameCorePlugin, NetId,
    avian3d::prelude::*,
    combat::{DamageDealt, Health, Weapon, WeaponCatalog},
    director::{Director, DirectorOrder, DirectorTuning},
    enemies::{Enemy, EnemyCatalog},
    inventory::{Inventory, ItemCatalog, ItemKind},
    level::{Area, Block, BlockKind, Door, LevelData},
    monster::{
        Attack, AttackKind, Encounter, GiantPart, GiantStruck, MonsterPhase, MonsterTuning,
        RequestMonsterPhase, Ressac, Scar, Stance, Wounds,
    },
    navigation::{self, Navigation},
    player::{PlayerId, PlayerIntent, PlayerTuning, Vitals},
    rng::GameRng,
    save::{Passage, PendingRestore, SaveSlot},
};

macro_rules! data {
    ($path:literal) => {
        ron::from_str(include_str!(concat!("../../../assets/", $path))).unwrap()
    };
}

fn street() -> LevelData {
    data!("levels/street.level.ron")
}

fn avenue() -> LevelData {
    data!("levels/avenue.level.ron")
}

fn rules() -> MonsterTuning {
    data!("data/main.monster.ron")
}

struct Run {
    app: App,
}

impl Run {
    fn new(level: LevelData, players: u8) -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            StatesPlugin,
            GameCorePlugin { seed: 5 },
        ))
        .insert_resource::<PlayerTuning>(data!("data/main.player.ron"))
        .insert_resource::<WeaponCatalog>(data!("data/main.weapons.ron"))
        .insert_resource::<ItemCatalog>(data!("data/main.items.ron"))
        .insert_resource::<EnemyCatalog>(data!("data/main.enemies.ron"))
        .insert_resource(rules())
        .insert_resource::<DirectorTuning>(data!("data/main.director.ron"))
        .insert_resource(level)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        app.finish();
        app.cleanup();
        let mut run = Self { app };
        run.enter(AppState::InGame);
        for id in 0..players {
            let start = run.app.world().resource::<LevelData>().start.at;
            run.app.world_mut().spawn((
                PlayerId(id),
                DespawnOnExit(AppState::InGame),
                Transform::from_xyz(start.x + f32::from(id), 1.05, start.y),
            ));
        }
        run.run(0.2);
        run
    }

    /// Rue sans ennemi ordinaire, Ressac déjà en chasse.
    fn rampage(players: u8) -> Self {
        let mut level = street();
        level.enemies.clear();
        let mut run = Self::new(level, players);
        run.force(MonsterPhase::Rampage);
        run
    }

    fn enter(&mut self, state: AppState) {
        self.app
            .world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(state);
        self.run(0.1);
    }

    fn force(&mut self, phase: MonsterPhase) {
        self.app.world_mut().write_message(RequestMonsterPhase {
            phase,
            forced: true,
        });
        self.run(0.1);
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0).round() as u32 {
            self.app.update();
        }
    }

    fn until(&mut self, seconds: f32, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        for _ in 0..(seconds * 60.0) as u32 {
            self.app.update();
            if done(self) {
                return true;
            }
        }
        false
    }

    fn player(&mut self, id: u8) -> Entity {
        let world = self.app.world_mut();
        let mut query = world.query::<(Entity, &PlayerId)>();
        query.iter(world).find(|(_, p)| p.0 == id).unwrap().0
    }

    fn get<C: Component + Clone>(&mut self, id: u8) -> C {
        let player = self.player(id);
        self.app.world().get::<C>(player).unwrap().clone()
    }

    fn set<C: Component<Mutability = bevy::ecs::component::Mutable>>(
        &mut self,
        id: u8,
        change: impl FnOnce(&mut C),
    ) {
        let player = self.player(id);
        change(&mut self.app.world_mut().get_mut::<C>(player).unwrap());
    }

    fn put(&mut self, id: u8, x: f32, z: f32) {
        self.set::<Position>(id, |position| position.0 = Vec3::new(x, 1.04, z));
    }

    fn order(&mut self, order: DirectorOrder) {
        self.app.world_mut().write_message(order);
        self.run(0.1);
    }

    fn director(&self) -> Director {
        self.app.world().resource::<Director>().clone()
    }

    fn phase(&self) -> MonsterPhase {
        *self.app.world().resource::<MonsterPhase>()
    }

    fn wounds(&self) -> Wounds {
        self.app.world().resource::<Wounds>().clone()
    }

    fn encounter(&mut self) -> Mut<'_, Encounter> {
        self.app.world_mut().resource_mut::<Encounter>()
    }

    /// Comme si l'apparition du niveau était passée.
    fn encounter_over(&mut self) {
        self.force(MonsterPhase::Retreat);
        assert!(self.until(20.0, |run| run.phase() == MonsterPhase::Dormant));
        self.run(0.1);
        self.app
            .world_mut()
            .resource_mut::<Director>()
            .since_appearance = 100.0;
    }

    fn stance(&mut self) -> Stance {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<&Stance, With<Ressac>>();
        *query.iter(world).next().unwrap()
    }

    /// Ne garde qu'une sorte d'attaque.
    fn only(&mut self, kind: AttackKind) {
        let mut tuning = self.app.world_mut().resource_mut::<MonsterTuning>();
        tuning.opening.clear();
        tuning.attacks.retain(|other, _| *other == kind);
    }

    fn wait_for_attack(&mut self) -> Attack {
        assert!(self.until(20.0, |run| run.encounter().attack.is_some()));
        self.encounter().attack.clone().unwrap()
    }

    fn gills_open(&mut self) -> bool {
        self.stance().gills > 0.9
    }

    fn part(&mut self, wanted: GiantPart) -> (NetId, Vec3) {
        let world = self.app.world_mut();
        let mut query = world.query::<(&NetId, &GiantPart, &Position)>();
        let found = query.iter(world).find(|(_, part, _)| **part == wanted);
        found.map(|(id, _, at)| (*id, at.0)).unwrap()
    }

    fn hit(&mut self, part: GiantPart, amount: f32) {
        let (target, point) = self.part(part);
        self.app.world_mut().write_message(DamageDealt {
            target,
            amount,
            point,
            by: PlayerId(0),
        });
        self.run(0.04);
    }

    fn tanker(&mut self) -> (NetId, Vec3, bool) {
        let world = self.app.world_mut();
        let mut query = world.query::<(&NetId, &Transform, &Block)>();
        let found = query.iter(world).find(|b| b.2.kind == BlockKind::Tanker);
        found
            .map(|(id, at, b)| (*id, at.translation, b.broken))
            .unwrap()
    }

    /// Marche ou court vers un point. Faux si le temps manque ou si Inès meurt.
    fn go(&mut self, id: u8, goal: Vec2, seconds: f32) -> bool {
        let arrived = self.until(seconds, |run| {
            let here = run.get::<Position>(id).0.xz();
            if here.distance(goal) < 0.45 || run.get::<Vitals>(id).is_dead() {
                return true;
            }
            let mesh = &run.app.world().resource::<Navigation>().pusher;
            let next = navigation::path(mesh, here, goal)
                .into_iter()
                .flatten()
                .find(|point| point.distance(here) > 0.2)
                .unwrap_or(goal);
            let step = (next - here).normalize_or_zero();
            run.set::<PlayerIntent>(id, |intent| {
                intent.movement = step;
                intent.sprinting = true;
                intent.aim_direction = Vec3::new(step.x, 0.0, step.y);
            });
            false
        });
        self.set::<PlayerIntent>(id, |intent| intent.movement = Vec2::ZERO);
        arrived && !self.get::<Vitals>(id).is_dead()
    }

    fn use_at(&mut self, id: u8, at: Vec2) {
        let here = self.get::<Position>(id).0.xz();
        let sight = (at - here).normalize();
        self.set::<PlayerIntent>(id, |i| i.aim_direction = Vec3::new(sight.x, 0.0, sight.y));
        self.run(0.05);
        self.set::<PlayerIntent>(id, |intent| intent.interact = true);
        self.run(0.1);
    }
}

#[test]
fn the_shipped_cycle_respects_its_durations() {
    let rules = rules();
    assert!((10.0..=25.0).contains(&rules.omen.0) && (10.0..=25.0).contains(&rules.omen.1));
    assert!((3.0..=6.0).contains(&rules.arrival));
    assert!((90.0..=180.0).contains(&rules.rampage));
    assert!((8.0..=15.0).contains(&rules.retreat));
    assert_eq!(rules.health.per_appearance, rules.health.max * 0.05);
    assert_eq!(rules.health.before_finale, rules.health.max * 0.2);
    // Aucun coup ne tue une joueuse en bonne santé.
    for attack in rules.attacks.values() {
        assert!(attack.damage < 100.0);
        assert!(attack.warning >= 0.8, "chaque coup est annoncé");
    }
    assert!(rules.tanker.damage < 100.0);
}

#[test]
fn entering_the_street_starts_the_whole_cycle_once() {
    let mut run = Run::new(street(), 1);
    run.run(3.0);
    assert_eq!(run.phase(), MonsterPhase::Dormant, "calme au départ");
    let world = run.app.world_mut();
    let mut enemies = world.query::<&Enemy>();
    assert_eq!(enemies.iter(world).count(), 2);

    run.put(0, 0.0, -24.0);
    run.run(0.2);
    assert_eq!(run.phase(), MonsterPhase::Omen);
    run.set::<Health>(0, |h| (h.current, h.max) = (1e6, 1e6));
    let seconds = |run: &mut Run, next: MonsterPhase| {
        let start = run.encounter().elapsed;
        assert!(run.until(200.0, |run| run.phase() == next), "{next:?}");
        start
    };
    seconds(&mut run, MonsterPhase::Arrival);
    let world = run.app.world_mut();
    let mut enemies = world.query::<&Enemy>();
    assert_eq!(enemies.iter(world).count(), 0, "les Noyés ont fui");
    run.run(0.1);
    assert!(run.stance().at.y < -50.0, "il sort de l'eau");
    seconds(&mut run, MonsterPhase::Rampage);
    assert!(run.stance().at.y > -6.0);
    let mut seen = Vec::new();
    run.until(60.0, |run| {
        if let Some(kind) = run.encounter().attack.as_ref().map(|a| a.kind)
            && seen.last() != Some(&kind)
        {
            seen.push(kind);
        }
        false
    });
    assert_eq!(seen[..2], [AttackKind::Hurl, AttackKind::Blast]);
    seconds(&mut run, MonsterPhase::Retreat);
    seconds(&mut run, MonsterPhase::Dormant);
    run.run(5.0);
    assert_eq!(run.phase(), MonsterPhase::Dormant, "une seule fois");
    let world = run.app.world_mut();
    let mut parts = world.query_filtered::<(), Or<(With<Ressac>, With<GiantPart>)>>();
    assert_eq!(parts.iter(world).count(), 0);
}

/// Critère de M4 : survivre sans tirer. Elle court d'abri en abri, prend la clé et s'enferme.
#[test]
fn the_street_can_be_survived_without_a_shot() {
    let mut escapes = 0;
    for seed in 0..6 {
        let mut run = Run::new(street(), 1);
        run.app.insert_resource(GameRng::from_seed(seed));
        let ok = survive(&mut run);
        println!("graine {seed} : sauvée {ok}, {:?}", run.phase());
        assert_eq!(run.wounds().total, 0.0);
        escapes += u32::from(ok);
    }
    assert!(escapes >= 5, "{escapes} parties survivables sur 6");
}

fn survive(run: &mut Run) -> bool {
    if !run.go(0, Vec2::new(0.0, -12.0), 10.0)
        || !run.until(40.0, |run| run.phase() == MonsterPhase::Rampage)
    {
        return false;
    }
    // Au sud de chaque abri solide, puis la clé, puis la station.
    for stop in [
        Vec2::new(-3.6, -12.9),
        Vec2::new(4.2, -22.9),
        Vec2::new(-4.6, -35.4),
        Vec2::new(7.0, -44.2),
    ] {
        if !dash(run, stop) {
            return false;
        }
    }
    run.use_at(0, Vec2::new(7.9, -45.3));
    assert_eq!(run.get::<Inventory>(0).count(ItemKind::StationKey), 1);
    for stop in [
        Vec2::new(-3.0, -47.8),
        Vec2::new(1.2, -59.4),
        Vec2::new(-2.7, -65.0),
    ] {
        if !dash(run, stop) {
            return false;
        }
    }
    run.use_at(0, Vec2::new(-3.6, -65.0));
    run.use_at(0, Vec2::new(-3.6, -65.0));
    let world = run.app.world_mut();
    let mut doors = world.query::<&Door>();
    assert!(doors.iter(world).any(|door| door.open));
    if !run.go(0, Vec2::new(-6.4, -65.0), 5.0) {
        return false;
    }
    println!("à l'abri, santé {}", run.get::<Health>(0).current);
    assert!(run.until(10.0, |run| run.phase() == MonsterPhase::Retreat));
    assert_eq!(
        run.app.world().resource::<State<AppState>>().get(),
        &AppState::InGame
    );
    run.until(20.0, |run| {
        run.app.world().resource::<State<AppState>>().get() == &AppState::Loading
    })
}

/// Attend la fin d'un souffle à l'abri, puis court.
fn dash(run: &mut Run, stop: Vec2) -> bool {
    let blast = |run: &mut Run| {
        let found = run.encounter().attack.as_ref().map(|a| (a.kind, a.elapsed));
        matches!(found, Some((AttackKind::Blast, t)) if t < 5.2)
    };
    run.until(8.0, |run| !blast(run));
    run.go(0, stop, 15.0)
}

#[test]
fn cover_stops_the_blast_and_a_car_only_once() {
    let mut run = Run::rampage(2);
    run.only(AttackKind::Blast);
    // Le premier derrière une voiture, le second à découvert, plus près.
    run.put(0, -5.9, -18.2);
    run.put(1, 3.0, -47.0);
    run.run(0.2);
    run.wait_for_attack();
    assert!(run.until(12.0, |run| run.encounter().attack.is_none()));
    assert_eq!(run.get::<Health>(0).current, 100.0, "à l'abri");
    assert_eq!(run.get::<Health>(1).current, 58.0, "un seul coup");
    let world = run.app.world_mut();
    let mut blocks = world.query::<&Block>();
    let wrecks = blocks
        .iter(world)
        .filter(|b| b.kind == BlockKind::Car && b.broken)
        .count();
    assert_eq!(wrecks, 1, "la voiture n'abritera pas deux fois");
}

#[test]
fn a_slam_is_announced_and_can_be_left() {
    for runs in [false, true] {
        let mut run = Run::rampage(1);
        run.only(AttackKind::Slam);
        run.put(0, -0.5, -64.0);
        run.run(0.1);
        assert!(run.until(40.0, |run| {
            let attack = run.encounter().attack.clone();
            attack.is_some_and(|attack| !attack.strikes.is_empty())
        }));
        if runs {
            run.set::<PlayerIntent>(0, |intent| {
                intent.movement = Vec2::NEG_Y;
                intent.sprinting = true;
            });
        }
        let strike = run.encounter().attack.clone().unwrap().strikes[0];
        assert!(run.until(2.0, |run| {
            run.encounter().attack.clone().unwrap().strikes[0].landed
        }));
        run.run(0.15);
        let expected = if runs { 100.0 } else { 40.0 };
        assert_eq!(run.get::<Health>(0).current, expected);
        let stance = run.stance();
        let palm = stance.hands.iter().map(|hand| hand.distance(strike.at));
        let gap = palm.fold(f32::MAX, f32::min);
        assert!(gap < 2.0, "la main tombe où c'était annoncé : {gap} m");
    }
}

#[test]
fn bullets_count_only_in_open_gills() {
    let mut run = Run::rampage(1);
    run.only(AttackKind::Blast);
    run.put(0, 3.9, -23.0);
    run.hit(GiantPart::Gill(0), 25.0);
    assert_eq!(run.wounds().total, 0.0, "fermées");
    assert!(run.until(30.0, Run::gills_open));
    run.hit(GiantPart::Hide(2), 25.0);
    assert_eq!(run.wounds().total, 0.0, "la peau fait ricocher");
    let struck = run.app.world().resource::<Messages<GiantStruck>>();
    assert!(struck.iter_current_update_messages().count() <= 1);
    run.hit(GiantPart::Gill(1), 25.0);
    assert_eq!(run.wounds().total, 35.0);
}

#[test]
fn open_gills_can_be_shot_from_the_street() {
    let mut run = Run::rampage(1);
    run.only(AttackKind::Blast);
    run.set::<Health>(0, |h| (h.current, h.max) = (1e6, 1e6));
    run.run(16.0);
    assert!(run.until(30.0, |run| !run.gills_open()));
    run.put(0, 3.0, -46.0);
    assert!(run.until(30.0, Run::gills_open));
    let eye = run.get::<Position>(0).0 + Vec3::Y * 0.46;
    for _ in 0..150 {
        let (_, at) = run.part(GiantPart::Gill(1));
        run.set::<PlayerIntent>(0, |intent| {
            intent.aiming = true;
            intent.fire = true;
            intent.aim_direction = (at - eye).normalize();
        });
        run.app.update();
    }
    assert!(run.wounds().total >= 70.0, "au moins deux balles au but");
}

#[test]
fn the_tanker_hurts_him_only_when_his_hand_is_near() {
    // Trop loin : l'occasion est perdue.
    let mut run = Run::rampage(1);
    let (tanker, at, _) = run.tanker();
    let shoot = |run: &mut Run| {
        run.app.world_mut().write_message(DamageDealt {
            target: tanker,
            amount: 50.0,
            point: at,
            by: PlayerId(0),
        });
        run.run(0.1);
    };
    shoot(&mut run);
    assert!(run.tanker().2, "détruite");
    assert_eq!(run.wounds().total, 0.0);
    assert_eq!(run.get::<Health>(0).current, 100.0);

    // Attiré près de la citerne, il abat la main dessus.
    let mut run = Run::rampage(1);
    run.only(AttackKind::Slam);
    run.set::<Health>(0, |h| (h.current, h.max) = (1e6, 1e6));
    run.put(0, 2.2, -55.5);
    assert!(run.until(60.0, |run| run.wounds().total > 0.0));
    run.run(0.1);
    assert_eq!(run.wounds().total, 300.0);
    assert!(run.wounds().scars.contains(&Scar::BrokenCrest));
    assert!(run.get::<Health>(0).current < 1e6, "elle était trop près");
}

#[test]
fn reaching_the_cap_drives_him_away() {
    let mut run = Run::rampage(1);
    run.only(AttackKind::Blast);
    run.put(0, 3.9, -23.0);
    assert!(run.until(30.0, Run::gills_open));
    for _ in 0..30 {
        run.hit(GiantPart::Gill(0), 25.0);
    }
    assert_eq!(run.wounds().total, 500.0);
    assert!(run.wounds().scars.contains(&Scar::BlindEye));
    assert_eq!(run.phase(), MonsterPhase::Retreat);
    assert!(run.until(15.0, |run| run.phase() == MonsterPhase::Dormant));
    assert_eq!(run.wounds().total, 500.0, "ses blessures restent");
}

#[test]
fn the_haven_must_hide_every_living_player() {
    let mut run = Run::rampage(2);
    for id in 0..2 {
        run.set::<Health>(id, |h| (h.current, h.max) = (1e6, 1e6));
    }
    run.put(0, -6.4, -65.0);
    run.run(6.0);
    assert_eq!(run.phase(), MonsterPhase::Rampage, "l'autre est dehors");
    run.put(1, -6.4, -63.5);
    run.run(2.0);
    assert_eq!(run.phase(), MonsterPhase::Retreat);
}

#[test]
fn leaving_the_hospital_keeps_health_and_bag() {
    let mut hospital: LevelData = data!("levels/hospital.level.ron");
    assert_eq!(hospital.next.as_deref(), Some("street"));
    hospital.enemies.clear();
    let exit = hospital.exit.center();
    let mut run = Run::new(hospital, 1);
    run.set::<Health>(0, |health| health.current = 51.0);
    run.set::<Weapon>(0, |weapon| weapon.loaded = 5);
    run.app.world_mut().resource_mut::<Wounds>().total = 120.0;
    run.run(0.1);
    run.put(0, exit.x, exit.y);
    run.run(0.2);
    assert_eq!(
        run.app.world().resource::<State<AppState>>().get(),
        &AppState::Loading
    );
    assert_eq!(run.app.world().resource::<Passage>().level, "street");
    run.app.insert_resource(street());
    run.enter(AppState::InGame);
    run.run(0.5);
    assert_eq!(run.get::<Health>(0).current, 51.0);
    assert_eq!(run.get::<Weapon>(0).loaded, 5);
    assert_eq!(run.wounds().total, 120.0);
    assert!(run.get::<Position>(0).0.z > 0.0, "devant l'hôpital");
    assert!(run.app.world().get_resource::<Passage>().is_none());

    // L'entrée de la rue est un point de contrôle : mourir y ramène.
    let game = run.app.world().resource::<SaveSlot>().load().unwrap();
    assert_eq!(game.level, "street");
    let mut again = Run::new(street(), 0);
    again.enter(AppState::Loading);
    again.app.insert_resource(PendingRestore(game));
    again.enter(AppState::InGame);
    assert_eq!(again.get::<Health>(0).current, 51.0);
    assert_eq!(again.get::<Weapon>(0).loaded, 5);
    assert_eq!(again.wounds().total, 120.0);
}

#[test]
fn the_street_stays_wrecked_after_loading() {
    let mut run = Run::rampage(1);
    let wrecks = |run: &mut Run| {
        let world = run.app.world_mut();
        let mut blocks = world.query::<(&NetId, &Block)>();
        let mut broken: Vec<_> = blocks
            .iter(world)
            .filter(|(_, block)| block.broken)
            .map(|(id, _)| id.0)
            .collect();
        broken.sort();
        broken
    };
    // Il repart alors que le joueur est encore dans la rue.
    run.put(0, 0.0, -33.0);
    run.force(MonsterPhase::Retreat);
    assert!(run.until(30.0, |run| run.encounter().is_over()));
    run.run(0.1);
    let game = run.app.world().resource::<SaveSlot>().load().unwrap();
    let before = wrecks(&mut run);
    assert!(!before.is_empty(), "le front de mer est tombé");
    let mut again = Run::new(street(), 0);
    again.enter(AppState::Loading);
    again.app.insert_resource(PendingRestore(game));
    again.enter(AppState::InGame);
    assert_eq!(wrecks(&mut again), before);
    assert!(again.encounter().is_over(), "il ne revient pas");
    assert!(again.get::<Position>(0).0.z < -30.0, "là où il est reparti");
}

/// Avenue où un seul scénario est possible.
fn avenue_with(scenario: &str) -> LevelData {
    let mut level = avenue();
    let zone = level.director.as_mut().unwrap();
    zone.scenarios.retain(|other| other.name == scenario);
    assert_eq!(zone.scenarios.len(), 1);
    level
}

const KEY_SPOT: Vec2 = Vec2::new(7.2, 19.8);

fn take_metro_key(run: &mut Run) {
    run.put(0, KEY_SPOT.x, KEY_SPOT.y);
    run.run(0.1);
    run.use_at(0, Vec2::new(7.9, 20.9));
    assert_eq!(run.get::<Inventory>(0).count(ItemKind::MetroKey), 1);
}

#[test]
fn the_avenue_waits_for_the_key_then_he_comes() {
    let mut level = avenue();
    level.enemies.clear();
    let mut run = Run::new(level, 1);
    run.put(0, 0.0, -17.0);
    run.run(20.0);
    assert_eq!(run.phase(), MonsterPhase::Dormant, "trop tôt");
    take_metro_key(&mut run);
    run.run(1.5);
    assert_eq!(run.phase(), MonsterPhase::Omen, "il est dû");
    // Sans l'avoir vu partir, la sortie ne mène nulle part.
    run.put(0, -6.4, -65.0);
    run.run(1.0);
    assert_eq!(
        run.app.world().resource::<State<AppState>>().get(),
        &AppState::InGame
    );
    assert!(run.until(60.0, |run| run.phase() == MonsterPhase::Arrival));
    run.run(0.1);
    assert_eq!(run.director().appearances, 1);
    assert!(run.until(60.0, |run| {
        run.app.world().resource::<State<AppState>>().get() == &AppState::Ending
    }));
    assert!(run.director().since_appearance < 1.0);
}

/// La clé en main, elle remonte toute l'avenue d'abri en abri, que Ressac soit devant ou derrière.
#[test]
fn both_scenarios_can_be_survived_without_a_shot() {
    for (name, side) in [("north", 1.0), ("south", -1.0)] {
        let mut escapes = 0;
        for seed in 0..6 {
            let mut run = Run::new(avenue_with(name), 1);
            run.app.insert_resource(GameRng::from_seed(seed));
            take_metro_key(&mut run);
            let ok = flee_to_the_metro(&mut run, side);
            println!("{name}, graine {seed} : sauvée {ok}, {:?}", run.phase());
            assert_eq!(run.wounds().total, 0.0);
            escapes += u32::from(ok);
        }
        assert!(escapes >= 5, "{name} : {escapes} parties survivables sur 6");
    }
}

fn flee_to_the_metro(run: &mut Run, side: f32) -> bool {
    if !run.until(60.0, |run| run.phase() == MonsterPhase::Rampage) {
        return false;
    }
    let covers = [
        (3.2, 11.5),
        (-2.8, 0.5),
        (3.9, -11.5),
        (-3.6, -23.0),
        (4.2, -34.0),
        (-3.2, -48.0),
    ];
    for (x, z) in covers {
        let depth = if x < 0.0 { 2.4 } else { 1.2 };
        if !dash(run, Vec2::new(x, z + side * depth)) {
            return false;
        }
    }
    if !dash(run, Vec2::new(-2.7, -65.0)) {
        return false;
    }
    run.use_at(0, Vec2::new(-3.6, -65.0));
    run.use_at(0, Vec2::new(-3.6, -65.0));
    run.go(0, Vec2::new(-6.4, -65.0), 5.0)
        && run.until(10.0, |run| run.phase() == MonsterPhase::Retreat)
        && run.until(20.0, |run| {
            run.app.world().resource::<State<AppState>>().get() == &AppState::Ending
        })
}

#[test]
fn he_rises_on_the_chosen_side_and_wrecks_only_that_front() {
    for (name, sign) in [("north", -1.0), ("south", 1.0)] {
        let mut level = avenue_with(name);
        level.enemies.clear();
        let mut run = Run::new(level, 1);
        run.put(0, 0.0, -17.0);
        run.order(DirectorOrder::Appear);
        assert_eq!(run.phase(), MonsterPhase::Omen);
        run.force(MonsterPhase::Rampage);
        run.set::<Health>(0, |h| (h.current, h.max) = (1e6, 1e6));
        // À découvert, entre lui et le premier abri.
        run.put(0, 0.0, if sign < 0.0 { -64.0 } else { 23.0 });
        run.only(AttackKind::Blast);
        run.wait_for_attack();
        run.run(3.0);
        let stance = run.stance();
        assert!(stance.at.z * sign > 50.0, "{name} : {}", stance.at);
        assert!(
            (stance.mouth().z - stance.at.z) * sign < -15.0,
            "dos à la rue"
        );
        let world = run.app.world_mut();
        let mut blocks = world.query::<(&Block, &Transform)>();
        let fallen: Vec<f32> = blocks
            .iter(world)
            .filter(|(block, _)| block.falls && block.broken)
            .map(|(_, at)| at.translation.z)
            .collect();
        assert!(
            fallen.len() == 1 && fallen[0] * sign > 0.0,
            "{name} : {fallen:?}"
        );
        assert!(run.until(30.0, |run| run.get::<Health>(0).current < 1e6));
    }
}

#[test]
fn a_false_omen_fades_without_him() {
    let mut level = avenue();
    level.enemies.clear();
    let mut run = Run::new(level, 1);
    run.put(0, 0.0, -17.0);
    run.order(DirectorOrder::Skip(100.0));
    run.order(DirectorOrder::FalseOmen);
    assert_eq!(run.phase(), MonsterPhase::Omen);
    run.until(15.0, |run| run.phase() != MonsterPhase::Omen);
    assert_eq!(run.phase(), MonsterPhase::Dormant);
    run.run(0.1);
    let director = run.director();
    assert_eq!(director.appearances, 0);
    assert!(director.since_alert < 1.0 && director.since_appearance > 100.0);
    assert!(!run.encounter().is_over());
}

#[test]
fn he_needs_every_player_in_place_and_nobody_in_a_safe_room() {
    let start = |change: fn(&mut LevelData)| {
        let mut level = avenue();
        level.enemies.clear();
        change(&mut level);
        let mut run = Run::new(level, 2);
        run.put(0, 0.0, -17.0);
        run.put(1, 1.5, -17.0);
        run.order(DirectorOrder::Skip(10_000.0));
        run
    };
    let mut run = start(|_| {});
    assert!(run.until(120.0, |run| run.phase() == MonsterPhase::Omen));

    let mut run = start(|_| {});
    // L'un est trop au nord pour tous les scénarios.
    run.put(1, 0.0, -70.0);
    run.until(120.0, |run| {
        run.encounter().place(&avenue()).is_some() && run.phase() != MonsterPhase::Dormant
    });
    assert_eq!(run.director().appearances, 0);

    let mut run =
        start(|level| level.safe_rooms = vec![Area(Vec2::new(1.0, -18.0), Vec2::new(3.0, -16.0))]);
    run.until(120.0, |run| run.phase() != MonsterPhase::Dormant);
    assert_eq!(run.phase(), MonsterPhase::Dormant, "un joueur est à l'abri");
}

#[test]
fn the_director_remembers_across_levels_and_saves() {
    let mut street = street();
    street.enemies.clear();
    let mut run = Run::new(street, 1);
    {
        let mut director = run.app.world_mut().resource_mut::<Director>();
        (director.false_omens, director.appearances) = (2, 1);
        director.since_appearance = 100.0;
    }
    run.encounter_over();
    let exit = run.app.world().resource::<LevelData>().exit.center();
    run.put(0, exit.x, exit.y);
    run.run(0.2);
    assert_eq!(run.app.world().resource::<Passage>().level, "avenue");
    run.app.insert_resource(avenue());
    run.enter(AppState::InGame);
    run.run(0.5);
    let director = run.director();
    assert_eq!((director.false_omens, director.appearances), (2, 0));
    assert!(director.since_appearance >= 100.0);

    let game = run.app.world().resource::<SaveSlot>().load().unwrap();
    assert_eq!(game.level, "avenue");
    let mut again = Run::new(avenue(), 0);
    again.enter(AppState::Loading);
    again.app.insert_resource(PendingRestore(game));
    again.enter(AppState::InGame);
    assert_eq!(again.director().false_omens, 2);
    assert!(again.director().since_appearance >= 100.0);
}
