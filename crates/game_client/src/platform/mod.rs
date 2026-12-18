//! Seul endroit du client autorisé à toucher au système hôte (fichiers, horloge).

use std::path::PathBuf;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

use game_core::save::SaveSlot;
#[cfg(not(target_arch = "wasm32"))]
use game_core::save::SaveStorage;

/// Partie enregistrée dans le dossier de données de l'utilisateur.
#[cfg(not(target_arch = "wasm32"))]
pub struct FileStorage(PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl FileStorage {
    /// `None` si le système n'indique aucun dossier où écrire.
    pub fn in_user_folder() -> Option<Self> {
        let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let data = folder("XDG_DATA_HOME")
            .or_else(|| folder("APPDATA"))
            .or_else(|| folder("HOME").map(|home| home.join(".local/share")))?;
        Some(Self(data.join("ressac/partie.ron")))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl SaveStorage for FileStorage {
    fn read(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }

    fn write(&mut self, text: &str) -> Result<(), String> {
        let write = || {
            if let Some(folder) = self.0.parent() {
                std::fs::create_dir_all(folder)?;
            }
            // Écrire à côté puis renommer : une coupure ne détruit pas la partie précédente.
            let draft = self.0.with_extension("tmp");
            std::fs::write(&draft, text)?;
            std::fs::rename(&draft, &self.0)
        };
        write().map_err(|error: std::io::Error| error.to_string())
    }
}

/// Sauvegarde sur disque. Le web garde la mémoire vive jusqu'à M9, comme une scène ouverte
/// directement : un essai ne doit pas écraser la vraie partie.
pub fn save_slot(trial: bool) -> SaveSlot {
    if trial {
        return SaveSlot::default();
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(storage) = FileStorage::in_user_folder() {
        return SaveSlot::new(storage);
    }
    SaveSlot::default()
}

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
