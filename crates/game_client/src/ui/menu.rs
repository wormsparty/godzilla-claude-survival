//! Listes de choix : titre, pause, fin de partie. Navigation clavier, souris, manette et doigt.

use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use game_core::{
    AppState,
    player::RequestPause,
    save::{PendingRestore, SaveSlot},
};
use leafwing_input_manager::prelude::ActionState;

use super::{Localized, Overlay, OverlaySystems, curtain::Curtain};
use crate::input::{Action, LocalPlayer, touch::TouchMode};

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MenuSound>()
            .add_systems(OnEnter(AppState::MainMenu), title_camera)
            .add_systems(OnEnter(AppState::GameOver), show_game_over)
            .add_systems(OnEnter(AppState::Ending), show_ending)
            .add_systems(
                Update,
                (
                    toggle_pause
                        .in_set(OverlaySystems::Toggle)
                        .run_if(in_state(AppState::InGame)),
                    show_title
                        .in_set(OverlaySystems::Draw)
                        .run_if(in_state(AppState::MainMenu)),
                    show_pause
                        .in_set(OverlaySystems::Draw)
                        .run_if(in_state(AppState::InGame)),
                    (move_choice, paint_choices, apply_choice)
                        .chain()
                        .after(OverlaySystems::Draw)
                        // Le choix est fait : l'écran s'éteint.
                        .run_if(|curtain: Res<Curtain>| !curtain.is_closing()),
                ),
            );
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub enum MenuSound {
    Move,
    Confirm,
}

/// Touches des menus. Elles restent fixes, pour ne jamais s'enfermer dehors en réassignant.
#[derive(SystemParam)]
pub struct MenuInput<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    touches: Res<'w, Touches>,
    pads: Query<'w, 's, &'static Gamepad>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    moved: MessageReader<'w, 's, CursorMoved>,
}

impl MenuInput<'_, '_> {
    fn pressed(&self, keys: &[KeyCode], pad: GamepadButton) -> bool {
        self.keys.any_just_pressed(keys.iter().copied())
            || self.pads.iter().any(|gamepad| gamepad.just_pressed(pad))
    }

    /// Déplacement demandé : droite et bas sont positifs.
    pub fn step(&self) -> IVec2 {
        use KeyCode::*;
        let axis = |plus: bool, minus: bool| i32::from(plus) - i32::from(minus);
        IVec2::new(
            axis(
                self.pressed(&[ArrowRight, KeyD], GamepadButton::DPadRight),
                self.pressed(&[ArrowLeft, KeyA], GamepadButton::DPadLeft),
            ),
            axis(
                self.pressed(&[ArrowDown, KeyS], GamepadButton::DPadDown),
                self.pressed(&[ArrowUp, KeyW], GamepadButton::DPadUp),
            ),
        )
    }

    pub fn confirm(&self) -> bool {
        // Alt+Entrée et Ctrl+Entrée changent de plein écran.
        use KeyCode::*;
        let shortcut = [AltLeft, AltRight, ControlLeft, ControlRight];
        !self.keys.any_pressed(shortcut)
            && self.pressed(&[KeyCode::KeyE, KeyCode::Enter], GamepadButton::South)
    }

    pub fn back(&self) -> bool {
        self.pressed(&[KeyCode::Escape], GamepadButton::East)
    }

    pub fn combine(&self) -> bool {
        self.pressed(&[KeyCode::KeyC], GamepadButton::West)
    }

    pub fn drop(&self) -> bool {
        self.pressed(&[KeyCode::KeyX], GamepadButton::RightTrigger)
    }

    pub fn click(&self) -> bool {
        self.mouse.just_pressed(MouseButton::Left) || self.touches.any_just_pressed()
    }

    pub fn right_click(&self) -> bool {
        self.mouse.just_pressed(MouseButton::Right)
    }

    /// Doigt ou curseur, en pixels physiques, repère des nœuds de l'interface.
    pub fn pointer(&self) -> Option<Vec2> {
        let window = self.windows.iter().next()?;
        self.touches
            .iter_just_pressed()
            .next()
            .map(|touch| touch.start_position() * window.scale_factor())
            .or_else(|| window.physical_cursor_position())
    }

    /// Vrai si la souris a bougé ou si un doigt vient de se poser : sinon elle ne doit pas voler la sélection au clavier.
    pub fn pointer_moved(&mut self) -> bool {
        self.moved.read().count() > 0 || self.touches.any_just_pressed()
    }
}

pub fn under_pointer(
    node: &ComputedNode,
    transform: &UiGlobalTransform,
    pointer: Option<Vec2>,
) -> bool {
    pointer.is_some_and(|point| node.contains_point(*transform, point))
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    NewGame,
    Load,
    Resume,
    Options,
    Title,
    Quit,
}

impl Choice {
    fn key(self) -> &'static str {
        match self {
            Self::NewGame => "menu.new",
            Self::Load => "menu.load",
            Self::Resume => "menu.resume",
            Self::Options => "menu.options",
            Self::Title => "menu.title",
            Self::Quit => "menu.quit",
        }
    }
}

