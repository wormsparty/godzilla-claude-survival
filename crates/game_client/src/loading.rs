//! État de chargement : tout ce qui doit être prêt avant d'entrer en jeu.

use bevy::prelude::*;
use bevy_asset_loader::prelude::*;
use game_core::{
    AppState, combat::WeaponCatalog, enemies::EnemyCatalog, inventory::ItemCatalog,
    level::LevelData, player::PlayerTuning,
};

use crate::{
    animation::CharacterAssets,
    audio::{MusicAssets, MusicTuning, SoundAssets},
    camera::CameraTuning,
    dev::LaunchOptions,
    input::Bindings,
    render::StyleAssets,
};

pub struct LoadingPlugin;

impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.add_loading_state(
            LoadingState::new(AppState::Loading)
                .continue_to_state(AppState::InGame)
                .on_failure_continue_to_state(AppState::MainMenu)
                .load_collection::<StyleAssets>()
                .load_collection::<CharacterAssets>()
                .load_collection::<SoundAssets>()
                .load_collection::<MusicAssets>()
                .load_collection::<TuningAssets>(),
        )
        .add_systems(
            OnExit(AppState::Loading),
            (
                publish::<PlayerTuning>,
                publish::<WeaponCatalog>,
                publish::<ItemCatalog>,
                publish::<EnemyCatalog>,
                publish::<LevelData>.run_if(plays_a_level),
                publish::<CameraTuning>,
                publish::<Bindings>,
                publish::<MusicTuning>,
            ),
        );
    }
}

#[derive(AssetCollection, Resource)]
struct TuningAssets {
    #[asset(path = "data/main.player.ron")]
    player: Handle<PlayerTuning>,
    #[asset(path = "data/main.weapons.ron")]
    weapons: Handle<WeaponCatalog>,
    #[asset(path = "data/main.items.ron")]
    items: Handle<ItemCatalog>,
    #[asset(path = "data/main.enemies.ron")]
    enemies: Handle<EnemyCatalog>,
    #[asset(path = "levels/hospital.level.ron")]
    level: Handle<LevelData>,
    #[asset(path = "data/main.camera.ron")]
    camera: Handle<CameraTuning>,
    #[asset(path = "data/default.bindings.ron")]
    bindings: Handle<Bindings>,
    #[asset(path = "data/main.music.ron")]
    music: Handle<MusicTuning>,
}

/// Les scènes de test construisent leur propre décor.
fn plays_a_level(options: Res<LaunchOptions>) -> bool {
    matches!(options.scene.as_deref(), None | Some("hospital"))
}

trait Tuning: Asset + Resource + Clone {
    fn handle(assets: &TuningAssets) -> &Handle<Self>;
}

macro_rules! tuning {
    ($($kind:ty => $field:ident),* $(,)?) => {
        $(impl Tuning for $kind {
            fn handle(assets: &TuningAssets) -> &Handle<Self> {
                &assets.$field
            }
        })*
    };
}

tuning!(
    PlayerTuning => player,
    WeaponCatalog => weapons,
    ItemCatalog => items,
    EnemyCatalog => enemies,
    LevelData => level,
    CameraTuning => camera,
    Bindings => bindings,
    MusicTuning => music,
);

/// La simulation lit ses réglages dans une ressource, sans connaître l'`AssetServer`.
fn publish<T: Tuning>(
    mut commands: Commands,
    handles: Option<Res<TuningAssets>>,
    assets: Res<Assets<T>>,
) {
    if let Some(value) = handles.and_then(|handles| assets.get(T::handle(&handles)).cloned()) {
        commands.insert_resource(value);
    }
}
