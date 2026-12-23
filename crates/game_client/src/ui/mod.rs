//! Interface : textes localisés, menus, inventaire, HUD.

mod curtain;
mod hud;
mod inventory;
mod menu;
mod options;
mod touch;

use bevy::{
    ecs::system::SystemParam, platform::collections::HashMap, prelude::*, reflect::TypePath,
    window::PrimaryWindow,
};
use game_core::{AppState, data::RonAssetPlugin, inventory::ItemKind};
pub use menu::MenuSound;
use serde::Deserialize;

pub struct ClientUiPlugin;

impl Plugin for ClientUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            RonAssetPlugin::<Locale>::new("locale.ron"),
            curtain::CurtainPlugin,
            hud::HudPlugin,
            menu::MenuPlugin,
            options::OptionsPlugin,
            inventory::InventoryUiPlugin,
            touch::TouchUiPlugin,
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
        .add_systems(Update, apply_locale)
        .add_systems(First, fit_interface);
    }
}

const LIGHT: Color = Color::srgb(0.914, 0.894, 0.812);
const INK: Color = Color::srgb(0.043, 0.059, 0.071);

/// Plus petite surface où tous les menus tiennent, en unités d'interface.
const SMALLEST: Vec2 = Vec2::new(760.0, 560.0);

/// Sur un petit écran, toute l'interface rétrécit ensemble.
fn fit_interface(windows: Query<&Window, With<PrimaryWindow>>, mut scale: ResMut<UiScale>) {
    for window in &windows {
        let fit = (window.size() / SMALLEST).min_element().clamp(0.25, 1.0);
        if scale.0 != fit {
            scale.0 = fit;
        }
    }
}

fn shown(visible: bool) -> Visibility {
    if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    }
}

/// Menu qui recouvre le jeu, s'il y en a un.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overlay {
    #[default]
    Closed,
    Inventory,
    Pause,
    /// Aussi ouvert depuis l'écran titre.
    Options,
}

impl Overlay {
    pub fn is_open(self) -> bool {
        self != Self::Closed
    }

    fn shows_bag(self) -> bool {
        self == Self::Inventory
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
    use super::*;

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
            include_str!("curtain.rs"),
            include_str!("inventory.rs"),
            include_str!("hud.rs"),
            include_str!("options.rs"),
            include_str!("touch.rs"),
        ];
        for word in sources.iter().flat_map(|source| source.split('"')) {
            let families = [
                "title.", "menu.", "over.", "ending.", "pause.", "bag.", "refusal.", "hud.",
                "say.", "options.", "credits.", "touch.",
            ];
            if families.iter().any(|family| word.starts_with(family)) {
                assert!(locale.texts.contains_key(word), "texte manquant : {word}");
            }
        }
    }
}
