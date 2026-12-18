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
pub mod platform;
pub mod render;
pub mod ui;

pub struct GameClientPlugin;

impl Plugin for GameClientPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(platform::save_slot())
            .add_plugins((
                loading::LoadingPlugin,
                render::InkRenderPlugin,
                camera::ClientCameraPlugin,
                animation::ClientAnimationPlugin,
                audio::ClientAudioPlugin,
                input::ClientInputPlugin,
                level::ClientLevelPlugin,
                creatures::CreaturesPlugin,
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
