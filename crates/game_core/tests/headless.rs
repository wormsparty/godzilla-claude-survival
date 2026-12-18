//! La simulation doit tourner sans fenêtre ni rendu.

use std::time::Duration;

use bevy::{
    mesh::MeshPlugin, prelude::*, state::app::StatesPlugin, time::TimeUpdateStrategy,
    transform::TransformPlugin,
};
use game_core::{
    GameCorePlugin,
    avian3d::prelude::*,
    monster::{MonsterPhase, RequestMonsterPhase},
    rng::GameRng,
};
use rand::RngCore;

fn headless_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        MeshPlugin,
        StatesPlugin,
        GameCorePlugin { seed: 7 },
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )));
    app.finish();
    app.cleanup();
    app
}

fn request(app: &mut App, phase: MonsterPhase, forced: bool) -> MonsterPhase {
    app.world_mut()
        .write_message(RequestMonsterPhase { phase, forced });
    for _ in 0..3 {
        app.update();
    }
    *app.world().resource::<MonsterPhase>()
}

#[test]
fn capsule_lands_on_the_floor() {
    let mut app = headless_app();
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(20.0, 1.0, 20.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
    ));
    let capsule = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            LockedAxes::ROTATION_LOCKED,
            Collider::capsule(0.35, 1.0),
            Transform::from_xyz(0.0, 4.0, 0.0),
        ))
        .id();
    for _ in 0..180 {
        app.update();
    }
    let height = app.world().get::<Transform>(capsule).unwrap().translation.y;
    assert!((height - 0.85).abs() < 0.05, "hauteur finale : {height}");
}

#[test]
fn monster_follows_its_cycle() {
    let mut app = headless_app();
    assert_eq!(
        request(&mut app, MonsterPhase::Rampage, false),
        MonsterPhase::Dormant,
        "on ne saute pas le présage"
    );
    for phase in [
        MonsterPhase::Omen,
        MonsterPhase::Arrival,
        MonsterPhase::Rampage,
        MonsterPhase::Retreat,
        MonsterPhase::Dormant,
        MonsterPhase::Omen,
        MonsterPhase::Dormant,
    ] {
        assert_eq!(request(&mut app, phase, false), phase);
    }
    assert_eq!(
        request(&mut app, MonsterPhase::Rampage, true),
        MonsterPhase::Rampage
    );
}

#[test]
fn rng_is_reproducible_and_survives_saving() {
    let mut a = GameRng::from_seed(42);
    let mut b = GameRng::from_seed(42);
    assert_eq!(a.next_u64(), b.next_u64());
    let saved = ron::to_string(&a).unwrap();
    let mut restored: GameRng = ron::from_str(&saved).unwrap();
    assert_eq!(a.next_u64(), restored.next_u64());
    assert_ne!(
        GameRng::from_seed(1).next_u64(),
        GameRng::from_seed(2).next_u64()
    );
}
