//! Rendu « affiche sérigraphiée ».
//!
//! Les matériaux n'écrivent pas une couleur mais un **ton** (0 = encre, 1 = ombre, 2 = ambiance,
//! 3 = lumière), la profondeur et la normale. La passe `InkPost` trace les contours, pose la
//! trame et traduit enfin les tons en couleurs de palette.

use bevy::prelude::*;
use bevy_asset_loader::prelude::*;
use game_core::data::RonAssetPlugin;

pub mod effects;
pub mod hatching;
pub mod ink_material;
pub mod kit;
pub mod post;
pub mod scale;
pub mod style;

pub use ink_material::{InkExtension, InkMaterial, InkParams};
pub use kit::{InkBatch, InkKit};
pub use post::{InkCamera, InkPost};
pub use style::InkStyle;

/// WebGL2 n'accepte qu'une lumière directionnelle, à une cascade, et une lampe ponctuelle à ombres.
pub const WEBGL2: bool = cfg!(target_arch = "wasm32");

pub struct InkRenderPlugin;

impl Plugin for InkRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<kit::InkCache>().add_plugins((
            RonAssetPlugin::<InkStyle>::new("style.ron"),
            ink_material::InkMaterialPlugin,
            post::InkPostPlugin,
            scale::ScalePlugin,
            effects::EffectsPlugin,
        ));
    }
}

#[derive(AssetCollection, Resource)]
pub struct StyleAssets {
    #[asset(path = "data/main.style.ron")]
    pub style: Handle<InkStyle>,
}
