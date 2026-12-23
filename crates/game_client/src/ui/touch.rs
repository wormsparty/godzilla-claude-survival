//! Dessin des commandes tactiles. Les places et les doigts viennent de `input::touch`.

use bevy::{prelude::*, window::PrimaryWindow};
use game_core::AppState;

use super::{INK, LIGHT, Localized, Overlay, menu::text};
use crate::input::{
    Action, Bindings,
    touch::{TouchMode, TouchPad},
};

/// Rayon du bouton du stick, en part de celui du cercle.
const KNOB: f32 = 0.45;
/// Taille des textes, en unités tactiles.
const LABEL: f32 = 16.0;

pub struct TouchUiPlugin;

impl Plugin for TouchUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (spawn, draw_buttons, draw_stick)
                .chain()
                .run_if(in_state(AppState::InGame))
                .run_if(resource_exists::<Bindings>),
        );
    }
}

#[derive(Component)]
struct Button(Action);

#[derive(Component)]
enum Stick {
    Ring,
    Knob,
}

fn label(action: Action) -> Option<&'static str> {
    Some(match action {
        Action::Aim => "touch.aim",
        Action::Fire => "touch.fire",
        Action::Reload => "touch.reload",
        Action::Dodge => "touch.dodge",
        Action::Interact => "touch.use",
        Action::Heal => "touch.heal",
        Action::Lamp => "touch.lamp",
        Action::NextWeapon => "touch.swap",
        Action::Inventory => "touch.items",
        Action::Pause => "touch.pause",
        _ => return None,
    })
}

fn disc(center: Vec2, radius: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(center.x - radius),
        top: px(center.y - radius),
        width: px(radius * 2.0),
        height: px(radius * 2.0),
        border: UiRect::all(px(2)),
        border_radius: BorderRadius::MAX,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}

fn spawn(
    mut commands: Commands,
    mode: Res<TouchMode>,
    bindings: Res<Bindings>,
    sticks: Query<(), With<Stick>>,
) {
    if !mode.0 || !sticks.is_empty() {
        return;
    }
    let shape = || {
        (
            Node::default(),
            BackgroundColor::default(),
            BorderColor::default(),
            Visibility::Hidden,
            DespawnOnExit(AppState::InGame),
        )
    };
    commands.spawn((Stick::Ring, shape()));
    commands.spawn((Stick::Knob, shape()));
    for action in bindings.touch.buttons.keys() {
        let Some(key) = label(*action) else {
            continue;
        };
        commands
            .spawn((Button(*action), shape()))
            .with_child((Localized(key), text(LABEL)));
    }
}

fn draw_buttons(
    mode: Res<TouchMode>,
    pad: Res<TouchPad>,
    overlay: Res<Overlay>,
    bindings: Res<Bindings>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut buttons: Query<(
        &Button,
        &Children,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &mut Visibility,
    )>,
    mut labels: Query<(&mut TextColor, &mut TextFont)>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let unit = bindings.touch.unit(window.size());
    let screen = window.size() / unit;
    // Unités tactiles vers unités d'interface.
    let size = unit / scale.0;
    for (button, children, mut node, mut fill, mut border, mut visibility) in &mut buttons {
        let shown = mode.0 && !overlay.is_open() && pad.offers(button.0);
        visibility.set_if_neq(super::shown(shown));
        let Some(place) = bindings.touch.buttons.get(&button.0).filter(|_| shown) else {
            continue;
        };
        node.set_if_neq(disc(place.center(screen) * size, place.radius * size));
        let lit = pad.is_lit(button.0);
        // Un aplat plein quand il est enfoncé : la couleur n'est pas le seul signe, le texte s'inverse.
        let (back, front) = if lit { (LIGHT, INK) } else { (INK, LIGHT) };
        fill.set_if_neq(BackgroundColor(back.with_alpha(if lit {
            0.85
        } else {
            0.45
        })));
        border.set_if_neq(BorderColor::all(LIGHT.with_alpha(0.7)));
        for child in children {
            if let Ok((mut color, mut font)) = labels.get_mut(*child) {
                color.set_if_neq(TextColor(front));
                let wanted = FontSize::Px(LABEL * size);
                if font.font_size != wanted {
                    font.font_size = wanted;
                }
            }
        }
    }
}

fn draw_stick(
    mode: Res<TouchMode>,
    pad: Res<TouchPad>,
    overlay: Res<Overlay>,
    bindings: Res<Bindings>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut parts: Query<(
        &Stick,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &mut Visibility,
    )>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let layout = &bindings.touch;
    let unit = layout.unit(window.size());
    let size = unit / scale.0;
    let home = layout.stick_home(window.size() / unit);
    let held = pad.stick();
    let (center, point) = held.unwrap_or((home, home));
    let offset = (point - center).clamp_length_max(layout.stick_radius * layout.sprint_reach);
    let sprinting = offset.length() >= layout.stick_radius * layout.sprint_reach * 0.999;
    // Au repos, il ne fait que rappeler sa place.
    let strength = if held.is_some() { 0.7 } else { 0.3 };
    for (part, mut node, mut fill, mut border, mut visibility) in &mut parts {
        visibility.set_if_neq(super::shown(mode.0 && !overlay.is_open()));
        let (place, back) = match part {
            Stick::Ring => (
                disc(center * size, layout.stick_radius * size),
                INK.with_alpha(strength * 0.5),
            ),
            Stick::Knob => (
                disc((center + offset) * size, layout.stick_radius * KNOB * size),
                LIGHT.with_alpha(if sprinting { 0.9 } else { strength * 0.6 }),
            ),
        };
        node.set_if_neq(place);
        fill.set_if_neq(BackgroundColor(back));
        border.set_if_neq(BorderColor::all(LIGHT.with_alpha(strength)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_button_has_a_label() {
        let bindings: Bindings =
            ron::from_str(include_str!("../../../../assets/data/default.bindings.ron")).unwrap();
        for action in bindings.touch.buttons.keys() {
            assert!(label(*action).is_some(), "{action:?} sans texte");
        }
    }
}
