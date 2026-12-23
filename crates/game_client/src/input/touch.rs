//! Commandes au doigt : stick flottant à gauche, regard à droite, boutons par-dessus.
//!
//! Les doigts deviennent des `Action`, comme le clavier et la manette. `ui::touch` dessine le reste.
//! Les distances sont en unités tactiles, propres à ces commandes : `TouchLayout::unit`.

use bevy::{
    input::{InputSystems, touch::Touch},
    platform::collections::HashMap,
    prelude::*,
    window::PrimaryWindow,
};
use game_core::{
    AppState,
    combat::{Health, Weapon, WeaponCatalog},
    interaction::Focus,
    inventory::{Inventory, ItemCatalog},
};
use leafwing_input_manager::{plugin::InputManagerSystem, prelude::ActionState};
use serde::Deserialize;

use super::{Action, Bindings, LocalPlayer};
use crate::{platform, ui::Overlay};

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TouchMode(platform::is_handheld()))
            .init_resource::<TouchPad>()
            .add_systems(PreUpdate, follow_device.after(InputSystems))
            .add_systems(
                PreUpdate,
                (offer_buttons, read_fingers)
                    .chain()
                    .after(follow_device)
                    .in_set(InputManagerSystem::ManualControl)
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<Bindings>),
            )
            .add_systems(OnExit(AppState::InGame), |mut pad: ResMut<TouchPad>| {
                *pad = TouchPad::default();
            });
    }
}

/// Vrai si le joueur se sert de l'écran tactile : le dernier appareil touché l'emporte.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TouchMode(pub bool);