/// Liste affichée : choix sélectionné parmi `len`.
#[derive(Component)]
pub struct ChoiceList {
    pub selected: usize,
    len: usize,
    /// Choix affiché mais indisponible.
    disabled: Option<usize>,
}

impl ChoiceList {
    pub fn new(len: usize) -> Self {
        Self {
            selected: 0,
            len,
            disabled: None,
        }
    }

    /// Nouvelle partie, charger, options, quitter : on charge par défaut, s'il y a de quoi.
    fn title(has_save: bool) -> Self {
        Self {
            selected: usize::from(has_save),
            len: 4,
            disabled: (!has_save).then_some(1),
        }
    }

    /// Choix atteint par ce déplacement, en sautant celui qui est indisponible.
    fn after(&self, step: i32) -> usize {
        let wrap = |rank: i32| rank.rem_euclid(self.len as i32);
        let mut rank = wrap(self.selected as i32 + step);
        if self.disabled == Some(rank as usize) {
            rank = wrap(rank + step);
        }
        rank as usize
    }
}

/// Rang d'un choix dans sa liste.
#[derive(Component)]
pub struct Rank(pub usize);

#[derive(Component)]
struct PauseScreen;

#[derive(Component)]
struct TitleScreen;

pub fn text(size: f32) -> impl Bundle {
    (
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::WHITE),
    )
}

fn screen(
    commands: &mut Commands,
    heading: &'static str,
    line: Option<&'static str>,
    choices: &[Choice],
    shade: f32,
) -> Entity {
    commands
        .spawn((
            ChoiceList::new(choices.len()),
            GlobalZIndex(20),
            BackgroundColor(Color::srgba(0.03, 0.05, 0.06, shade)),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                padding: UiRect::left(percent(12)),
                row_gap: px(14),
                ..default()
            },
        ))
        .with_children(|list| {
            list.spawn((Localized(heading), text(84.0)));
            if let Some(line) = line {
                list.spawn((Localized(line), text(24.0)));
            }
            list.spawn(Node {
                height: px(30),
                ..default()
            });
            for (rank, choice) in choices.iter().enumerate() {
                list.spawn((
                    *choice,
                    Rank(rank),
                    Localized(choice.key()),
                    text(34.0),
                    Node {
                        align_self: AlignSelf::FlexStart,
                        padding: UiRect::axes(px(18), px(6)),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ));
            }
        })
        .id()
}

fn title_camera(mut commands: Commands) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::MainMenu)));
}

fn show_title(
    mut commands: Commands,
    slot: Res<SaveSlot>,
    overlay: Res<Overlay>,
    screens: Query<Entity, With<TitleScreen>>,
) {
    if overlay.is_open() {
        for entity in &screens {
            commands.entity(entity).despawn();
        }
        return;
    }
    if !screens.is_empty() {
        return;
    }
    let choices = [Choice::NewGame, Choice::Load, Choice::Options, Choice::Quit];
    let menu = screen(&mut commands, "title.name", None, &choices, 1.0);
    commands.entity(menu).insert((
        TitleScreen,
        ChoiceList::title(slot.load().is_some()),
        DespawnOnExit(AppState::MainMenu),
    ));
}

fn end_choices(slot: &SaveSlot) -> Vec<Choice> {
    let load = slot.load().is_some().then_some(Choice::Load);
    load.into_iter()
        .chain([Choice::NewGame, Choice::Title])
        .collect()
}

fn show_game_over(mut commands: Commands, slot: Res<SaveSlot>) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::GameOver)));
    let menu = screen(
        &mut commands,
        "over.heading",
        None,
        &end_choices(&slot),
        1.0,
    );
    commands
        .entity(menu)
        .insert(DespawnOnExit(AppState::GameOver));
}

fn show_ending(mut commands: Commands) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::Ending)));
    let menu = screen(
        &mut commands,
        "ending.heading",
        Some("ending.line"),
        &[Choice::Title, Choice::NewGame, Choice::Quit],
        1.0,
    );
    commands
        .entity(menu)
        .insert(DespawnOnExit(AppState::Ending));
    // Crédits à droite de la liste : celui du son à vide est obligatoire, voir CREDITS.md.
    commands
        .spawn((
            GlobalZIndex(21),
            Node {
                position_type: PositionType::Absolute,
                right: percent(6),
                width: percent(38),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                row_gap: px(14),
                ..default()
            },
            DespawnOnExit(AppState::Ending),
        ))
        .with_children(|credits| {
            credits.spawn((Localized("credits.heading"), text(34.0)));
            credits.spawn((Localized("credits.body"), text(18.0)));
        });
}

fn toggle_pause(
    mut overlay: ResMut<Overlay>,
    players: Query<&ActionState<Action>, With<LocalPlayer>>,
) {
    if players.iter().any(|a| a.just_pressed(&Action::Pause)) {
        *overlay = match *overlay {
            Overlay::Closed => Overlay::Pause,
            // L'écran des options gère lui-même son retour.
            Overlay::Options => return,
            _ => Overlay::Closed,
        };
    }
}

