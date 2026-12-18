//! Panneau d'inventaire et de coffre. Il n'agit que par des `InventoryRequest`.

use bevy::prelude::*;
use game_core::{
    AppState,
    combat::{Weapon, WeaponCatalog},
    interaction::{Interacted, Outcome},
    inventory::{
        Inventory, InventoryAction, InventoryRefused, InventoryRequest, ItemCatalog, ItemKind,
        Refusal, Stack, Stash,
    },
    player::PlayerId,
};
use leafwing_input_manager::prelude::ActionState;

use super::{
    Overlay, OverlaySystems, Texts, item_key,
    menu::{MenuInput, MenuSound, under_pointer},
};
use crate::input::{Action, LocalPlayer};

const COLUMNS: usize = 4;
const LIGHT: Color = Color::srgb(0.914, 0.894, 0.812);
const MID: Color = Color::srgb(0.247, 0.42, 0.451);
const DARK: Color = Color::srgb(0.114, 0.227, 0.263);
const INK: Color = Color::srgb(0.043, 0.059, 0.071);

pub struct InventoryUiPlugin;

impl Plugin for InventoryUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selection>().add_systems(
            Update,
            (
                toggle.in_set(OverlaySystems::Toggle),
                (select, act, draw).chain().in_set(OverlaySystems::Draw),
            )
                .run_if(in_state(AppState::InGame))
                .run_if(resource_exists::<ItemCatalog>),
        );
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Panel {
    #[default]
    Bag,
    Chest,
}

#[derive(Resource, Clone, Debug, Default, PartialEq)]
struct Selection {
    panel: Panel,
    index: usize,
    /// Premier objet d'une combinaison en attente du second.
    combining: Option<u8>,
    refusal: Option<Refusal>,
}

#[derive(Component)]
struct Screen;

#[derive(Component)]
struct Cell(Panel, usize);

fn toggle(
    mut overlay: ResMut<Overlay>,
    mut selection: ResMut<Selection>,
    players: Query<(&PlayerId, &ActionState<Action>), With<LocalPlayer>>,
    mut interactions: MessageReader<Interacted>,
) {
    let pressed = players
        .iter()
        .any(|(_, actions)| actions.just_pressed(&Action::Inventory));
    let at_chest = interactions.read().any(|event| {
        event.outcome == Outcome::ChestOpened && players.iter().any(|(id, _)| *id == event.player)
    });
    let next = match *overlay {
        Overlay::Closed if at_chest => Overlay::Chest,
        Overlay::Closed if pressed => Overlay::Inventory,
        Overlay::Inventory | Overlay::Chest if pressed => Overlay::Closed,
        _ => return,
    };
    *overlay = next;
    *selection = Selection::default();
}

fn cells(panel: Panel, bag: &Inventory, stash: &Stash) -> usize {
    match panel {
        Panel::Bag => bag.slots.len(),
        // Une case vide reste toujours affichée, pour pouvoir y venir.
        Panel::Chest => stash.0.len().max(1),
    }
}

fn select(
    mut input: MenuInput,
    overlay: Res<Overlay>,
    stash: Res<Stash>,
    bags: Query<&Inventory, With<LocalPlayer>>,
    nodes: Query<(&Cell, &ComputedNode, &UiGlobalTransform)>,
    mut selection: ResMut<Selection>,
    mut sounds: MessageWriter<MenuSound>,
) {
    let moved = input.pointer_moved();
    let (true, Some(bag)) = (overlay.shows_bag(), bags.iter().next()) else {
        return;
    };
    let mut next = selection.clone();
    let step = input.step();
    if step != IVec2::ZERO {
        let len = cells(next.panel, bag, &stash);
        let (column, row) = (next.index % COLUMNS, next.index / COLUMNS);
        let target = IVec2::new(column as i32, row as i32) + step;
        let leaves_right = next.panel == Panel::Bag
            && step.x > 0
            && (target.x >= COLUMNS as i32 || next.index + 1 >= len);
        if leaves_right && *overlay == Overlay::Chest {
            next.panel = Panel::Chest;
            let last = cells(Panel::Chest, bag, &stash) - 1;
            next.index = (row * COLUMNS).min(last / COLUMNS * COLUMNS);
        } else if next.panel == Panel::Chest && target.x < 0 {
            next.panel = Panel::Bag;
            next.index = (row * COLUMNS + COLUMNS - 1).min(bag.slots.len() - 1);
        } else if (0..COLUMNS as i32).contains(&target.x) && target.y >= 0 {
            let index = target.y as usize * COLUMNS + target.x as usize;
            if index < len {
                next.index = index;
            }
        }
    }
    let pointer = input.pointer();
    if moved
        && let Some((cell, ..)) = nodes
            .iter()
            .find(|(_, node, at)| under_pointer(node, at, pointer))
    {
        (next.panel, next.index) = (cell.0, cell.1);
    }
    // Le coffre a pu rétrécir sous la sélection.
    next.index = next.index.min(cells(next.panel, bag, &stash) - 1);
    if next != *selection {
        next.refusal = None;
        *selection = next;
        sounds.write(MenuSound::Move);
    }
}

