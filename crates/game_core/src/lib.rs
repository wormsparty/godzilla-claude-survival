//! Simulation du jeu. Cette crate ne dépend jamais de `game_client`.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub mod combat;
pub mod data;
pub mod director;
pub mod enemies;
pub mod interaction;
pub mod inventory;
pub mod level;
pub mod monster;
pub mod navigation;
pub mod player;
pub mod rng;
pub mod save;

pub use avian3d;

/// Fréquence de la simulation.
pub const TICK_RATE_HZ: f64 = 60.0;

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Boot,
    MainMenu,
    Loading,
    InGame,
    GameOver,
    Ending,
}

/// Identifiant stable d'un objet de simulation, indépendant de son `Entity` locale.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NetId(pub u32);

/// Assemble toute la simulation. Requiert `StatesPlugin` et `AssetPlugin`.
pub struct GameCorePlugin {
    pub seed: u64,
}

impl Plugin for GameCorePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .insert_resource(Time::<Fixed>::from_hz(TICK_RATE_HZ))
            .insert_resource(rng::GameRng::from_seed(self.seed))
            .add_plugins(avian3d::PhysicsPlugins::default())
            .add_plugins((
                player::PlayerPlugin,
                combat::CombatPlugin,
                inventory::InventoryPlugin,
                enemies::EnemiesPlugin,
                monster::MonsterPlugin,
                director::DirectorPlugin,
                interaction::InteractionPlugin,
                level::LevelPlugin,
                save::SavePlugin,
            ));
    }
}
