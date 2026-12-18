//! Objets, inventaire à emplacements, coffre partagé, soins et tirage des conteneurs.

use bevy::{platform::collections::HashMap, prelude::*};
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::{
    combat::{Health, Weapon, WeaponCatalog, WeaponKind},
    data::RonAssetPlugin,
    interaction::{Chest, NetIds, Pickup, within_reach},
    player::{PlayerId, PlayerTuning, Vitals},
};

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<ItemCatalog>::new("items.ron"))
            .init_resource::<Stash>()
            .add_message::<InventoryRequest>()
            .add_message::<InventoryRefused>()
            .add_message::<ItemUsed>()
            // `Update` et non `FixedUpdate` : l'inventaire reste utilisable pendant la pause.
            .add_systems(
                Update,
                apply_requests
                    .run_if(resource_exists::<ItemCatalog>)
                    .run_if(resource_exists::<WeaponCatalog>)
                    .run_if(resource_exists::<PlayerTuning>),
            );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemKind {
    Pistol,
    Shotgun,
    Knife,
    PistolAmmo,
    Shells,
    Bandage,
    MedKit,
    /// Agrandit l'inventaire dès qu'on la ramasse.
    Satchel,
    PharmacyKey,
    StairsBadge,
    StationKey,
}

impl ItemKind {
    pub fn weapon(self) -> Option<WeaponKind> {
        match self {
            Self::Pistol => Some(WeaponKind::Pistol),
            Self::Shotgun => Some(WeaponKind::Shotgun),
            _ => None,
        }
    }
}

/// Réglages chargés depuis `assets/data/main.items.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct ItemCatalog {
    pub items: HashMap<ItemKind, ItemSpec>,
    pub slots: usize,
    pub max_slots: usize,
    pub satchel_slots: usize,
    pub starting_kit: Vec<Stack>,
    /// Deux exemplaires du premier donnent un exemplaire du second.
    pub recipe: (ItemKind, ItemKind),
    pub loot: HashMap<String, Vec<Loot>>,
    pub favor: Favor,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ItemSpec {
    pub stack: u32,
    /// Santé rendue.
    #[serde(default)]
    pub heal: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Loot {
    /// Absent : le conteneur est vide.
    pub stack: Option<Stack>,
    pub weight: f32,
}

/// Ajustement discret des conteneurs : bornes du coefficient, puis réserve jugée confortable.
#[derive(Clone, Debug, Deserialize)]
pub struct Favor {
    pub least: f32,
    pub most: f32,
    pub enough_ammunition: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    pub item: ItemKind,
    #[serde(default = "one")]
    pub count: u32,
    /// Balles chargées, ou coups restants du couteau.
    #[serde(default)]
    pub charge: u32,
}

fn one() -> u32 {
    1
}

#[derive(Component, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub slots: Vec<Option<Stack>>,
}

impl Inventory {
    pub fn new(slots: usize, kit: &[Stack], catalog: &ItemCatalog) -> Self {
        let mut inventory = Self {
            slots: vec![None; slots],
        };
        for stack in kit {
            if inventory.add(*stack, catalog).is_some() {
                error!("équipement de départ trop volumineux : {:?}", stack.item);
            }
        }
        inventory
    }

    /// Range un objet et renvoie ce qui n'a pas trouvé de place.
    pub fn add(&mut self, mut stack: Stack, catalog: &ItemCatalog) -> Option<Stack> {
        let limit = catalog.items.get(&stack.item).map_or(1, |spec| spec.stack);
        if limit > 1 {
            for slot in self.slots.iter_mut().flatten() {
                if slot.item == stack.item && slot.count < limit {
                    let moved = stack.count.min(limit - slot.count);
                    slot.count += moved;
                    stack.count -= moved;
                }
            }
        }
        for slot in self.slots.iter_mut().filter(|slot| slot.is_none()) {
            if stack.count == 0 {
                break;
            }
            let moved = stack.count.min(limit);
            *slot = Some(Stack {
                count: moved,
                ..stack
            });
            stack.count -= moved;
        }
        (stack.count > 0).then_some(stack)
    }

