//! Périphériques vers `PlayerIntent`. Seul endroit où une touche devient une intention.

use std::f32::consts::FRAC_PI_2;

use bevy::{
    platform::collections::HashMap,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use game_core::{
    AppState,
    avian3d::prelude::*,
    data::RonAssetPlugin,
    enemies::Targets,
    player::{PlayerId, PlayerIntent, PlayerTuning},
};
use leafwing_input_manager::{plugin::InputManagerSystem, prelude::*};
use serde::Deserialize;
use touch::{TouchLayout, TouchMode, TouchPad};

use crate::{
    camera::{CameraTuning, ShoulderCamera},
    settings::Settings,
    ui::Overlay,
};

pub mod touch;

pub struct ClientInputPlugin;

impl Plugin for ClientInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            RonAssetPlugin::<Bindings>::new("bindings.ron"),
            InputManagerPlugin::<Action>::default(),
            touch::TouchPlugin,
        ))
        .add_systems(
            PreUpdate,
            (bind_local_player, look, write_intent)
                .chain()
                .after(InputManagerSystem::ManualControl)
                .run_if(in_state(AppState::InGame))
                .run_if(resource_exists::<Bindings>)
                .run_if(resource_exists::<PlayerTuning>),
        )
        .init_resource::<PointerOwner>()
        .add_systems(
            Update,
            hold_cursor
                .run_if(in_state(AppState::InGame))
                .run_if(resource_equals(PointerOwner::Player)),
        )
        .add_systems(OnExit(AppState::InGame), release_cursor);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(
            Update,
            follow_browser
                .before(hold_cursor)
                .run_if(in_state(AppState::InGame)),
        );
    }
}

#[derive(Actionlike, PartialEq, Eq, Clone, Copy, Hash, Debug, Reflect, Deserialize)]
pub enum Action {
    #[actionlike(DualAxis)]
    Move,
    /// Déplacement de la souris, en pixels.
    #[actionlike(DualAxis)]
    LookMouse,
    /// Inclinaison du stick, entre -1 et 1.
    #[actionlike(DualAxis)]
    LookStick,
    Aim,
    Fire,
    Reload,
    Sprint,
    Dodge,
    Interact,
    Heal,
    Lamp,
    NextWeapon,
    PreviousWeapon,
    Inventory,
    Pause,
}

/// Touches et sensibilités, chargées depuis `assets/data/default.bindings.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct Bindings {
    move_keys: MoveKeys,
    buttons: HashMap<Action, Triggers>,
    mouse_sensitivity: f32,
    stick_speed: Vec2,
    stick_curve: f32,
    aim_sensitivity: f32,
    stick_dead_zone: f32,
    pub touch: TouchLayout,
}

#[derive(Clone, Debug, Deserialize)]
struct MoveKeys {
    up: KeyCode,
    down: KeyCode,
    left: KeyCode,
    right: KeyCode,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Triggers {
    keys: Vec<KeyCode>,
    mouse: Vec<MouseButton>,
    pad: Vec<GamepadButton>,
    wheel: Option<Wheel>,
}

/// Un cran de molette.
#[derive(Clone, Copy, Debug, Deserialize)]
enum Wheel {
    Up,
    Down,
}

impl Bindings {
    fn input_map(&self) -> InputMap<Action> {
        let keys = &self.move_keys;
        let dead_zone = self.stick_dead_zone;
        let mut map = InputMap::default();
        map.insert_dual_axis(
            Action::Move,
            VirtualDPad::new(keys.up, keys.down, keys.left, keys.right),
        )
        .insert_dual_axis(
            Action::Move,
            GamepadStick::LEFT.with_circle_deadzone(dead_zone),
        )
        .insert_dual_axis(
            Action::LookStick,
            GamepadStick::RIGHT.with_circle_deadzone(dead_zone),
        )
        .insert_dual_axis(Action::LookMouse, MouseMove::default());
        for (action, triggers) in &self.buttons {
            for key in &triggers.keys {
                map.insert(*action, *key);
            }
            for button in &triggers.mouse {
                map.insert(*action, *button);
            }
            for button in &triggers.pad {
                map.insert(*action, *button);
            }
            if let Some(wheel) = triggers.wheel {
                let step = match wheel {
                    Wheel::Up => MouseScrollDirection::UP,
                    Wheel::Down => MouseScrollDirection::DOWN,
                };
                map.insert(*action, step);
            }
        }
        map
    }
}

/// Joueur piloté par cette machine.
#[derive(Component, Default)]
pub struct LocalPlayer;

fn bind_local_player(
    mut commands: Commands,
    bindings: Res<Bindings>,
    players: Query<Entity, (With<LocalPlayer>, Without<InputMap<Action>>)>,
) {
    for player in &players {
        commands.entity(player).insert(bindings.input_map());
    }
}

/// Les outils de développement laissent la souris à l'utilisateur et jouent à sa place.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerOwner {
    #[default]
    Player,
    Script,
}

