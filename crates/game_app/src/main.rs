//! Point d'entrée : lit les options de lancement et assemble les plugins.

use std::{path::PathBuf, process::ExitCode, str::FromStr};

use bevy::{prelude::*, window::PresentMode};
use game_client::{GameClientPlugin, dev::LaunchOptions};
use game_core::{GameCorePlugin, monster::MonsterPhase};

const USAGE: &str = "\
Options :
  --scene <test|style>       ouvre directement une scène
  --seed <n>                 graine de la simulation
  --screenshot <fichier>     enregistre une capture puis quitte
  --bench <images>           mesure le temps par image puis quitte
  --phase <omen|arrival|rampage|retreat>
  --blend <0..1>             fige le mélange de palettes
  --camera-offset <x,y,z>    décale la caméra de la scène";

struct Arguments {
    seed: u64,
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
    let exit = App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Ressac".into(),
                resolution: (1920, 1080).into(),
                present_mode: if arguments.launch.bench.is_some() {
                    PresentMode::AutoNoVsync
                } else {
                    PresentMode::AutoVsync
                },
                ..default()
            }),
            ..default()
        }))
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
    let mut launch = LaunchOptions::default();
    while let Some(name) = input.next() {
        let value = input
            .next()
            .ok_or_else(|| format!("option inconnue ou sans valeur : {name}"))?;
        match name.as_str() {
            "--scene" => launch.scene = Some(value),
            "--seed" => seed = number(&name, &value)?,
            "--screenshot" => launch.screenshot = Some(PathBuf::from(value)),
            "--bench" => launch.bench = Some(number(&name, &value)?),
            "--blend" => launch.blend = Some(number(&name, &value)?),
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
                let axes = value
                    .split(',')
                    .map(|axis| number(&name, axis))
                    .collect::<Result<Vec<f32>, _>>()?;
                let [x, y, z] = axes[..] else {
                    return Err(format!("{name} attend x,y,z"));
                };
                launch.camera_offset = Vec3::new(x, y, z);
            }
            _ => return Err(format!("option inconnue : {name}")),
        }
    }
    Ok(Arguments { seed, launch })
}

fn number<T: FromStr>(name: &str, value: &str) -> Result<T, String> {
    value
        .trim()
        .parse()
        .map_err(|_| format!("valeur invalide pour {name} : {value}"))
}
