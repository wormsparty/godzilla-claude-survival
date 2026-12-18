//! Joueurs et intentions. La simulation ne lit que `PlayerIntent`, jamais les périphériques.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, _app: &mut App) {}
}

/// Identifiant stable d'un joueur. Aucun système ne doit supposer qu'il n'y en a qu'un.
#[derive(
    Component, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct PlayerId(pub u8);

/// Ce que le joueur veut faire pendant ce pas de simulation.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerIntent {
    /// Déplacement voulu dans le plan horizontal du monde, longueur 0 à 1.
    pub movement: Vec2,
    /// Direction de visée dans le monde.
    pub aim_direction: Vec3,
    pub aiming: bool,
    pub firing: bool,
    pub sprinting: bool,
}

impl Default for PlayerIntent {
    fn default() -> Self {
        Self {
            movement: Vec2::ZERO,
            aim_direction: Vec3::NEG_Z,
            aiming: false,
            firing: false,
            sprinting: false,
        }
    }
}