    pub fn count(&self, item: ItemKind) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|stack| stack.item == item)
            .map(|stack| stack.count)
            .sum()
    }

    /// Retire jusqu'à `wanted` exemplaires et renvoie le nombre obtenu.
    pub fn take(&mut self, item: ItemKind, wanted: u32) -> u32 {
        let mut missing = wanted;
        for slot in self.slots.iter_mut().rev() {
            if let Some(stack) = slot
                && stack.item == item
            {
                let moved = missing.min(stack.count);
                stack.count -= moved;
                missing -= moved;
                if stack.count == 0 {
                    *slot = None;
                }
            }
        }
        wanted - missing
    }

    pub fn find(&self, item: ItemKind) -> Option<&Stack> {
        self.slots.iter().flatten().find(|s| s.item == item)
    }

    pub fn find_mut(&mut self, item: ItemKind) -> Option<&mut Stack> {
        self.slots.iter_mut().flatten().find(|s| s.item == item)
    }

    fn get(&self, slot: u8) -> Option<Stack> {
        self.slots.get(usize::from(slot)).copied().flatten()
    }

    /// Arme suivante dans l'ordre des emplacements.
    pub fn next_weapon(&self, current: WeaponKind) -> Option<WeaponKind> {
        let held: Vec<_> = self
            .slots
            .iter()
            .flatten()
            .filter_map(|stack| stack.item.weapon())
            .collect();
        let at = held.iter().position(|kind| *kind == current)?;
        let next = held[(at + 1) % held.len()];
        (next != current).then_some(next)
    }

    /// Le petit soin s'il suffit, sinon le grand, sinon ce qui reste.
    pub fn best_heal(&self, missing: f32, catalog: &ItemCatalog) -> Option<ItemKind> {
        let mut heals: Vec<(ItemKind, f32)> = self
            .slots
            .iter()
            .flatten()
            .filter_map(|stack| Some((stack.item, catalog.items.get(&stack.item)?.heal)))
            .filter(|(_, heal)| *heal > 0.0)
            .collect();
        heals.sort_by(|a, b| a.1.total_cmp(&b.1));
        heals
            .iter()
            .find(|(_, heal)| *heal >= missing)
            .or(heals.last())
            .map(|(item, _)| *item)
    }
}

/// Coffre commun à toutes les salles sûres.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stash(pub Vec<Stack>);

