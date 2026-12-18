//! Rendu « affiche sérigraphiée ».
//!
//! Les matériaux n'écrivent pas une couleur mais un **ton** (0 = encre, 1 = ombre, 2 = ambiance,
//! 3 = lumière), la profondeur et la normale. La passe `InkPost` trace les contours, pose la
//! trame et traduit enfin les tons en couleurs de palette. Changer de palette ne touche donc à
//! aucun matériau, et la bascule peut se répandre à l'écran comme une tache.

use bevy::prelude::*;
use bevy_asset_loader::prelude::*;
use game_core::{AppState, data::RonAssetPlugin};

pub mod hatching;
pub mod ink_material;
pub mod palette;
pub mod post;
pub mod style;

pub use ink_material::{InkExtension, InkMaterial, InkParams};
pub use palette::PaletteBlend;
pub use post::{InkCamera, InkPost};
pub use style::InkStyle;

pub struct InkRenderPlugin;

impl Plugin for InkRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            RonAssetPlugin::<InkStyle>::new("style.ron"),
            ink_material::InkMaterialPlugin,
            palette::PalettePlugin,
            post::InkPostPlugin,
        ))
        .add_loading_state(
            LoadingState::new(AppState::Loading)
                .continue_to_state(AppState::InGame)
                .on_failure_continue_to_state(AppState::MainMenu)
                .load_collection::<StyleAssets>(),
        );
    }
}

#[derive(AssetCollection, Resource)]
pub struct StyleAssets {
    #[asset(path = "data/main.style.ron")]
    pub style: Handle<InkStyle>,
}
