//! Interface : textes localisés et écran titre.

mod hud;

use bevy::{platform::collections::HashMap, prelude::*, reflect::TypePath};
use game_core::{AppState, data::RonAssetPlugin};
use serde::Deserialize;

pub struct ClientUiPlugin;

impl Plugin for ClientUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((RonAssetPlugin::<Locale>::new("locale.ron"), hud::HudPlugin))
            .add_systems(PreStartup, load_locale)
            .add_systems(OnEnter(AppState::MainMenu), show_title)
            .add_systems(Update, start_game.run_if(in_state(AppState::MainMenu)))
            .add_systems(Update, apply_locale);
    }
}

#[derive(Asset, TypePath, Debug, Deserialize)]
pub struct Locale {
    texts: HashMap<String, String>,
}

#[derive(Resource)]
struct CurrentLocale(Handle<Locale>);

/// Remplit le `Text` de l'entité avec la traduction de cette clé.
#[derive(Component)]
#[require(Text)]
pub struct Localized(pub &'static str);

fn load_locale(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(CurrentLocale(assets.load("data/fr.locale.ron")));
}

fn apply_locale(
    locale: Res<CurrentLocale>,
    locales: Res<Assets<Locale>>,
    mut texts: Query<(Ref<Localized>, &mut Text)>,
) {
    let Some(current) = locales.get(&locale.0) else {
        return;
    };
    for (key, mut text) in &mut texts {
        if key.is_added() || locales.is_changed() {
            **text = current.texts.get(key.0).cloned().unwrap_or_else(|| {
                warn!("texte manquant : {}", key.0);
                key.0.to_owned()
            });
        }
    }
}

fn show_title(mut commands: Commands) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::MainMenu)));
    commands.spawn((
        DespawnOnExit(AppState::MainMenu),
        Node {
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![Localized("title.start")],
    ));
}

// Sur le web, l'audio et la capture de la souris exigent ce premier geste de l'utilisateur.
fn start_game(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<&Gamepad>,
    mut next: ResMut<NextState<AppState>>,
) {
    if keys.get_just_pressed().next().is_some()
        || mouse.get_just_pressed().next().is_some()
        || gamepads
            .iter()
            .any(|pad| pad.get_just_pressed().next().is_some())
    {
        next.set(AppState::Loading);
    }
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;

    #[test]
    fn any_key_starts_the_game() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_state(AppState::MainMenu)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, start_game.run_if(in_state(AppState::MainMenu)));
        app.update();
        app.update();
        assert_eq!(
            **app.world().resource::<State<AppState>>(),
            AppState::MainMenu
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyA);
        app.update();
        app.update();
        assert_eq!(
            **app.world().resource::<State<AppState>>(),
            AppState::Loading
        );
    }

    #[test]
    fn shipped_locale_is_valid() {
        let locale: Locale =
            ron::from_str(include_str!("../../../../assets/data/fr.locale.ron")).unwrap();
        assert!(locale.texts.contains_key("title.start"));
    }
}
