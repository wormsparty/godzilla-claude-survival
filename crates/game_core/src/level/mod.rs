//! Couches de collision, puis zones et salles sûres.

use avian3d::prelude::*;
use bevy::prelude::*;

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, _app: &mut App) {}
}

/// Couches de collision. Un collider sans couche déclarée appartient au décor.
#[derive(PhysicsLayer, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameLayer {
    #[default]
    World,
    Player,
    /// Ennemis et cibles.
    Hostile,
}