impl Stash {
    fn add(&mut self, mut stack: Stack, catalog: &ItemCatalog) {
        let limit = catalog.items.get(&stack.item).map_or(1, |spec| spec.stack);
        for held in self.0.iter_mut().filter(|held| held.item == stack.item) {
            let moved = stack.count.min(limit.saturating_sub(held.count));
            held.count += moved;
            stack.count -= moved;
        }
        if stack.count > 0 {
            self.0.push(stack);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InventoryAction {
    /// Équipe une arme ou utilise un soin.
    Use(u8),
    Combine(u8, u8),
    /// Échange deux emplacements, ou réunit deux piles.
    Move(u8, u8),
    /// Pose l'objet au sol.
    Drop(u8),
    Store(u8),
    Withdraw(u16),
}

/// Geste d'un joueur dans son inventaire. Arrive par message, et non par `PlayerIntent`, parce
/// qu'il vise un emplacement précis et peut survenir pendant la pause.
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct InventoryRequest {
    pub player: PlayerId,
    pub action: InventoryAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    Full,
    WeaponInHand,
    Useless,
    HealthFull,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct InventoryRefused {
    pub player: PlayerId,
    pub reason: Refusal,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ItemUsed {
    pub player: PlayerId,
    pub item: ItemKind,
}

fn apply_requests(
    mut commands: Commands,
    catalog: Res<ItemCatalog>,
    weapons: Res<WeaponCatalog>,
    tuning: Res<PlayerTuning>,
    mut stash: ResMut<Stash>,
    mut ids: ResMut<NetIds>,
    chests: Query<&Transform, With<Chest>>,
    mut players: Query<(
        &PlayerId,
        &Transform,
        &mut Inventory,
        &mut Weapon,
        &mut Health,
        &Vitals,
    )>,
    mut requests: MessageReader<InventoryRequest>,
    mut refused: MessageWriter<InventoryRefused>,
    mut used: MessageWriter<ItemUsed>,
) {
    for request in requests.read() {
        let Some((id, transform, mut inventory, mut weapon, mut health, vitals)) = players
            .iter_mut()
            .find(|player| *player.0 == request.player)
        else {
            continue;
        };
        if vitals.is_dead() {
            continue;
        }
        let feet = tuning.body.feet(transform.translation);
        let at_chest = || {
            chests
                .iter()
                .any(|chest| within_reach(feet, chest.translation, 2.5))
        };
        let in_hand = |stack: Stack| stack.item.weapon() == Some(weapon.kind);
        let outcome = match request.action {
            InventoryAction::Use(slot) => inventory.get(slot).map_or(Ok(()), |stack| {
                let heal = catalog.items.get(&stack.item).map_or(0.0, |spec| spec.heal);
                if let Some(kind) = stack.item.weapon() {
                    if kind != weapon.kind && weapons.weapons.contains_key(&kind) {
                        *weapon = Weapon::new(kind, stack.charge);
                    }
                    Ok(())
                } else if heal <= 0.0 {
                    Err(Refusal::Useless)
                } else if health.current >= health.max {
                    Err(Refusal::HealthFull)
                } else {
                    health.heal(heal);
                    inventory.take(stack.item, 1);
                    used.write(ItemUsed {
                        player: *id,
                        item: stack.item,
                    });
                    Ok(())
                }
            }),
            InventoryAction::Combine(a, b) => combine(&mut inventory, a, b, &catalog),
            InventoryAction::Move(from, to) => {
                let (from, to) = (usize::from(from), usize::from(to));
                if from != to && from.max(to) < inventory.slots.len() {
                    let limit = |item| catalog.items.get(&item).map_or(1, |spec| spec.stack);
                    match (inventory.slots[from], inventory.slots[to]) {
                        (Some(a), Some(b)) if a.item == b.item && limit(a.item) > 1 => {
                            let total = a.count + b.count;
                            let kept = total.min(limit(a.item));
                            inventory.slots[to] = Some(Stack { count: kept, ..b });
                            inventory.slots[from] = (total > kept).then_some(Stack {
                                count: total - kept,
                                ..a
                            });
                        }
                        _ => inventory.slots.swap(from, to),
                    }
                }
                Ok(())
            }
            InventoryAction::Drop(slot) => match inventory.get(slot) {
                Some(stack) if in_hand(stack) => Err(Refusal::WeaponInHand),
                Some(stack) => {
                    inventory.slots[usize::from(slot)] = None;
                    commands.spawn((
                        Pickup(stack),
                        ids.allocate(),
                        Transform::from_translation(feet),
                        DespawnOnExit(crate::AppState::InGame),
                    ));
                    Ok(())
                }
                None => Ok(()),
            },
            InventoryAction::Store(slot) => match inventory.get(slot) {
                Some(stack) if in_hand(stack) => Err(Refusal::WeaponInHand),
                Some(stack) if at_chest() => {
                    inventory.slots[usize::from(slot)] = None;
                    stash.add(stack, &catalog);
                    Ok(())
                }
                _ => Ok(()),
            },
            InventoryAction::Withdraw(index) => {
                let index = usize::from(index);
                match stash.0.get(index).copied() {
                    Some(stack) if at_chest() => match inventory.add(stack, &catalog) {
                        None => {
                            stash.0.remove(index);
                            Ok(())
                        }
                        Some(rest) => {
                            stash.0[index] = rest;
                            Err(Refusal::Full)
                        }
                    },
                    _ => Ok(()),
                }
            }
        };
        if let Err(reason) = outcome {
            refused.write(InventoryRefused {
                player: *id,
                reason,
            });
        }
    }
}

fn combine(inventory: &mut Inventory, a: u8, b: u8, catalog: &ItemCatalog) -> Result<(), Refusal> {
    let (part, whole) = catalog.recipe;
    let (Some(first), Some(second)) = (inventory.get(a), inventory.get(b)) else {
        return Ok(());
    };
    let enough = if a == b { first.count >= 2 } else { true };
    if first.item != part || second.item != part || !enough {
        return Err(Refusal::Useless);
    }
    for slot in [a, b].map(usize::from) {
        if let Some(stack) = &mut inventory.slots[slot] {
            stack.count -= 1;
            if stack.count == 0 {
                inventory.slots[slot] = None;
            }
        }
    }
    let made = Stack {
        item: whole,
        count: 1,
        charge: 0,
    };
    if inventory.add(made, catalog).is_some() {
        // Les deux piles restent entamées : on rend ce qui a été pris.
        inventory.add(
            Stack {
                item: part,
                count: 2,
                charge: 0,
            },
            catalog,
        );
        return Err(Refusal::Full);
    }
    Ok(())
}

/// Tire le contenu d'un conteneur, en favorisant légèrement ce qui manque au joueur.
pub fn roll_loot(
    table: &[Loot],
    inventory: &Inventory,
    health: &Health,
    catalog: &ItemCatalog,
    rng: &mut impl Rng,
) -> Option<Stack> {
    let favor = &catalog.favor;
    let weights: Vec<f32> = table
        .iter()
        .map(|loot| {
            let Some(stack) = loot.stack else {
                return loot.weight;
            };
            let heal = catalog.items.get(&stack.item).map_or(0.0, |spec| spec.heal);
            let comfort = if heal > 0.0 {
                health.current / health.max
            } else {
                inventory.count(stack.item) as f32 / favor.enough_ammunition
            };
            loot.weight * favor.most.lerp(favor.least, comfort.clamp(0.0, 1.0))
        })
        .collect();
    let mut draw = rng.random::<f32>() * weights.iter().sum::<f32>();
    for (loot, weight) in table.iter().zip(&weights) {
        draw -= weight;
        if draw <= 0.0 {
            return loot.stack;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::GameRng;

    fn catalog() -> ItemCatalog {
        ron::from_str(include_str!("../../../../assets/data/main.items.ron")).unwrap()
    }

    fn stack(item: ItemKind, count: u32) -> Stack {
        Stack {
            item,
            count,
            charge: 0,
        }
    }

    #[test]
    fn stacks_fill_up_before_taking_a_new_slot() {
        let catalog = catalog();
        let limit = catalog.items[&ItemKind::PistolAmmo].stack;
        let mut inventory = Inventory::new(2, &[stack(ItemKind::PistolAmmo, limit - 1)], &catalog);
        assert_eq!(
            inventory.add(stack(ItemKind::PistolAmmo, 4), &catalog),
            None
        );
        assert_eq!(inventory.slots[0].unwrap().count, limit);
        assert_eq!(inventory.slots[1].unwrap().count, 3);
        let rest = inventory.add(stack(ItemKind::PistolAmmo, limit), &catalog);
        assert_eq!(rest.unwrap().count, 3);
        assert_eq!(inventory.take(ItemKind::PistolAmmo, 5), 5);
        assert_eq!(inventory.count(ItemKind::PistolAmmo), 2 * limit - 5);
    }

    #[test]
    fn two_bandages_make_a_kit_even_in_a_full_bag() {
        let catalog = catalog();
        let mut inventory = Inventory::new(2, &[], &catalog);
        inventory.slots = vec![
            Some(stack(ItemKind::Bandage, 1)),
            Some(stack(ItemKind::Bandage, 1)),
        ];
        combine(&mut inventory, 0, 1, &catalog).unwrap();
        assert_eq!(inventory.count(ItemKind::MedKit), 1);
        assert_eq!(inventory.count(ItemKind::Bandage), 0);
        assert_eq!(
            combine(&mut inventory, 0, 0, &catalog),
            Err(Refusal::Useless)
        );
    }

    #[test]
    fn a_failed_combination_loses_nothing() {
        let mut catalog = catalog();
        catalog.items.get_mut(&ItemKind::Bandage).unwrap().stack = 3;
        let mut inventory = Inventory::new(1, &[stack(ItemKind::Bandage, 3)], &catalog);
        assert_eq!(combine(&mut inventory, 0, 0, &catalog), Err(Refusal::Full));
        assert_eq!(inventory.count(ItemKind::Bandage), 3);
    }

    #[test]
    fn containers_favor_what_is_missing_within_bounds() {
        let catalog = catalog();
        let table = [
            Loot {
                stack: Some(stack(ItemKind::PistolAmmo, 4)),
                weight: 1.0,
            },
            Loot {
                stack: Some(stack(ItemKind::Bandage, 1)),
                weight: 1.0,
            },
        ];
        let share = |ammunition: u32, health: f32| {
            let mut rng = GameRng::from_seed(3);
            let inventory = Inventory::new(
                8,
                &[stack(ItemKind::PistolAmmo, ammunition.max(1))],
                &catalog,
            );
            let health = Health {
                current: health,
                max: 100.0,
            };
            (0..2000)
                .filter(|_| {
                    roll_loot(&table, &inventory, &health, &catalog, &mut rng)
                        .is_some_and(|s| s.item == ItemKind::PistolAmmo)
                })
                .count() as f32
                / 2000.0
        };
        let (poor, rich) = (share(1, 100.0), share(60, 10.0));
        assert!(poor > 0.6 && rich < 0.4, "{poor} contre {rich}");
        assert!(poor < 0.85 && rich > 0.15, "l'aide doit rester bornée");
    }
}