fn act(
    input: MenuInput,
    overlay: Res<Overlay>,
    nodes: Query<(&Cell, &ComputedNode, &UiGlobalTransform)>,
    players: Query<&PlayerId, With<LocalPlayer>>,
    mut selection: ResMut<Selection>,
    mut requests: MessageWriter<InventoryRequest>,
    mut refusals: MessageReader<InventoryRefused>,
    mut sounds: MessageWriter<MenuSound>,
) {
    let Some(player) = players.iter().next() else {
        return;
    };
    for refusal in refusals.read().filter(|refusal| refusal.player == *player) {
        selection.refusal = Some(refusal.reason);
    }
    if !overlay.shows_bag() || overlay.is_changed() {
        return;
    }
    let pointer = input.pointer();
    let on_selection = nodes.iter().any(|(cell, node, at)| {
        (cell.0, cell.1) == (selection.panel, selection.index) && under_pointer(node, at, pointer)
    });
    let confirm = input.confirm() || input.click() && on_selection;
    let combine = input.combine() || input.right_click() && on_selection;
    let slot = selection.index as u8;
    let action = match (selection.panel, selection.combining) {
        (Panel::Chest, _) if confirm => Some(InventoryAction::Withdraw(selection.index as u16)),
        (Panel::Chest, _) => None,
        (Panel::Bag, Some(first)) if confirm || combine => {
            selection.combining = None;
            (first != slot).then_some(InventoryAction::Combine(first, slot))
        }
        (Panel::Bag, _) if combine => {
            selection.combining = Some(slot);
            None
        }
        (Panel::Bag, _) if confirm && *overlay == Overlay::Chest => {
            Some(InventoryAction::Store(slot))
        }
        (Panel::Bag, _) if confirm => Some(InventoryAction::Use(slot)),
        (Panel::Bag, _) if input.drop() => Some(InventoryAction::Drop(slot)),
        _ => None,
    };
    if let Some(action) = action {
        sounds.write(MenuSound::Confirm);
        requests.write(InventoryRequest {
            player: *player,
            action,
        });
    }
}

fn refusal_key(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Full => "refusal.full",
        Refusal::WeaponInHand => "refusal.in_hand",
        Refusal::Useless => "refusal.useless",
        Refusal::HealthFull => "refusal.healthy",
    }
}

fn amount(stack: &Stack, weapons: &WeaponCatalog) -> String {
    match stack
        .item
        .weapon()
        .and_then(|kind| weapons.weapons.get(&kind))
    {
        Some(spec) => format!("{} / {}", stack.charge, spec.magazine),
        None if stack.item == ItemKind::Knife => format!("{}", stack.charge),
        None if stack.count > 1 => format!("x {}", stack.count),
        None => String::new(),
    }
}

