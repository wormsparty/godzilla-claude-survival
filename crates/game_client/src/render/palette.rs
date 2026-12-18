//! Bascule entre la palette de survie et celle du monstre.

use bevy::prelude::*;
use game_core::{AppState, monster::MonsterPhase};

use super::{InkStyle, StyleAssets};

pub struct PalettePlugin;

impl Plugin for PalettePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PaletteBlend>().add_systems(
            Update,
            follow_monster_phase.run_if(in_state(AppState::InGame)),
        );
    }
}

/// Mélange global des palettes : 0 = survie, 1 = monstre. Lu par le rendu et l'interface.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct PaletteBlend {
    pub value: f32,
    /// Vrai quand la palette du monstre se retire : elle sèche au lieu de se répandre.
    pub receding: bool,
    /// Point du monde d'où l'encre se répand.
    pub origin: Vec3,
    /// Valeur figée par les outils de debug.
    pub locked: Option<f32>,
}

impl PaletteBlend {
    fn advance(&mut self, monster_present: bool, style: &InkStyle, dt: f32) {
        if let Some(value) = self.locked {
            self.value = value;
            return;
        }
        self.receding = !monster_present;
        self.value = if monster_present {
            self.value + dt / style.blend_in_seconds
        } else {
            self.value - dt / style.blend_out_seconds
        }
        .clamp(0.0, 1.0);
    }
}

fn follow_monster_phase(
    phase: Res<MonsterPhase>,
    time: Res<Time>,
    assets: Res<StyleAssets>,
    styles: Res<Assets<InkStyle>>,
    mut blend: ResMut<PaletteBlend>,
) {
    if let Some(style) = styles.get(&assets.style) {
        blend.advance(phase.is_present(), style, time.delta_secs());
    }
}
