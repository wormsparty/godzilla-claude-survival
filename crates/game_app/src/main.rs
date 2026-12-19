//! Point d'entrée : lit les options de lancement et assemble les plugins.

use std::{path::PathBuf, process::ExitCode, str::FromStr};

use bevy::{
    app::TaskPoolOptions,
    prelude::*,
    render::{
        RenderPlugin,
        settings::{WgpuFeatures, WgpuSettings},
    },
};
use game_client::{GameClientPlugin, dev::LaunchOptions, settings::Settings};
use game_core::{GameCorePlugin, monster::MonsterPhase};

const USAGE: &str = "\
Options :
  --scene <hospital|street|avenue|test|style>  ouvre directement une scène
  --seed <n>                 graine de la simulation
  --threads <n>              nombre maximal de fils d'exécution
  --screenshot <fichier>     enregistre une capture puis quitte
  --bench <images>           mesure le temps par image puis quitte
  --settings <default|player>  avec player, mesure et captures suivent les options du joueur
  --phase <omen|arrival|rampage|retreat>
  --skip <secondes>          avance l'horloge du directeur
  --cycle <secondes>         passe à la phase suivante du monstre à cet intervalle
  --blend <0..1>             fige le mélange de palettes
  --camera-offset <x,y,z>    décale la caméra de la scène
  --frames <n,écart>         plusieurs captures, espacées de ce nombre d'images
  --act <a,b,...>            tient des actions : forward back left right aim fire reload sprint dodge
                             interact heal lamp swap inventory pause turn nod ; confirm valide les menus
  --look <droite,haut>       oriente la caméra d'épaule, en degrés
  --spawn <x,z>              place le joueur
  --size <largeur,hauteur>   fenêtre de cette taille, par exemple 3440,1440";

/// Au-delà, les fils passent leur temps à se réveiller pour des tâches minuscules, souvent sur
/// des cœurs lents : sur un i7-14700F, l'hôpital prend 24 ms par image avec 28 fils et 7 ms avec 6.
const MAX_THREADS: usize = 6;

struct Arguments {
    seed: u64,
    threads: usize,
    /// Suivre les options enregistrées même pour un essai automatique.
    player_settings: bool,
    launch: LaunchOptions,
}

fn main() -> ExitCode {
    let arguments = match parse(std::env::args().skip(1)) {
        Ok(arguments) => arguments,
        Err(message) => {
            eprintln!("{message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let launch = &arguments.launch;
    let scripted = launch.size.is_some()
        || launch.screenshot.is_some()
        || launch.bench.is_some()
        || !launch.act.is_empty();
    let settings = if scripted && !arguments.player_settings {
        Settings::for_script(launch.bench.is_none())
    } else {
        Settings::load()
    };
    let exit = App::new()
        .add_plugins(
            DefaultPlugins
                .set(TaskPoolPlugin {
                    task_pool_options: TaskPoolOptions {
                        max_total_threads: arguments.threads,
                        ..default()
                    },
                })
                .set(RenderPlugin {
                    // Sans cette capacité, Bevy trie les objets visibles sur le processeur. Pour
                    // quelques centaines d'objets et une douzaine de vues d'ombre, c'est deux fois
                    // plus rapide que de préparer chaque vue sur le GPU.
                    render_creation: WgpuSettings {
                        disabled_features: Some(WgpuFeatures::INDIRECT_FIRST_INSTANCE),
                        ..default()
                    }
                    .into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Ressac".into(),
                        resolution: arguments.launch.size.unwrap_or((1920, 1080)).into(),
                        // Sur le web, le jeu remplit la page. Sans effet ailleurs.
                        fit_canvas_to_parent: true,
                        mode: settings.window_mode(),
                        present_mode: settings.present_mode(),
                        desired_maximum_frame_latency: settings.frame_latency(),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .insert_resource(settings)
        .insert_resource(arguments.launch)
        .add_plugins((
            GameCorePlugin {
                seed: arguments.seed,
            },
            GameClientPlugin,
        ))
        .run();
    match exit {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(code) => ExitCode::from(code.get()),
    }
}

fn parse(mut input: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut seed = 0;
    let mut threads = MAX_THREADS;
    let mut player_settings = false;
    let mut launch = LaunchOptions::default();
    while let Some(name) = input.next() {
        let value = input
            .next()
            .ok_or_else(|| format!("option inconnue ou sans valeur : {name}"))?;
        match name.as_str() {
            "--scene" => launch.scene = Some(value),
            "--seed" => seed = number(&name, &value)?,
            "--threads" => threads = number::<usize>(&name, &value)?.max(1),
            "--screenshot" => launch.screenshot = Some(PathBuf::from(value)),
            "--bench" => launch.bench = Some(number(&name, &value)?),
            "--settings" => {
                player_settings = match value.as_str() {
                    "player" => true,
                    "default" => false,
                    _ => return Err(format!("options inconnues : {value}")),
                };
            }
            "--blend" => launch.blend = Some(number(&name, &value)?),
            "--cycle" => launch.cycle = Some(number::<f32>(&name, &value)?.max(0.1)),
            "--skip" => launch.skip = number::<f32>(&name, &value)?.max(0.0),
            "--phase" => {
                launch.phase = Some(match value.as_str() {
                    "omen" => MonsterPhase::Omen,
                    "arrival" => MonsterPhase::Arrival,
                    "rampage" => MonsterPhase::Rampage,
                    "retreat" => MonsterPhase::Retreat,
                    _ => return Err(format!("phase inconnue : {value}")),
                });
            }
            "--camera-offset" => {
                let [x, y, z] = numbers(&name, &value)?;
                launch.camera_offset = Vec3::new(x, y, z);
            }
            "--frames" => {
                let [count, spacing] = numbers(&name, &value)?;
                launch.frames = Some((count, spacing));
            }
            "--act" => launch.act = value.split(',').map(str::to_owned).collect(),
            "--look" => {
                let [right, up] = numbers(&name, &value)?;
                launch.look = (right, up);
            }
            "--size" => {
                let [width, height] = numbers::<u32, 2>(&name, &value)?;
                launch.size = Some((width.max(1), height.max(1)));
            }
            "--spawn" => {
                let [x, z] = numbers(&name, &value)?;
                launch.spawn = Vec2::new(x, z);
            }
            _ => return Err(format!("option inconnue : {name}")),
        }
    }
    Ok(Arguments {
        seed,
        threads,
        player_settings,
        launch,
    })
}

fn numbers<T: FromStr, const N: usize>(name: &str, value: &str) -> Result<[T; N], String> {
    value
        .split(',')
        .map(|part| number(name, part))
        .collect::<Result<Vec<T>, _>>()?
        .try_into()
        .map_err(|_| format!("{name} attend {N} nombres séparés par des virgules"))
}

fn number<T: FromStr>(name: &str, value: &str) -> Result<T, String> {
    value
        .trim()
        .parse()
        .map_err(|_| format!("valeur invalide pour {name} : {value}"))
}
