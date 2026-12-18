//! Interface : textes localisés, menus, inventaire, HUD.

mod hud;
mod inventory;
mod menu;

use bevy::{
    ecs::system::SystemParam, platform::collections::HashMap, prelude::*, reflect::TypePath,
};
use game_core::{AppState, data::RonAssetPlugin, inventory::ItemKind};
pub use menu::MenuSound;
use serde::Deserialize;

pub struct ClientUiPlugin;

impl Plugin for ClientUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            RonAssetPlugin::<Locale>::new("locale.ron"),
            hud::HudPlugin,
            menu::MenuPlugin,
            inventory::InventoryUiPlugin,
        ))
        .init_resource::<Overlay>()
        .insert_resource(ClearColor(Color::srgb_u8(0x0B, 0x0F, 0x12)))
        .configure_sets(
            Update,
            (OverlaySystems::Toggle, OverlaySystems::Draw).chain(),
        )
        .add_systems(
            Update,
            menu::pause_while_open
                .after(OverlaySystems::Draw)
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(OnExit(AppState::InGame), close_overlay)
        .add_systems(PreStartup, (install_font, load_locale))
        .add_systems(
            Update,
            menu::start_game.run_if(in_state(AppState::MainMenu)),
        )
        .add_systems(Update, apply_locale);
    }
}

/// Menu qui recouvre le jeu, s'il y en a un.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overlay {
    #[default]
    Closed,
    Inventory,
    Chest,
    Pause,
}

impl Overlay {
    pub fn is_open(self) -> bool {
        self != Self::Closed
    }

    fn shows_bag(self) -> bool {
        matches!(self, Self::Inventory | Self::Chest)
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum OverlaySystems {
    Toggle,
    Draw,
}

fn close_overlay(mut overlay: ResMut<Overlay>) {
    *overlay = Overlay::Closed;
}

/// Traductions, pour les textes composés. Les textes fixes utilisent `Localized`.
#[derive(SystemParam)]
pub struct Texts<'w> {
    current: Res<'w, CurrentLocale>,
    locales: Res<'w, Assets<Locale>>,
}

impl Texts<'_> {
    pub fn get(&self, key: &str) -> String {
        self.locales
            .get(&self.current.0)
            .and_then(|locale| locale.texts.get(key).cloned())
            .unwrap_or_else(|| key.to_owned())
    }

    /// Remplace `{}` par `value`.
    pub fn with(&self, key: &str, value: &str) -> String {
        self.get(key).replacen("{}", value, 1)
    }
}

pub fn item_key(item: ItemKind) -> &'static str {
    match item {
        ItemKind::Pistol => "item.pistol",
        ItemKind::Shotgun => "item.shotgun",
        ItemKind::Knife => "item.knife",
        ItemKind::PistolAmmo => "item.pistol_ammo",
        ItemKind::Shells => "item.shells",
        ItemKind::Bandage => "item.bandage",
        ItemKind::MedKit => "item.medkit",
        ItemKind::Satchel => "item.satchel",
        ItemKind::PharmacyKey => "item.pharmacy_key",
        ItemKind::StairsBadge => "item.stairs_badge",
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

/// La police intégrée à Bevy n'a pas tous les accents, dont celui d'Inès : on la remplace partout.
/// Intégrée au binaire pour être prête dès l'écran titre, sur le web aussi.
fn install_font(mut fonts: ResMut<Assets<Font>>) {
    const DATA: &[u8] = include_bytes!("../../../../assets/fonts/noto_sans_medium.ttf");
    if let Err(error) = fonts.insert(AssetId::default(), Font::from_bytes(DATA.to_vec())) {
        error!("police non installée : {error}");
    }
}

fn load_locale(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(CurrentLocale(assets.load("data/en.locale.ron")));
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

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::{menu::start_game, *};

    #[test]
    fn any_key_starts_the_game() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_state(AppState::MainMenu)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_message::<CursorMoved>()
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
            ron::from_str(include_str!("../../../../assets/data/en.locale.ron")).unwrap();
        let catalog: game_core::inventory::ItemCatalog =
            ron::from_str(include_str!("../../../../assets/data/main.items.ron")).unwrap();
        for item in catalog.items.keys() {
            for key in [
                item_key(*item).to_owned(),
                format!("{}.about", item_key(*item)),
            ] {
                assert!(locale.texts.contains_key(&key), "texte manquant : {key}");
            }
        }
        // Chaque clé citée dans le code de l'interface doit exister.
        let sources = [
            include_str!("menu.rs"),
            include_str!("inventory.rs"),
            include_str!("hud.rs"),
        ];
        for word in sources.iter().flat_map(|source| source.split('"')) {
            let families = [
                "title.", "menu.", "over.", "ending.", "pause.", "bag.", "refusal.", "hud.", "say.",
            ];
            if families.iter().any(|family| word.starts_with(family)) {
                assert!(locale.texts.contains_key(word), "texte manquant : {word}");
            }
        }
    }
}