fn show_pause(
    mut commands: Commands,
    overlay: Res<Overlay>,
    touch: Res<TouchMode>,
    screens: Query<Entity, With<PauseScreen>>,
) {
    let wanted = *overlay == Overlay::Pause;
    if wanted && screens.is_empty() {
        let menu = screen(
            &mut commands,
            "pause.heading",
            Some(if touch.0 { "pause.touch" } else { "pause.keys" }),
            &[Choice::Resume, Choice::Options, Choice::Title, Choice::Quit],
            0.88,
        );
        commands
            .entity(menu)
            .insert((PauseScreen, DespawnOnExit(AppState::InGame)));
    } else if !wanted {
        for entity in &screens {
            commands.entity(entity).despawn();
        }
    }
}

pub fn move_choice(
    mut input: MenuInput,
    mut lists: Query<&mut ChoiceList>,
    ranks: Query<(&Rank, &ComputedNode, &UiGlobalTransform)>,
    mut sounds: MessageWriter<MenuSound>,
) {
    let moved = input.pointer_moved();
    let pointer = input.pointer();
    for mut list in &mut lists {
        let mut selected = list.after(input.step().y);
        if moved
            && let Some((rank, ..)) = ranks
                .iter()
                .find(|(_, node, at)| under_pointer(node, at, pointer))
            && list.disabled != Some(rank.0)
        {
            selected = rank.0;
        }
        if selected != list.selected {
            list.selected = selected;
            sounds.write(MenuSound::Move);
        }
    }
}

pub fn paint_choices(
    lists: Query<(&ChoiceList, &Children), Changed<ChoiceList>>,
    mut choices: Query<(&Rank, &mut TextColor, &mut BackgroundColor)>,
) {
    let (light, ink) = (
        Color::srgb_u8(0xE9, 0xE4, 0xCF),
        Color::srgb_u8(0x0B, 0x0F, 0x12),
    );
    for (list, children) in &lists {
        for child in children {
            if let Ok((rank, mut color, mut fill)) = choices.get_mut(*child) {
                let chosen = rank.0 == list.selected;
                color.0 = match rank.0 {
                    _ if chosen => ink,
                    rank if list.disabled == Some(rank) => light.with_alpha(0.3),
                    _ => light,
                };
                fill.0 = if chosen { light } else { Color::NONE };
            }
        }
    }
}

fn apply_choice(
    mut commands: Commands,
    input: MenuInput,
    lists: Query<(Ref<ChoiceList>, &Children)>,
    choices: Query<(&Choice, &Rank, &ComputedNode, &UiGlobalTransform)>,
    slot: Res<SaveSlot>,
    mut overlay: ResMut<Overlay>,
    mut next: ResMut<NextState<AppState>>,
    mut curtain: ResMut<Curtain>,
    mut exit: MessageWriter<AppExit>,
    mut sounds: MessageWriter<MenuSound>,
) {
    for (list, children) in &lists {
        // L'appui qui ouvre une liste ne doit pas y choisir aussitôt.
        if list.is_added() {
            continue;
        }
        let pointer = input.pointer();
        let chosen =
            children
                .iter()
                .filter_map(|c| choices.get(c).ok())
                .find(|(_, rank, node, at)| {
                    rank.0 == list.selected
                        && (input.confirm() || input.click() && under_pointer(node, at, pointer))
                });
        let Some((choice, ..)) = chosen else {
            continue;
        };
        sounds.write(MenuSound::Confirm);
        match choice {
            Choice::NewGame => {
                commands.remove_resource::<PendingRestore>();
                curtain.close();
            }
            Choice::Load => {
                let Some(game) = slot.load() else {
                    continue;
                };
                commands.insert_resource(PendingRestore(game));
                curtain.close();
            }
            Choice::Resume => *overlay = Overlay::Closed,
            Choice::Options => *overlay = Overlay::Options,
            Choice::Title => {
                *overlay = Overlay::Closed;
                next.set(AppState::MainMenu);
            }
            Choice::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

/// Demande la pause tant qu'un menu recouvre le jeu.
pub fn pause_while_open(overlay: Res<Overlay>, mut requests: MessageWriter<RequestPause>) {
    if overlay.is_changed() {
        requests.write(RequestPause(overlay.is_open()));
    }
}

#[cfg(test)]
mod tests {
    use super::ChoiceList;

    #[test]
    fn the_title_preselects_loading_when_possible() {
        let saved = ChoiceList::title(true);
        assert_eq!(saved.selected, 1);
        assert_eq!((saved.after(-1), saved.after(1)), (0, 2));
        // Sans sauvegarde, « charger » se voit mais ne se choisit pas.
        let mut fresh = ChoiceList::title(false);
        assert_eq!(fresh.selected, 0);
        assert_eq!((fresh.after(0), fresh.after(1), fresh.after(-1)), (0, 2, 3));
        fresh.selected = 2;
        assert_eq!((fresh.after(-1), fresh.after(1)), (0, 3));
    }
}
