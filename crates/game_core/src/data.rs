//! Chargement de fichiers de données RON par l'`AssetServer`, donc compatible WASM.

use std::marker::PhantomData;

use bevy::{
    asset::{AssetLoader, LoadContext, io::Reader},
    prelude::*,
    reflect::TypePath,
};
use serde::de::DeserializeOwned;

/// Enregistre `T` comme asset chargé depuis les fichiers RON portant cette extension.
pub struct RonAssetPlugin<T> {
    extension: &'static str,
    marker: PhantomData<fn() -> T>,
}

impl<T> RonAssetPlugin<T> {
    pub fn new(extension: &'static str) -> Self {
        Self {
            extension,
            marker: PhantomData,
        }
    }
}

impl<T: Asset + DeserializeOwned> Plugin for RonAssetPlugin<T> {
    fn build(&self, app: &mut App) {
        app.init_asset::<T>().register_asset_loader(RonLoader::<T> {
            extensions: [self.extension],
            marker: PhantomData,
        });
    }
}

#[derive(TypePath)]
struct RonLoader<T: TypePath> {
    extensions: [&'static str; 1],
    marker: PhantomData<fn() -> T>,
}

impl<T: Asset + DeserializeOwned> AssetLoader for RonLoader<T> {
    type Asset = T;
    type Settings = ();
    type Error = BevyError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _context: &mut LoadContext<'_>,
    ) -> Result<T, BevyError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(ron::de::from_bytes(&bytes)?)
    }

    fn extensions(&self) -> &[&str] {
        &self.extensions
    }
}