fn follow_device(
    touches: Res<Touches>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut mode: ResMut<TouchMode>,
) {
    if touches.any_just_pressed() {
        mode.set_if_neq(TouchMode(true));
    } else if keys.get_just_pressed().next().is_some()
        || mouse.get_just_pressed().next().is_some()
        || pads
            .iter()
            .any(|pad| pad.get_just_pressed().next().is_some())
    {
        mode.set_if_neq(TouchMode(false));
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct TouchLayout {
    /// Taille de l'écran en unités tactiles : la hauteur visée, et la largeur à garder au moins.
    pub height: f32,
    pub width: f32,
    /// Points d'écran par unité, au plus.
    pub largest_unit: f32,
    pub stick_radius: f32,
    /// Centre du stick au repos, depuis le coin en bas à gauche.
    pub stick_rest: Vec2,
    /// Part de la largeur de l'écran, à gauche, où le stick apparaît sous le doigt.
    pub stick_zone: f32,
    /// Part du rayon sans effet.
    pub stick_dead_zone: f32,
    /// Sprint quand le doigt dépasse ce nombre de rayons.
    pub sprint_reach: f32,
    /// Degrés par point d'écran, doigt lent.
    pub look_sensitivity: f32,
    /// Réduction de la sensibilité, arme levée.
    pub aim_sensitivity: f32,
    /// Vitesses du doigt, en points par seconde, où l'accélération commence et culmine.
    pub flick_speeds: (f32, f32),
    pub flick_gain: f32,
    /// Le doigt peut toucher un peu à côté : multiplie le rayon des boutons.
    pub reach: f32,
    pub buttons: HashMap<Action, TouchButton>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct TouchButton {
    corner: Corner,
    /// Distance du centre au coin.
    at: Vec2,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
}

impl TouchButton {
    pub fn center(&self, screen: Vec2) -> Vec2 {
        match self.corner {
            Corner::TopLeft => self.at,
            Corner::TopRight => Vec2::new(screen.x - self.at.x, self.at.y),
            Corner::BottomRight => screen - self.at,
        }
    }
}

impl TouchLayout {
    /// Points d'écran par unité tactile. Plus grande que l'échelle des menus : un pouce ne
    /// rétrécit pas avec l'écran.
    pub fn unit(&self, window: Vec2) -> f32 {
        (window / Vec2::new(self.width, self.height))
            .min_element()
            .clamp(0.1, self.largest_unit)
    }

    /// Un geste lent ajuste, un geste vif retourne Inès sans reposer le doigt.
    fn flick(&self, speed: f32) -> f32 {
        let (low, high) = self.flick_speeds;
        1f32.lerp(
            self.flick_gain,
            ((speed - low) / (high - low)).clamp(0.0, 1.0),
        )
    }

    pub fn stick_home(&self, screen: Vec2) -> Vec2 {
        Vec2::new(self.stick_rest.x, screen.y - self.stick_rest.y)
    }

    /// Bouton proposé le plus proche de ce point, s'il est assez près.
    fn button_at(&self, point: Vec2, screen: Vec2, offered: &[Action]) -> Option<Action> {
        offered
            .iter()
            .filter_map(|action| {
                let button = self.buttons.get(action)?;
                let gap = button.center(screen).distance(point) / button.radius;
                (gap <= self.reach).then_some((*action, gap))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(action, _)| action)
    }

    /// Déplacement demandé par un doigt parti de `start`, et s'il demande de courir.
    fn stick(&self, start: Vec2, point: Vec2) -> (Vec2, bool) {
        let offset = (point - start) * Vec2::new(1.0, -1.0) / self.stick_radius;
        let length = offset.length();
        let tilt = (length - self.stick_dead_zone) / (1.0 - self.stick_dead_zone);
        (
            offset.normalize_or_zero() * tilt.clamp(0.0, 1.0),
            length >= self.sprint_reach,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Stick,
    Look,
    Button(Action),
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    role: Role,
    start: Vec2,
    point: Vec2,
}

/// Doigts posés et boutons proposés.
#[derive(Resource, Debug, Default)]
pub struct TouchPad {
    fingers: HashMap<u64, Finger>,
    offered: Vec<Action>,
    /// Viser est une bascule : les deux pouces sont déjà pris.
    aiming: bool,
    /// Rotation du regard pendant cette image, en points d'écran, accélération comprise.
    pub look: Vec2,
    /// Vitesse lissée du doigt qui regarde, en points d'écran par seconde.
    speed: f32,
}

impl TouchPad {
    pub fn offers(&self, action: Action) -> bool {
        self.offered.contains(&action)
    }

    pub fn is_lit(&self, action: Action) -> bool {
        action == Action::Aim && self.aiming
            || self
                .fingers
                .values()
                .any(|finger| finger.role == Role::Button(action))
    }

    /// Départ et position du doigt qui tient le stick.
    pub fn stick(&self) -> Option<(Vec2, Vec2)> {
        self.fingers
            .values()
            .find(|finger| finger.role == Role::Stick)
            .map(|finger| (finger.start, finger.point))
    }

    /// Lève tous les doigts : il faudra les reposer pour agir de nouveau.
    fn let_go(&mut self) {
        self.fingers.clear();
        self.aiming = false;
        self.look = Vec2::ZERO;
        self.speed = 0.0;
    }

    fn press(
        &mut self,
        id: u64,
        point: Vec2,
        screen: Vec2,
        layout: &TouchLayout,
    ) -> Option<Action> {
        let button = layout.button_at(point, screen, &self.offered);
        let role = match button {
            Some(action) => Role::Button(action),
            None if point.x < screen.x * layout.stick_zone && self.stick().is_none() => Role::Stick,
            None => Role::Look,
        };
        let finger = Finger {
            role,
            start: point,
            point,
        };
        self.fingers.insert(id, finger);
        button
    }

    /// Le pouce qui tire ou qui lève l'arme continue de viser.
    fn drag(&mut self, id: u64, point: Vec2) {
        let Some(finger) = self.fingers.get_mut(&id) else {
            return;
        };
        if matches!(
            finger.role,
            Role::Look | Role::Button(Action::Fire | Action::Aim)
        ) {
            self.look += point - finger.point;
        }
        finger.point = point;
    }
}

/// Tirer et interagir se partagent une place : jamais proposés ensemble.
fn suits(action: Action, aiming: bool) -> bool {
    match action {
        Action::Fire => aiming,
        Action::Interact => !aiming,
        _ => true,
    }
}

/// Seuls les boutons utiles sur le moment sont proposés, pour garder l'image dégagée.
fn offer_buttons(
    mut pad: ResMut<TouchPad>,
    items: Option<Res<ItemCatalog>>,
    weapons: Option<Res<WeaponCatalog>>,
    players: Query<(&Focus, &Inventory, &Health, &Weapon), With<LocalPlayer>>,
) {
    pad.offered.clear();
    let (Some((focus, bag, health, weapon)), Some(items), Some(weapons)) =
        (players.iter().next(), items, weapons)
    else {
        return;
    };
    let missing = health.max - health.current;
    let reloadable = weapons.weapons.get(&weapon.kind).is_some_and(|spec| {
        weapon.loaded < spec.magazine && bag.count(spec.ammunition) > 0 && !weapon.is_busy()
    });
    let aiming = pad.aiming;
    pad.offered.extend(
        [
            (Action::Aim, true),
            (Action::Fire, true),
            (Action::Dodge, true),
            (Action::Lamp, true),
            (Action::Inventory, true),
            (Action::Pause, true),
            (Action::Reload, reloadable),
            (Action::Interact, focus.0.is_some()),
            (
                Action::Heal,
                missing > 0.0 && bag.best_heal(missing, &items).is_some(),
            ),
            (
                Action::NextWeapon,
                bag.weapon_after(weapon.kind, 1).is_some(),
            ),
        ]
        .into_iter()
        .filter_map(|(action, useful)| (useful && suits(action, aiming)).then_some(action)),
    );
}

fn read_fingers(
    time: Res<Time<Real>>,
    touches: Res<Touches>,
    mode: Res<TouchMode>,
    overlay: Res<Overlay>,
    bindings: Res<Bindings>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut pad: ResMut<TouchPad>,
    mut players: Query<&mut ActionState<Action>, With<LocalPlayer>>,
) {
    let Some(window) = windows.iter().next().filter(|_| mode.0) else {
        pad.let_go();
        return;
    };
    // Un doigt posé dans un menu ne doit rien faire une fois revenu en jeu.
    if overlay.is_open() {
        pad.let_go();
        return;
    }
    let layout = &bindings.touch;
    let unit = layout.unit(window.size());
    let screen = window.size() / unit;
    let point = |touch: &Touch| touch.position() / unit;

    pad.look = Vec2::ZERO;
    let mut tapped = Vec::new();
    for touch in touches.iter_just_pressed() {
        // Le doigt a pu glisser ou se lever depuis, dans la même image.
        let action = pad.press(touch.id(), touch.start_position() / unit, screen, layout);
        tapped.extend(action);
    }
    for touch in touches.iter().chain(touches.iter_just_released()) {
        pad.drag(touch.id(), point(touch));
    }
    // Un lever perdu par le navigateur ne doit pas laisser Inès courir toute seule.
    pad.fingers
        .retain(|id, _| touches.get_pressed(*id).is_some());
    pad.look *= unit;
    // Les contacts n'arrivent pas au rythme des images : sans lissage, le gain sauterait.
    const SMOOTHING: f32 = 0.05;
    let elapsed = time.delta_secs().max(0.001);
    let speed = pad.look.length() / elapsed;
    pad.speed = pad.speed.lerp(speed, 1.0 - (-elapsed / SMOOTHING).exp());
    let gain = layout.flick(pad.speed);
    pad.look *= gain;
    if tapped.contains(&Action::Aim) {
        pad.aiming = !pad.aiming;
    }

    for mut actions in &mut players {
        for action in tapped.iter().filter(|action| **action != Action::Aim) {
            actions.press(action);
        }
        if pad.aiming {
            actions.press(&Action::Aim);
        }
        if let Some((start, point)) = pad.stick() {
            let (tilt, sprinting) = layout.stick(start, point);
            actions.set_axis_pair(&Action::Move, tilt);
            if sprinting {
                actions.press(&Action::Sprint);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Téléphone en paysage, en unités tactiles.
    const SCREEN: Vec2 = Vec2::new(866.0, 400.0);

    fn layout() -> TouchLayout {
        ron::from_str::<Bindings>(include_str!("../../../../assets/data/default.bindings.ron"))
            .unwrap()
            .touch
    }

    fn pad(layout: &TouchLayout) -> TouchPad {
        TouchPad {
            offered: layout.buttons.keys().copied().collect(),
            ..default()
        }
    }

    #[test]
    fn buttons_stay_apart_and_on_screen() {
        let layout = layout();
        // Points d'écran : grand téléphone, avec les barres du navigateur, petit téléphone, tablette.
        let windows = [(915, 412), (844, 330), (667, 375), (1024, 768)];
        for (window, aiming) in windows
            .into_iter()
            .flat_map(|size| [(size, false), (size, true)])
        {
            let window = Vec2::new(window.0 as f32, window.1 as f32);
            let screen = window / layout.unit(window);
            let buttons = || {
                layout
                    .buttons
                    .iter()
                    .filter(move |(action, _)| suits(**action, aiming))
            };
            for (action, button) in buttons() {
                let center = button.center(screen);
                let room = center.min(screen - center).min_element();
                assert!(room >= button.radius, "{action:?} sort de l'écran");
                assert!(
                    center.x - button.radius > screen.x * layout.stick_zone
                        || center.y + button.radius < screen.y * 0.25,
                    "{action:?} empiète sur le stick"
                );
                for (other, neighbour) in buttons().filter(|(other, _)| *other != action) {
                    let gap = center.distance(neighbour.center(screen));
                    assert!(
                        gap > button.radius + neighbour.radius,
                        "{action:?} chevauche {other:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn each_thumb_has_its_own_job() {
        let layout = layout();
        let mut pad = pad(&layout);
        assert_eq!(pad.press(1, Vec2::new(150.0, 300.0), SCREEN, &layout), None);
        assert_eq!(pad.press(2, Vec2::new(500.0, 150.0), SCREEN, &layout), None);
        pad.drag(1, Vec2::new(150.0, 200.0));
        assert_eq!(pad.look, Vec2::ZERO);
        pad.drag(2, Vec2::new(530.0, 140.0));
        assert_eq!(pad.look, Vec2::new(30.0, -10.0));
        let (start, point) = pad.stick().unwrap();
        let (tilt, _) = layout.stick(start, point);
        assert!(tilt.y > 0.99 && tilt.x.abs() < 0.01, "vers l'avant");
    }

    #[test]
    fn the_firing_thumb_keeps_aiming_but_a_plain_button_does_not() {
        let layout = layout();
        let mut pad = pad(&layout);
        for (id, action) in [(1, Action::Fire), (2, Action::Reload)] {
            let center = layout.buttons[&action].center(SCREEN);
            assert_eq!(pad.press(id, center, SCREEN, &layout), Some(action));
            assert!(pad.is_lit(action));
        }
        pad.drag(2, Vec2::ZERO);
        assert_eq!(pad.look, Vec2::ZERO);
        let fire = layout.buttons[&Action::Fire].center(SCREEN);
        pad.drag(1, fire + Vec2::X * 9.0);
        assert_eq!(pad.look, Vec2::X * 9.0);
    }

    #[test]
    fn a_hidden_button_leaves_its_place_to_the_look() {
        let layout = layout();
        let mut pad = TouchPad::default();
        let fire = layout.buttons[&Action::Fire].center(SCREEN);
        assert_eq!(pad.press(1, fire, SCREEN, &layout), None);
        assert_eq!(pad.fingers[&1].role, Role::Look);
    }

    #[test]
    fn only_a_quick_swipe_turns_further() {
        let layout = layout();
        assert_eq!(layout.flick(0.0), 1.0);
        assert_eq!(layout.flick(layout.flick_speeds.0), 1.0);
        assert_eq!(layout.flick(1e6), layout.flick_gain);
    }

    #[test]
    fn the_stick_walks_then_sprints() {
        let layout = layout();
        let tilt = |radii: f32| layout.stick(Vec2::ZERO, Vec2::X * radii * layout.stick_radius);
        assert_eq!(tilt(layout.stick_dead_zone * 0.5).0, Vec2::ZERO);
        assert!((0.1..0.9).contains(&tilt(0.5).0.x));
        assert_eq!(tilt(1.0), (Vec2::X, false));
        assert_eq!(tilt(layout.sprint_reach + 0.1), (Vec2::X, true));
    }
}
