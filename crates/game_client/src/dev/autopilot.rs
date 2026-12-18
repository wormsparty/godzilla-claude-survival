//! Pilote automatique : tient des actions à la place du joueur, pour vérifier sans clavier.
//!
//! Il agit sur `ActionState`, donc tout le chemin entrées, intention, simulation, rendu est testé.

use bevy::prelude::*;
use game_core::AppState;
use leafwing_input_manager::{plugin::InputManagerSystem, prelude::ActionState};

use super::{FramesShown, LaunchOptions, WARMUP_FRAMES};
use crate::input::{Action, LocalPlayer, PointerOwner};

/// Les actions ponctuelles sont répétées à cet intervalle, en images.
const TAP_INTERVAL: u32 = 30;
/// Les déplacements commencent peu avant la première capture, pour ne pas finir dans un mur.
const LEAD: u32 = 30;

pub struct AutopilotPlugin;

impl Plugin for AutopilotPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare).add_systems(
            PreUpdate,
            hold_actions
                .in_set(InputManagerSystem::ManualControl)
                .run_if(in_state(AppState::InGame)),
        );
    }
}

enum Held {
    Direction(Vec2),
    Hold(Action),
    Tap(Action),
}

fn parse(name: &str) -> Option<Held> {
    Some(match name {
        "forward" => Held::Direction(Vec2::Y),
        "back" => Held::Direction(Vec2::NEG_Y),
        "left" => Held::Direction(Vec2::NEG_X),
        "right" => Held::Direction(Vec2::X),
        "aim" => Held::Hold(Action::Aim),
        "sprint" => Held::Hold(Action::Sprint),
        "fire" => Held::Tap(Action::Fire),
        "reload" => Held::Tap(Action::Reload),
        "dodge" => Held::Tap(Action::Dodge),
        _ => return None,
    })
}

fn prepare(options: Res<LaunchOptions>, mut owner: ResMut<PointerOwner>) {
    if options.screenshot.is_some() || options.bench.is_some() || !options.act.is_empty() {
        *owner = PointerOwner::Script;
    }
    for name in options.act.iter().filter(|name| parse(name).is_none()) {
        error!("action inconnue : {name}");
    }
}

fn hold_actions(
    options: Res<LaunchOptions>,
    frames: Res<FramesShown>,
    mut players: Query<&mut ActionState<Action>, With<LocalPlayer>>,
) {
    if options.act.is_empty() {
        return;
    }
    for mut actions in &mut players {
        let mut movement = Vec2::ZERO;
        for held in options.act.iter().filter_map(|name| parse(name)) {
            match held {
                Held::Hold(action) => actions.press(&action),
                _ if frames.0 + LEAD < WARMUP_FRAMES => {}
                Held::Direction(direction) => movement += direction,
                Held::Tap(action) if frames.0.is_multiple_of(TAP_INTERVAL) => {
                    actions.press(&action);
                }
                Held::Tap(_) => {}
            }
        }
        if movement != Vec2::ZERO {
            actions.set_axis_pair(&Action::Move, movement);
        }
    }
}
