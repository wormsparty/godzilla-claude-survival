//! Panneau d'inventaire. Il n'agit que par des `InventoryRequest`.

use bevy::prelude::*;
use game_core::{
    AppState,
    combat::{Weapon, WeaponCatalog},
    inventory::{
        Inventory, InventoryAction, InventoryRefused, InventoryRequest, ItemCatalog, Refusal, Stack,
    },
    player::PlayerId,
};
use leafwing_input_manager::prelude::ActionState;

use super::{
    INK, LIGHT, Overlay, OverlaySystems, Texts, item_key,
    menu::{MenuInput, MenuSound, under_pointer},
};
use crate::input::{Action, LocalPlayer, touch::TouchMode};

const COLUMNS: usize = 4;
const MID: Color = Color::srgb(0.247, 0.42, 0.451);
const DARK: Color = Color::srgb(0.114, 0.227, 0.263);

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

#[derive(Resource, Clone, Debug, Default, PartialEq)]
struct Selection {
    index: usize,
    /// Premier objet d'une combinaison en attente du second.
    combining: Option<u8>,
    refusal: Option<Refusal>,
}

#[derive(Component)]
struct Screen;

#[derive(Component)]
struct Cell(usize);

/// Au doigt, ces boutons remplacent les touches.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum BagButton {
    Use,
    Combine,
    Drop,
    Close,
}

impl BagButton {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Use, "bag.use"),
        (Self::Combine, "bag.combine"),
        (Self::Drop, "bag.drop"),
        (Self::Close, "bag.close"),
    ];
}

fn toggle(
    mut overlay: ResMut<Overlay>,
    mut selection: ResMut<Selection>,
    players: Query<&ActionState<Action>, With<LocalPlayer>>,
) {
    let pressed = players
        .iter()
        .any(|actions| actions.just_pressed(&Action::Inventory));
    let next = match *overlay {
        Overlay::Closed if pressed => Overlay::Inventory,
        Overlay::Inventory if pressed => Overlay::Closed,
        _ => return,
    };
    *overlay = next;
    *selection = Selection::default();
}

fn select(
    mut input: MenuInput,
    overlay: Res<Overlay>,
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
        let (column, row) = (next.index % COLUMNS, next.index / COLUMNS);
        let target = IVec2::new(column as i32, row as i32) + step;
        if (0..COLUMNS as i32).contains(&target.x) && target.y >= 0 {
            let index = target.y as usize * COLUMNS + target.x as usize;
            if index < bag.slots.len() {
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
        next.index = cell.0;
    }
    if next != *selection {
        next.refusal = None;
        *selection = next;
        sounds.write(MenuSound::Move);
    }
}

fn act(
    input: MenuInput,
    touch: Res<TouchMode>,
    mut overlay: ResMut<Overlay>,
    nodes: Query<(&Cell, &ComputedNode, &UiGlobalTransform)>,
    buttons: Query<(&BagButton, &ComputedNode, &UiGlobalTransform)>,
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
    let on_selection = nodes
        .iter()
        .any(|(cell, node, at)| cell.0 == selection.index && under_pointer(node, at, pointer));
    let button = buttons
        .iter()
        .find(|(_, node, at)| input.click() && under_pointer(node, at, pointer))
        .map(|(button, ..)| *button);
    if button == Some(BagButton::Close) {
        sounds.write(MenuSound::Confirm);
        *overlay = Overlay::Closed;
        return;
    }
    // Au doigt, toucher un objet le choisit seulement : rien ne permettait de le montrer avant.
    let picks = !touch.0 || selection.combining.is_some();
    let confirm =
        input.confirm() || button == Some(BagButton::Use) || input.click() && on_selection && picks;
    let combine = input.combine()
        || button == Some(BagButton::Combine)
        || input.right_click() && on_selection;
    let slot = selection.index as u8;
    let action = match selection.combining {
        Some(first) if confirm || combine => {
            selection.combining = None;
            (first != slot).then_some(InventoryAction::Combine(first, slot))
        }
        _ if combine => {
            selection.combining = Some(slot);
            None
        }
        _ if confirm => Some(InventoryAction::Use(slot)),
        _ if input.drop() || button == Some(BagButton::Drop) => Some(InventoryAction::Drop(slot)),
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
        None if stack.count > 1 => format!("x{}", stack.count),
        None => String::new(),
    }
}

fn draw(
    mut commands: Commands,
    overlay: Res<Overlay>,
    touch: Res<TouchMode>,
    selection: Res<Selection>,
    weapons: Res<WeaponCatalog>,
    texts: Texts,
    bags: Query<(Ref<Inventory>, Ref<Weapon>), With<LocalPlayer>>,
    screens: Query<Entity, With<Screen>>,
) {
    let Some((bag, weapon)) = bags.iter().next() else {
        return;
    };
    let stale = overlay.is_changed()
        || touch.is_changed()
        || selection.is_changed()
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
    let cell = |parent: &mut ChildSpawnerCommands, index: usize, stack: Option<Stack>| {
        let chosen = selection.index == index;
        let waiting = selection.combining == Some(index as u8);
        let (fill, ink) = match (chosen, stack.is_some()) {
            (true, _) => (LIGHT, INK),
            (false, true) => (DARK, LIGHT),
            (false, false) => (INK, LIGHT),
        };
        parent
            .spawn((
                Cell(index),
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
                let held = stack.item.weapon() == Some(weapon.kind);
                let mut note = amount(&stack, &weapons);
                if held {
                    note = format!("{note}  {}", texts.get("bag.in_hand"));
                }
                cell.spawn((Text::new(note), font(17.0), TextColor(ink)));
            });
    };
    let grid = |parent: &mut ChildSpawnerCommands, title: &str, stacks: Vec<Option<Stack>>| {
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
                            cell(grid, index, stack);
                        }
                    });
            });
    };

    let chosen = bag.slots.get(selection.index).copied().flatten();
    let description = match (selection.refusal, selection.combining, chosen) {
        (Some(refusal), ..) => texts.get(refusal_key(refusal)),
        (_, Some(_), _) => texts.get("bag.combining"),
        (_, _, Some(stack)) => texts.get(&format!("{}.about", item_key(stack.item))),
        _ => String::new(),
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
                    grid(panels, "bag.title", bag.slots.clone());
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
            if touch.0 {
                screen
                    .spawn(Node {
                        column_gap: px(12),
                        ..default()
                    })
                    .with_children(|row| {
                        for (button, key) in BagButton::ALL {
                            row.spawn((
                                button,
                                Node {
                                    min_width: px(140),
                                    justify_content: JustifyContent::Center,
                                    padding: UiRect::axes(px(16), px(15)),
                                    border: UiRect::all(px(2)),
                                    ..default()
                                },
                                BackgroundColor(DARK),
                                BorderColor::all(LIGHT),
                            ))
                            .with_child((
                                Text::new(texts.get(key)),
                                font(20.0),
                                TextColor(LIGHT),
                            ));
                        }
                    });
                return;
            }
            screen.spawn((
                Text::new(texts.get("bag.keys")),
                font(18.0),
                TextColor(LIGHT.with_alpha(0.7)),
            ));
        });
}
