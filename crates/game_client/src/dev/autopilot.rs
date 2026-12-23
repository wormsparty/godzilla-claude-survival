//! Pilote automatique : tient des actions à la place du joueur, pour vérifier sans clavier.
//!
//! Il agit sur `ActionState`, donc tout le chemin entrées, intention, simulation, rendu est testé.

use bevy::{input::InputSystems, prelude::*};
use game_core::AppState;
use leafwing_input_manager::{plugin::InputManagerSystem, prelude::ActionState};

use super::{FramesShown, LaunchOptions, WARMUP_FRAMES};
use crate::input::{Action, LocalPlayer, PointerOwner, touch::TouchMode};

/// Les actions ponctuelles sont répétées à cet intervalle, en images.
const TAP_INTERVAL: u32 = 30;
/// Les déplacements commencent peu avant la première capture, pour ne pas finir dans un mur.
const LEAD: u32 = 30;

/// Radians par image : un aller-retour du regard en quatre secondes environ à 60 images/s.
const NOD_RATE: f32 = 0.026;

pub struct AutopilotPlugin;

impl Plugin for AutopilotPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            confirm_menus
                .after(InputSystems)
                .run_if(not(in_state(AppState::InGame))),
        )
        .add_systems(Startup, prepare)
        .add_systems(
            PreUpdate,
            hold_actions
                .in_set(InputManagerSystem::ManualControl)
                .run_if(in_state(AppState::InGame)),
        );
    }
}

/// Valide le premier choix de chaque menu, hors du jeu.
const CONFIRM: &str = "confirm";

/// Affiche les commandes tactiles, comme après un premier contact.
const TOUCH: &str = "touch";

fn confirm_menus(
    options: Res<LaunchOptions>,
    mut frames: Local<u32>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if !options.act.iter().any(|name| name == CONFIRM) {
        return;
    }
    *frames += 1;
    if frames.is_multiple_of(90) {
        keys.press(KeyCode::Enter);
    } else {
        keys.release(KeyCode::Enter);
    }
}

enum Held {
    Direction(Vec2),
    /// Stick de caméra tenu à fond vers la droite.
    Turn,
    /// Regard qui monte et descend autour de l'horizon.
    Nod,
    Hold(Action),
    Tap(Action),
    /// Une seule pression, peu avant la première capture.
    Once(Action),
}

fn parse(name: &str) -> Option<Held> {
    Some(match name {
        "forward" => Held::Direction(Vec2::Y),
        "back" => Held::Direction(Vec2::NEG_Y),
        "left" => Held::Direction(Vec2::NEG_X),
        "right" => Held::Direction(Vec2::X),
        "turn" => Held::Turn,
        "nod" => Held::Nod,
        "aim" => Held::Hold(Action::Aim),
        "sprint" => Held::Hold(Action::Sprint),
        "fire" => Held::Tap(Action::Fire),
        "reload" => Held::Tap(Action::Reload),
        "dodge" => Held::Tap(Action::Dodge),
        "interact" => Held::Once(Action::Interact),
        "heal" => Held::Once(Action::Heal),
        "lamp" => Held::Once(Action::Lamp),
        "swap" => Held::Once(Action::NextWeapon),
        "swaps" => Held::Tap(Action::NextWeapon),
        "inventory" => Held::Once(Action::Inventory),
        "pause" => Held::Once(Action::Pause),
        _ => return None,
    })
}

fn prepare(
    options: Res<LaunchOptions>,
    mut owner: ResMut<PointerOwner>,
    mut touch: ResMut<TouchMode>,
) {
    touch.0 |= options.act.iter().any(|name| name == TOUCH);
    if options.screenshot.is_some() || options.bench.is_some() || !options.act.is_empty() {
        *owner = PointerOwner::Script;
    }
    for name in options
        .act
        .iter()
        .filter(|name| *name != CONFIRM && *name != TOUCH && parse(name).is_none())
    {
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
        let mut look = Vec2::ZERO;
        for held in options.act.iter().filter_map(|name| parse(name)) {
            match held {
                Held::Hold(action) => actions.press(&action),
                _ if frames.0 + LEAD < WARMUP_FRAMES => {}
                Held::Direction(direction) => movement += direction,
                Held::Turn => look.x = 1.0,
                Held::Nod => look.y = (frames.0 as f32 * NOD_RATE).cos(),
                Held::Tap(action) if frames.0.is_multiple_of(TAP_INTERVAL) => {
                    actions.press(&action);
                }
                Held::Once(action) if frames.0 + LEAD == WARMUP_FRAMES => actions.press(&action),
                Held::Tap(_) | Held::Once(_) => {}
            }
        }
        if look != Vec2::ZERO {
            actions.set_axis_pair(&Action::LookStick, look);
        }
        if movement != Vec2::ZERO {
            actions.set_axis_pair(&Action::Move, movement);
        }
    }
}
