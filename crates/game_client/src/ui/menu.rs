//! Listes de choix : titre, pause, fin de partie. Navigation clavier, souris et manette.

use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use game_core::{
    AppState,
    player::RequestPause,
    save::{PendingRestore, SaveSlot},
};
use leafwing_input_manager::prelude::ActionState;

use super::{Localized, Overlay, OverlaySystems};
use crate::input::{Action, LocalPlayer};

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MenuSound>()
            .add_systems(OnEnter(AppState::MainMenu), show_title)
            .add_systems(OnEnter(AppState::GameOver), show_game_over)
            .add_systems(OnEnter(AppState::Ending), show_ending)
            .add_systems(
                Update,
                (
                    toggle_pause
                        .in_set(OverlaySystems::Toggle)
                        .run_if(in_state(AppState::InGame)),
                    show_pause
                        .in_set(OverlaySystems::Draw)
                        .run_if(in_state(AppState::InGame)),
                    (move_choice, paint_choices, apply_choice)
                        .chain()
                        .after(OverlaySystems::Draw),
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
        self.pressed(&[KeyCode::KeyE, KeyCode::Enter], GamepadButton::South)
    }

    pub fn combine(&self) -> bool {
        self.pressed(&[KeyCode::KeyC], GamepadButton::West)
    }

    pub fn drop(&self) -> bool {
        self.pressed(&[KeyCode::KeyX], GamepadButton::RightTrigger)
    }

    pub fn click(&self) -> bool {
        self.mouse.just_pressed(MouseButton::Left)
    }

    pub fn right_click(&self) -> bool {
        self.mouse.just_pressed(MouseButton::Right)
    }

    pub fn anything(&self) -> bool {
        self.keys.get_just_pressed().next().is_some()
            || self.mouse.get_just_pressed().next().is_some()
            || self
                .pads
                .iter()
                .any(|pad| pad.get_just_pressed().next().is_some())
    }

    /// Curseur en pixels physiques, repère des nœuds de l'interface.
    pub fn pointer(&self) -> Option<Vec2> {
        self.windows.iter().next()?.physical_cursor_position()
    }

    /// Vrai si la souris a bougé : sinon elle ne doit pas voler la sélection au clavier.
    pub fn pointer_moved(&mut self) -> bool {
        self.moved.read().count() > 0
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
    Continue,
    Resume,
    Title,
    Quit,
}

impl Choice {
    fn key(self) -> &'static str {
        match self {
            Self::NewGame => "menu.new",
            Self::Continue => "menu.continue",
            Self::Resume => "menu.resume",
            Self::Title => "menu.title",
            Self::Quit => "menu.quit",
        }
    }
}

/// Liste affichée : choix sélectionné parmi `len`.
#[derive(Component)]
pub struct ChoiceList {
    selected: usize,
    len: usize,
}

/// Rang d'un choix dans sa liste.
#[derive(Component)]
struct Rank(usize);

#[derive(Component)]
struct PauseScreen;

fn text(size: f32) -> impl Bundle {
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
            ChoiceList {
                selected: 0,
                len: choices.len(),
            },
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

fn show_title(mut commands: Commands, slot: Option<Res<SaveSlot>>) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::MainMenu)));
    if !slot.is_some_and(|slot| slot.load().is_some()) {
        // Sans partie à reprendre, il n'y a rien à choisir.
        commands.spawn((
            DespawnOnExit(AppState::MainMenu),
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: px(40),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![
                (Localized("title.name"), text(120.0)),
                (Localized("title.start"), text(26.0)),
            ],
        ));
        return;
    }
    let menu = screen(
        &mut commands,
        "title.name",
        None,
        &[Choice::Continue, Choice::NewGame, Choice::Quit],
        1.0,
    );
    commands
        .entity(menu)
        .insert(DespawnOnExit(AppState::MainMenu));
}

// Sur le web, l'audio et la capture de la souris exigent ce premier geste de l'utilisateur.
pub fn start_game(
    input: MenuInput,
    lists: Query<(), With<ChoiceList>>,
    mut next: ResMut<NextState<AppState>>,
) {
    if lists.is_empty() && input.anything() {
        next.set(AppState::Loading);
    }
}

fn end_choices(slot: &SaveSlot) -> Vec<Choice> {
    let first = if slot.load().is_some() {
        Choice::Continue
    } else {
        Choice::NewGame
    };
    vec![first, Choice::Title]
}

fn show_game_over(mut commands: Commands, slot: Res<SaveSlot>) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::GameOver)));
    let menu = screen(
        &mut commands,
        "over.heading",
        Some("over.line"),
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
}

fn toggle_pause(
    mut overlay: ResMut<Overlay>,
    players: Query<&ActionState<Action>, With<LocalPlayer>>,
) {
    if players.iter().any(|a| a.just_pressed(&Action::Pause)) {
        *overlay = match *overlay {
            Overlay::Closed => Overlay::Pause,
            _ => Overlay::Closed,
        };
    }
}

fn show_pause(
    mut commands: Commands,
    overlay: Res<Overlay>,
    screens: Query<Entity, With<PauseScreen>>,
) {
    let wanted = *overlay == Overlay::Pause;
    if wanted && screens.is_empty() {
        let menu = screen(
            &mut commands,
            "pause.heading",
            Some("pause.keys"),
            &[Choice::Resume, Choice::Title, Choice::Quit],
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

fn move_choice(
    mut input: MenuInput,
    mut lists: Query<&mut ChoiceList>,
    ranks: Query<(&Rank, &ComputedNode, &UiGlobalTransform)>,
    mut sounds: MessageWriter<MenuSound>,
) {
    let moved = input.pointer_moved();
    let pointer = input.pointer();
    for mut list in &mut lists {
        let step = input.step().y;
        let mut selected = (list.selected as i32 + step).rem_euclid(list.len as i32) as usize;
        if moved
            && let Some((rank, ..)) = ranks
                .iter()
                .find(|(_, node, at)| under_pointer(node, at, pointer))
        {
            selected = rank.0;
        }
        if selected != list.selected {
            list.selected = selected;
            sounds.write(MenuSound::Move);
        }
    }
}

fn paint_choices(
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
                color.0 = if chosen { ink } else { light };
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
                next.set(AppState::Loading);
            }
            Choice::Continue => {
                if let Some(game) = slot.load() {
                    commands.insert_resource(PendingRestore(game));
                }
                next.set(AppState::Loading);
            }
            Choice::Resume => *overlay = Overlay::Closed,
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