fn draw(
    mut commands: Commands,
    overlay: Res<Overlay>,
    selection: Res<Selection>,
    stash: Res<Stash>,
    weapons: Res<WeaponCatalog>,
    texts: Texts,
    bags: Query<(Ref<Inventory>, Ref<Weapon>), With<LocalPlayer>>,
    screens: Query<Entity, With<Screen>>,
) {
    let Some((bag, weapon)) = bags.iter().next() else {
        return;
    };
    let stale = overlay.is_changed()
        || selection.is_changed()
        || stash.is_changed()
        || bag.is_changed()
        || weapon.is_changed();
    if !stale || !overlay.shows_bag() && screens.is_empty() {
        return;
    }
    for screen in &screens {
        commands.entity(screen).despawn();
    }
    if !overlay.shows_bag() {
        return;
    }

    let font = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    let cell =
        |parent: &mut ChildSpawnerCommands, panel: Panel, index: usize, stack: Option<Stack>| {
            let chosen = (selection.panel, selection.index) == (panel, index);
            let waiting = panel == Panel::Bag && selection.combining == Some(index as u8);
            let (fill, ink) = match (chosen, stack.is_some()) {
                (true, _) => (LIGHT, INK),
                (false, true) => (DARK, LIGHT),
                (false, false) => (INK, LIGHT),
            };
            parent
                .spawn((
                    Cell(panel, index),
                    Node {
                        width: px(158),
                        height: px(104),
                        border: UiRect::all(px(if waiting { 5 } else { 2 })),
                        padding: UiRect::all(px(10)),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    BackgroundColor(fill),
                    BorderColor::all(if waiting || chosen { LIGHT } else { MID }),
                ))
                .with_children(|cell| {
                    let Some(stack) = stack else {
                        return;
                    };
                    cell.spawn((
                        Text::new(texts.get(item_key(stack.item))),
                        font(18.0),
                        TextColor(ink),
                    ));
                    let held = panel == Panel::Bag && stack.item.weapon() == Some(weapon.kind);
                    let mut note = amount(&stack, &weapons);
                    if held {
                        note = format!("{note}  {}", texts.get("bag.in_hand"));
                    }
                    cell.spawn((Text::new(note), font(17.0), TextColor(ink)));
                });
        };
    let grid = |parent: &mut ChildSpawnerCommands,
                panel: Panel,
                title: &str,
                stacks: Vec<Option<Stack>>| {
        parent
            .spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(16),
                ..default()
            })
            .with_children(|column| {
                column.spawn((Text::new(texts.get(title)), font(30.0), TextColor(LIGHT)));
                column
                    .spawn(Node {
                        width: px(COLUMNS as f32 * 168.0),
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(8),
                        row_gap: px(8),
                        ..default()
                    })
                    .with_children(|grid| {
                        for (index, stack) in stacks.into_iter().enumerate() {
                            cell(grid, panel, index, stack);
                        }
                    });
            });
    };

    let chosen = match selection.panel {
        Panel::Bag => bag.slots.get(selection.index).copied().flatten(),
        Panel::Chest => stash.0.get(selection.index).copied(),
    };
    let description = match (selection.refusal, selection.combining, chosen) {
        (Some(refusal), ..) => texts.get(refusal_key(refusal)),
        (_, Some(_), _) => texts.get("bag.combining"),
        (_, _, Some(stack)) => texts.get(&format!("{}.about", item_key(stack.item))),
        _ => String::new(),
    };
    let hint = match *overlay {
        Overlay::Chest => "bag.keys_chest",
        _ => "bag.keys",
    };
    commands
        .spawn((
            Screen,
            DespawnOnExit(AppState::InGame),
            GlobalZIndex(10),
            BackgroundColor(INK.with_alpha(0.9)),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(26),
                ..default()
            },
        ))
        .with_children(|screen| {
            screen
                .spawn(Node {
                    column_gap: px(54),
                    ..default()
                })
                .with_children(|panels| {
                    grid(panels, Panel::Bag, "bag.title", bag.slots.clone());
                    if *overlay == Overlay::Chest {
                        let mut stacks: Vec<_> = stash.0.iter().copied().map(Some).collect();
                        if stacks.is_empty() {
                            stacks.push(None);
                        }
                        grid(panels, Panel::Chest, "bag.chest", stacks);
                    }
                });
            screen.spawn((
                Text::new(description),
                font(22.0),
                TextColor(LIGHT),
                Node {
                    min_height: px(34),
                    ..default()
                },
            ));
            screen.spawn((
                Text::new(texts.get(hint)),
                font(18.0),
                TextColor(LIGHT.with_alpha(0.7)),
            ));
        });
}