/// Vrai si la souris appartient au jeu. La manette, elle, fonctionne toujours.
fn captured(cursor: &CursorOptions) -> bool {
    cursor.grab_mode != CursorGrabMode::None
}

fn look(
    time: Res<Time>,
    bindings: Res<Bindings>,
    overlay: Res<Overlay>,
    settings: Res<Settings>,
    fingers: Res<TouchPad>,
    tuning: Option<Res<CameraTuning>>,
    window: Query<&CursorOptions, With<PrimaryWindow>>,
    players: Query<(&PlayerId, &ActionState<Action>), With<LocalPlayer>>,
    mut cameras: Query<&mut ShoulderCamera>,
) {
    let Some(tuning) = tuning.filter(|_| !overlay.is_open()) else {
        return;
    };
    let mouse_active = window.iter().any(captured);
    for (id, actions) in &players {
        for mut camera in cameras.iter_mut().filter(|camera| camera.target == *id) {
            let stick = actions.clamped_axis_pair(&Action::LookStick);
            let stick = stick * stick.length().powf(bindings.stick_curve - 1.0);
            let mut turn = stick
                * bindings.stick_speed
                * settings.look(settings.stick_sensitivity)
                * time.delta_secs();
            if mouse_active {
                let mouse = actions.axis_pair(&Action::LookMouse);
                turn += Vec2::new(mouse.x, -mouse.y)
                    * bindings.mouse_sensitivity
                    * settings.look(settings.mouse_sensitivity);
            }
            turn *= 1f32.lerp(bindings.aim_sensitivity, camera.aim_blend);
            turn += fingers.look
                * Vec2::new(1.0, -1.0)
                * bindings.touch.look_sensitivity
                * settings.look(settings.touch_sensitivity)
                * 1f32.lerp(bindings.touch.aim_sensitivity, camera.aim_blend);
            camera.turn(turn, &tuning);
        }
    }
}

fn write_intent(
    tuning: Res<PlayerTuning>,
    targets: Targets,
    owner: Res<PointerOwner>,
    overlay: Res<Overlay>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Query<&CursorOptions, With<PrimaryWindow>>,
    cameras: Query<(&ShoulderCamera, &Transform)>,
    mut players: Query<
        (
            Entity,
            &PlayerId,
            &ActionState<Action>,
            &Position,
            &mut PlayerIntent,
        ),
        With<LocalPlayer>,
    >,
) {
    // Le clic qui recapture la souris ne doit pas tirer.
    let stray_click = *owner == PointerOwner::Player
        && !window.iter().any(captured)
        && mouse.get_just_pressed().next().is_some();
    for (entity, id, actions, position, mut intent) in &mut players {
        let Some((camera, view)) = cameras.iter().find(|(camera, _)| camera.target == *id) else {
            continue;
        };
        if overlay.is_open() {
            // En coop le monde continue : elle reste sur place pendant qu'on fouille son sac.
            let aim_direction = intent.aim_direction;
            *intent = PlayerIntent {
                aim_direction,
                ..default()
            };
            continue;
        }
        let stick = actions.clamped_axis_pair(&Action::Move);
        let heading = Quat::from_rotation_y(camera.yaw);
        let movement = heading * Vec3::new(stick.x, 0.0, -stick.y);
        intent.movement = movement.xz().clamp_length_max(1.0);
        intent.aiming = actions.pressed(&Action::Aim);
        intent.sprinting = actions.pressed(&Action::Sprint);
        // Une pression brève doit survivre jusqu'au prochain pas de simulation, qui l'efface.
        intent.fire |= actions.just_pressed(&Action::Fire) && !stray_click;
        intent.reload |= actions.just_pressed(&Action::Reload);
        intent.dodge |= actions.just_pressed(&Action::Dodge);
        intent.interact |= actions.just_pressed(&Action::Interact);
        intent.heal |= actions.just_pressed(&Action::Heal);
        intent.toggle_lamp |= actions.just_pressed(&Action::Lamp);
        intent.next_weapon |= actions.just_pressed(&Action::NextWeapon);
        intent.previous_weapon |= actions.just_pressed(&Action::PreviousWeapon);

        let eye = tuning.body.eye(position.0);
        let sight = Ray3d::new(view.translation, camera.direction());
        intent.aim_direction = aim_from(eye, sight, entity, &targets);
    }
}

