//! Outils de développement : scènes de test, captures, mesures, raccourcis.

use std::path::PathBuf;

use bevy::{
    camera_controller::free_camera::{FreeCamera, FreeCameraPlugin},
    diagnostic::DiagnosticsStore,
    prelude::*,
    render::diagnostic::RenderDiagnosticsPlugin,
};
use game_core::{
    AppState,
    monster::{MonsterPhase, RequestMonsterPhase},
};

use crate::{platform, render::PaletteBlend};

mod autopilot;
mod director;
mod range;
mod scenes;

/// Images rendues avant une capture ou une mesure, le temps de compiler les shaders.
const WARMUP_FRAMES: u32 = 150;

#[derive(Resource, Clone, Debug, Default)]
pub struct LaunchOptions {
    pub scene: Option<String>,
    /// Capture la fenêtre dans ce fichier, puis quitte.
    pub screenshot: Option<PathBuf>,
    /// Mesure ce nombre d'images, affiche le résultat, puis quitte.
    pub bench: Option<u32>,
    /// Phase du monstre forcée au démarrage.
    pub phase: Option<MonsterPhase>,
    /// Secondes entre deux passages automatiques à la phase suivante.
    pub cycle: Option<f32>,
    /// Fige le mélange de palettes.
    pub blend: Option<f32>,
    /// Avance accordée à l'horloge du directeur, en secondes.
    pub skip: f32,
    /// Décale la caméra de la scène, pour comparer deux points de vue.
    pub camera_offset: Vec3,
    /// Actions tenues par le pilote automatique, voir `autopilot`.
    pub act: Vec<String>,
    /// Orientation de départ de la caméra d'épaule : droite, haut, en degrés.
    pub look: (f32, f32),
    /// Taille de la fenêtre, en pixels.
    pub size: Option<(u32, u32)>,
    /// Position de départ du joueur (x, z).
    pub spawn: Vec2,
    /// Nombre de captures successives et images entre deux captures.
    pub frames: Option<(u32, u32)>,
}

pub struct DevPlugin;

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LaunchOptions>()
            .init_resource::<FramesShown>()
            .add_plugins((
                FreeCameraPlugin,
                RenderDiagnosticsPlugin,
                scenes::ScenesPlugin,
                autopilot::AutopilotPlugin,
                director::DirectorPanelPlugin,
            ))
            .add_systems(OnEnter(AppState::InGame), apply_launch_options)
            .add_systems(OnEnter(AppState::InGame), restart_count.run_if(run_once))
            .add_systems(
                Update,
                (
                    (count_frames, automatic_capture)
                        .chain()
                        .run_if(not(in_state(AppState::Loading))),
                    (shortcuts, cycle_phases, benchmark)
                        .after(count_frames)
                        .run_if(in_state(AppState::InGame)),
                ),
            );
    }
}

#[derive(Resource, Default)]
struct FramesShown(u32);

fn restart_count(mut frames: ResMut<FramesShown>) {
    frames.0 = 0;
}

fn count_frames(mut frames: ResMut<FramesShown>) {
    frames.0 += 1;
}

fn apply_launch_options(
    options: Res<LaunchOptions>,
    mut blend: ResMut<PaletteBlend>,
    mut requests: MessageWriter<RequestMonsterPhase>,
    mut cameras: Query<&mut FreeCamera>,
) {
    blend.locked = options.blend;
    if let Some(phase) = options.phase {
        requests.write(RequestMonsterPhase {
            phase,
            forced: true,
        });
    }
    for mut camera in &mut cameras {
        camera.walk_speed = 5.0;
        camera.run_speed = 30.0;
    }
}

/// F1 : phase suivante du monstre. F2 : palette forcée. F12 : capture.
fn shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    phase: Res<MonsterPhase>,
    frames: Res<FramesShown>,
    mut blend: ResMut<PaletteBlend>,
    mut requests: MessageWriter<RequestMonsterPhase>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::F1) {
        info!("phase demandée : {:?}", phase.next());
        requests.write(RequestMonsterPhase {
            phase: phase.next(),
            forced: false,
        });
    }
    if keys.just_pressed(KeyCode::F2) {
        blend.locked = match blend.locked {
            None => Some(1.0),
            Some(value) if value > 0.5 => Some(0.0),
            Some(_) => None,
        };
        info!("palette forcée : {:?}", blend.locked);
    }
    if keys.just_pressed(KeyCode::F12) {
        let path = PathBuf::from(format!("screenshots/capture-{}.png", frames.0));
        platform::capture_window(&mut commands, path, |_| {});
    }
}

fn cycle_phases(
    options: Res<LaunchOptions>,
    phase: Res<MonsterPhase>,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut requests: MessageWriter<RequestMonsterPhase>,
) {
    let Some(period) = options.cycle else {
        return;
    };
    *elapsed += time.delta_secs();
    if *elapsed >= period {
        *elapsed = 0.0;
        info!("phase demandée : {:?}", phase.next());
        requests.write(RequestMonsterPhase {
            phase: phase.next(),
            forced: false,
        });
    }
}

fn automatic_capture(
    options: Res<LaunchOptions>,
    frames: Res<FramesShown>,
    mut commands: Commands,
) {
    let (Some(path), Some(elapsed)) = (&options.screenshot, frames.0.checked_sub(WARMUP_FRAMES))
    else {
        return;
    };
    let (count, spacing) = options.frames.unwrap_or((1, 1));
    let spacing = spacing.max(1);
    let index = elapsed / spacing;
    if elapsed % spacing != 0 || index >= count {
        return;
    }
    let path = if count > 1 {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        path.with_file_name(format!("{name}-{index:02}.png"))
    } else {
        path.clone()
    };
    let last = index + 1 == count;
    platform::capture_window(&mut commands, path, move |commands| {
        if last {
            commands.write_message(AppExit::Success);
        }
    });
}

fn benchmark(
    options: Res<LaunchOptions>,
    frames: Res<FramesShown>,
    time: Res<Time<Real>>,
    diagnostics: Res<DiagnosticsStore>,
    mut samples: Local<Vec<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(count) = options.bench else {
        return;
    };
    if frames.0 <= WARMUP_FRAMES {
        return;
    }
    samples.push(time.delta_secs() * 1000.0);
    if samples.len() as u32 == count {
        samples.sort_by(f32::total_cmp);
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        let median = samples[samples.len() / 2];
        let p99 = samples[samples.len() * 99 / 100];
        info!("{count} images : moyenne {mean:.2} ms, 99e centile {p99:.2} ms");
        let late = samples.iter().filter(|&&ms| ms > 1.5 * median).count();
        info!("médiane {median:.2} ms, images en retard {late}");
        // Le temps par image dépend aussi du compositeur : seul le temps GPU juge le rendu.
        let mut passes: Vec<(&str, f64)> = diagnostics
            .iter()
            .filter(|entry| entry.path().as_str().ends_with("elapsed_gpu"))
            .filter_map(|entry| Some((entry.path().as_str(), entry.average()?)))
            .collect();
        passes.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, milliseconds) in passes {
            info!("{milliseconds:7.3} ms  {name}");
        }
        exit.write(AppExit::Success);
    }
}
