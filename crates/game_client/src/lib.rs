//! Présentation : lit l'état de la simulation, lui envoie des intentions, ne la modifie jamais.

use bevy::prelude::*;
use game_core::AppState;

pub mod animation;
pub mod audio;
pub mod camera;
pub mod creatures;
pub mod dev;
pub mod input;
pub mod level;
pub mod loading;
pub mod monster;
pub mod platform;
pub mod render;
pub mod settings;
pub mod ui;

pub struct GameClientPlugin;

impl Plugin for GameClientPlugin {
    fn build(&self, app: &mut App) {
        let trial = app
            .world()
            .get_resource::<dev::LaunchOptions>()
            .is_some_and(|options| options.scene.is_some());
        app.insert_resource(platform::save_slot(trial))
            .add_plugins((
                settings::SettingsPlugin,
                loading::LoadingPlugin,
                render::InkRenderPlugin,
                camera::ClientCameraPlugin,
                animation::ClientAnimationPlugin,
                audio::ClientAudioPlugin,
                input::ClientInputPlugin,
                level::ClientLevelPlugin,
                creatures::CreaturesPlugin,
                monster::GiantPlugin,
                ui::ClientUiPlugin,
                dev::DevPlugin,
            ))
            .add_systems(OnEnter(AppState::Boot), leave_boot);
    }
}

fn leave_boot(options: Res<dev::LaunchOptions>, mut next: ResMut<NextState<AppState>>) {
    // Une scène demandée en ligne de commande saute l'écran titre.
    next.set(if options.scene.is_some() {
        AppState::Loading
    } else {
        AppState::MainMenu
    });
}
