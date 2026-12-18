//! Seul endroit du client autorisé à toucher au système hôte (fichiers, horloge).

use std::path::PathBuf;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

/// Capture la fenêtre dans un fichier, puis exécute `then`.
pub fn capture_window(
    commands: &mut Commands,
    path: PathBuf,
    then: impl Fn(&mut Commands) + Send + Sync + 'static,
) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        error!("dossier de capture inaccessible : {error}");
    }
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(move |_: On<ScreenshotCaptured>, mut commands: Commands| then(&mut commands));
}