/// La caméra est décalée sur l'épaule : on vise ce que montre le centre de l'écran, vu de l'œil.
fn aim_from(eye: Vec3, sight: Ray3d, shooter: Entity, targets: &Targets) -> Vec3 {
    const FAR: f32 = 100.0;
    // Ignorer ce qui se trouve entre la caméra et Inès.
    let skip = (eye - sight.origin).dot(*sight.direction).max(0.0);
    let start = sight.origin + sight.direction * skip;
    let reach = targets
        .trace(start, sight.direction, FAR, shooter)
        .map_or(FAR, |hit| hit.distance);
    let offset = start + sight.direction * reach - eye;
    // Un obstacle collé au visage donnerait une direction absurde.
    if offset.length() < 0.6 || offset.angle_between(*sight.direction) > FRAC_PI_2 * 0.5 {
        return *sight.direction;
    }
    offset.normalize()
}

/// La souris appartient au jeu, sauf dans un menu, au doigt ou si la fenêtre perd le focus.
fn hold_cursor(
    overlay: Res<Overlay>,
    touch: Res<TouchMode>,
    mouse: Res<ButtonInput<MouseButton>>,
    cameras: Query<(), With<ShoulderCamera>>,
    mut started: Local<bool>,
    mut window: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    if cameras.is_empty() {
        *started = false;
        return;
    }
    for (window, mut cursor) in &mut window {
        if captured(&cursor) {
            if overlay.is_open() || touch.0 || !window.focused {
                set_capture(&mut cursor, false);
            }
        } else if overlay.is_open() {
            // Refermer le menu rend aussitôt la souris au jeu.
            *started = false;
        } else if touch.0 {
            // Certains navigateurs mobiles n'ont pas de souris à capturer : ne rien leur demander.
        } else if window.focused && (!*started || mouse.just_pressed(MouseButton::Left)) {
            *started = true;
            set_capture(&mut cursor, true);
        }
    }
}

/// Échap rend la souris au navigateur sans prévenir le jeu : on ouvre alors la pause.
#[cfg(target_arch = "wasm32")]
fn follow_browser(
    time: Res<Time<Real>>,
    mut overlay: ResMut<Overlay>,
    mut seen: Local<bool>,
    mut waiting: Local<f32>,
    mut window: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    /// Secondes laissées au navigateur pour accorder la capture.
    const PATIENCE: f32 = 1.0;
    for mut cursor in &mut window {
        if !captured(&cursor) {
            (*seen, *waiting) = (false, 0.0);
        } else if crate::platform::is_pointer_locked() {
            *seen = true;
        } else {
            *waiting += time.delta_secs();
            if *seen && !overlay.is_open() {
                *overlay = Overlay::Pause;
            }
            // Refusée, par exemple juste après Échap : le prochain clic la redemandera.
            if *seen || *waiting > PATIENCE {
                set_capture(&mut cursor, false);
            }
        }
    }
}

fn release_cursor(mut window: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    for mut cursor in &mut window {
        set_capture(&mut cursor, false);
    }
}

fn set_capture(cursor: &mut CursorOptions, held: bool) {
    cursor.visible = !held;
    cursor.grab_mode = if held {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_bindings_cover_every_button() {
        let bindings: Bindings =
            ron::from_str(include_str!("../../../../assets/data/default.bindings.ron")).unwrap();
        for action in [
            Action::Aim,
            Action::Fire,
            Action::Reload,
            Action::Sprint,
            Action::Dodge,
            Action::Interact,
            Action::Heal,
            Action::Lamp,
            Action::NextWeapon,
            Action::PreviousWeapon,
            Action::Inventory,
            Action::Pause,
        ] {
            let triggers = &bindings.buttons[&action];
            assert!(
                !triggers.keys.is_empty() || !triggers.mouse.is_empty() || triggers.wheel.is_some(),
                "{action:?} au clavier"
            );
            assert!(!triggers.pad.is_empty(), "{action:?} à la manette");
        }
        bindings.input_map();
    }
}
