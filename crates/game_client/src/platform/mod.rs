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
    fn in_user_folder(name: &str) -> Option<Self> {
        let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let data = folder("XDG_DATA_HOME")
            .or_else(|| folder("APPDATA"))
            .or_else(|| folder("HOME").map(|home| home.join(".local/share")))?;
        Some(Self(data.join("ressac").join(name)))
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
    if let Some(storage) = FileStorage::in_user_folder("partie.ron") {
        return SaveSlot::new(storage);
    }
    SaveSlot::default()
}

/// Options du joueur, à côté de la sauvegarde sur desktop, dans le navigateur sur le web.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_settings() -> Option<String> {
    FileStorage::in_user_folder(SETTINGS)?.read()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn write_settings(text: &str) -> Result<(), String> {
    FileStorage::in_user_folder(SETTINGS)
        .ok_or("aucun dossier où écrire")?
        .write(text)
}

const SETTINGS: &str = "options.ron";

/// Téléphone ou tablette. Sur desktop, un écran tactile est reconnu au premier contact.
#[cfg(not(target_arch = "wasm32"))]
pub fn is_handheld() -> bool {
    false
}

/// Faux là où le navigateur ne le permet pas, sur iPhone notamment.
#[cfg(not(target_arch = "wasm32"))]
pub fn can_fullscreen() -> bool {
    true
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::SETTINGS;

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    /// Absent si le navigateur refuse le stockage, en navigation privée par exemple.
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    /// Le site partage son stockage avec les autres pages du même domaine.
    fn key() -> String {
        format!("ressac/{SETTINGS}")
    }

    pub fn read_settings() -> Option<String> {
        storage()?.get_item(&key()).ok()?
    }

    pub fn write_settings(text: &str) -> Result<(), String> {
        storage()
            .ok_or("stockage du navigateur indisponible")?
            .set_item(&key(), text)
            .map_err(|error| format!("{error:?}"))
    }

    pub fn is_handheld() -> bool {
        web_sys::window()
            .and_then(|window| window.match_media("(pointer: coarse)").ok()?)
            .is_some_and(|query| query.matches())
    }

    pub fn is_fullscreen() -> bool {
        document().is_some_and(|document| document.fullscreen_element().is_some())
    }

    pub fn can_fullscreen() -> bool {
        document().is_some_and(|document| document.fullscreen_enabled())
    }

    /// Le navigateur n'accepte la demande que pendant un geste : c'est `web/index.html` qui la
    /// fait, au prochain contact, s'il lit ici que le joueur le veut.
    pub fn want_fullscreen(wanted: bool) {
        let Some(document) = document() else {
            return;
        };
        if let Some(page) = document.document_element()
            && let Err(error) =
                page.set_attribute("data-fullscreen", if wanted { "on" } else { "off" })
        {
            bevy::log::warn!("plein écran : {error:?}");
        }
        if !wanted && document.fullscreen_element().is_some() {
            document.exit_fullscreen();
        }
    }

    pub fn is_pointer_locked() -> bool {
        document().is_some_and(|document| document.pointer_lock_element().is_some())
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::{
    can_fullscreen, is_fullscreen, is_handheld, is_pointer_locked, read_settings, want_fullscreen,
    write_settings,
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
