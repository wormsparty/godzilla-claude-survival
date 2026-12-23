//! Options du joueur : affichage, son, commandes. Enregistrées à part de la partie.

use std::num::NonZeroU32;

use bevy::{
    prelude::*,
    window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode},
};
use serde::{Deserialize, Serialize};

use crate::platform;

/// Le navigateur impose sa synchronisation et n'accorde le plein écran que sur un geste.
pub const WEB: bool = cfg!(target_arch = "wasm32");

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Settings>()
            .add_systems(PreUpdate, fullscreen_keys.after(bevy::input::InputSystems))
            .add_systems(
                Last,
                (apply_window, keep).run_if(resource_exists_and_changed::<Settings>),
            );
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Update, follow_browser);
    }
}

/// Les pourcentages sont entiers, pour s'afficher et s'enregistrer sans arrondi.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub fullscreen: bool,
    /// Sur un téléphone, la page passe en plein écran au premier contact et y revient.
    pub phone_fullscreen: bool,
    pub vsync: bool,
    /// Définition du rendu 3D, en pour cent de celle de la fenêtre. L'interface reste nette.
    pub resolution: i32,
    /// Degrés ajoutés au champ de vision.
    pub field_of_view: i32,
    pub master_volume: i32,
    pub effects_volume: i32,
    pub mouse_sensitivity: i32,
    pub stick_sensitivity: i32,
    pub touch_sensitivity: i32,
    pub invert_y: bool,
    pub show_fps: bool,
    /// Faux pour un essai automatique : il ne doit pas toucher aux options du joueur.
    #[serde(skip)]
    kept: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fullscreen: !WEB,
            phone_fullscreen: true,
            vsync: true,
            resolution: 100,
            field_of_view: 0,
            master_volume: 100,
            effects_volume: 100,
            mouse_sensitivity: 100,
            stick_sensitivity: 100,
            touch_sensitivity: 100,
            invert_y: false,
            show_fps: false,
            kept: false,
        }
    }
}

impl Settings {
    /// Options enregistrées, ou celles d'origine si elles manquent ou sont illisibles.
    pub fn load() -> Self {
        let mut settings = platform::read_settings()
            .and_then(|text| {
                ron::from_str::<Self>(&text)
                    .inspect_err(|error| warn!("options illisibles : {error}"))
                    .ok()
            })
            .unwrap_or_else(Self::first_run);
        settings.kept = true;
        settings.fullscreen &= !WEB;
        settings.clamp();
        settings
    }

    /// Un téléphone a plus de pixels qu'un écran de bureau pour une puce bien plus faible.
    fn first_run() -> Self {
        Self {
            resolution: if platform::is_handheld() { 60 } else { 100 },
            ..default()
        }
    }

    /// Réglages fixes et fenêtre ordinaire, pour les captures et les mesures.
    pub fn for_script(vsync: bool) -> Self {
        Self {
            fullscreen: false,
            vsync,
            ..default()
        }
    }

    /// Ramène chaque valeur dans ses bornes : le fichier a pu être modifié à la main.
    pub fn clamp(&mut self) {
        for (value, (low, high)) in [
            (&mut self.resolution, (50, 100)),
            (&mut self.field_of_view, (-10, 20)),
            (&mut self.master_volume, (0, 100)),
            (&mut self.effects_volume, (0, 100)),
            (&mut self.mouse_sensitivity, (10, 300)),
            (&mut self.stick_sensitivity, (10, 300)),
            (&mut self.touch_sensitivity, (10, 300)),
        ] {
            *value = (*value).clamp(low, high);
        }
    }

    pub fn window_mode(&self) -> WindowMode {
        if self.fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        }
    }

    pub fn present_mode(&self) -> PresentMode {
        if self.vsync {
            PresentMode::Fifo
        } else {
            PresentMode::AutoNoVsync
        }
    }

    /// Images d'avance confiées à l'écran. Avec les 2 d'origine, la synchronisation ratait par
    /// périodes un rafraîchissement sur trois : 90 à 110 images/s au lieu de 144, carte graphique
    /// à moitié libre.
    pub fn frame_latency(&self) -> Option<NonZeroU32> {
        NonZeroU32::new(if self.vsync { 3 } else { 2 })
    }

    /// Multiplicateurs du regard : droite, haut.
    pub fn look(&self, sensitivity: i32) -> Vec2 {
        let size = fraction(sensitivity);
        Vec2::new(size, if self.invert_y { -size } else { size })
    }
}

pub fn fraction(percent: i32) -> f32 {
    percent as f32 / 100.0
}

/// F11, Alt+Entrée ou Ctrl+Entrée.
fn fullscreen_keys(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<Settings>) {
    use KeyCode::*;
    let held = keys.any_pressed([AltLeft, AltRight, ControlLeft, ControlRight]);
    if keys.just_pressed(F11) || held && keys.just_pressed(Enter) {
        settings.fullscreen = !settings.fullscreen;
    }
}

fn apply_window(settings: Res<Settings>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    #[cfg(target_arch = "wasm32")]
    if platform::is_handheld() {
        platform::want_fullscreen(settings.phone_fullscreen);
    }
    for mut window in &mut windows {
        // Toucher à une fenêtre sans la changer recréerait sa surface.
        if window.mode != settings.window_mode() {
            window.mode = settings.window_mode();
        }
        if window.present_mode != settings.present_mode() {
            window.present_mode = settings.present_mode();
        }
        if window.desired_maximum_frame_latency != settings.frame_latency() {
            window.desired_maximum_frame_latency = settings.frame_latency();
        }
    }
}

fn keep(settings: Res<Settings>) {
    if !settings.kept || settings.is_added() {
        return;
    }
    let saved = ron::to_string(&*settings)
        .map_err(|error| error.to_string())
        .and_then(|text| platform::write_settings(&text));
    if let Err(error) = saved {
        warn!("options non enregistrées : {error}");
    }
}

/// Le joueur peut quitter le plein écran par le navigateur, ou celui-ci le refuser.
#[cfg(target_arch = "wasm32")]
fn follow_browser(time: Res<Time<Real>>, mut settings: ResMut<Settings>, mut pending: Local<f32>) {
    /// Secondes laissées au navigateur pour répondre.
    const PATIENCE: f32 = 1.5;
    if !settings.fullscreen {
        *pending = 0.0;
    } else if platform::is_fullscreen() {
        *pending = PATIENCE;
    } else {
        *pending += time.delta_secs();
        if *pending > PATIENCE {
            settings.fullscreen = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let settings = Settings {
            effects_volume: 30,
            invert_y: true,
            ..default()
        };
        let text = ron::to_string(&settings).unwrap();
        assert_eq!(ron::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn partial_or_absurd_files_stay_playable() {
        let mut settings: Settings = ron::from_str("(resolution: 0, effects_volume: 900)").unwrap();
        settings.clamp();
        assert_eq!((settings.resolution, settings.effects_volume), (50, 100));
        assert!(settings.vsync && settings.fullscreen);
    }
}
