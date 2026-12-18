//! Blessures de Ressac. Elles durent toute la partie, mais restent une petite part de sa santé.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize)]
pub struct HealthTuning {
    pub max: f32,
    /// Plafond de dégâts par apparition.
    pub per_appearance: f32,
    /// Plafond de toutes les apparitions avant le combat final.
    pub before_finale: f32,
}

/// Marque visible et définitive d'une blessure importante.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scar {
    BrokenCrest,
    BlindEye,
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wounds {
    pub total: f32,
    /// Dégâts de l'apparition en cours.
    pub current: f32,
    pub scars: Vec<Scar>,
}

impl Wounds {
    pub fn begin_appearance(&mut self) {
        self.current = 0.0;
    }

    /// Enregistre des dégâts et renvoie la part retenue sous les plafonds.
    pub fn inflict(&mut self, amount: f32, tuning: &HealthTuning) -> f32 {
        let room = (tuning.per_appearance - self.current).min(tuning.before_finale - self.total);
        let kept = amount.clamp(0.0, room.max(0.0));
        self.current += kept;
        self.total += kept;
        kept
    }

    pub fn is_capped(&self, tuning: &HealthTuning) -> bool {
        self.current >= tuning.per_appearance || self.total >= tuning.before_finale
    }

    pub fn mark(&mut self, scar: Scar) {
        if !self.scars.contains(&scar) {
            self.scars.push(scar);
        }
    }

    /// Santé à l'ouverture du combat final.
    pub fn health_left(&self, tuning: &HealthTuning) -> f32 {
        tuning.max - self.total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_never_passes_the_caps() {
        let tuning = HealthTuning {
            max: 10_000.0,
            per_appearance: 500.0,
            before_finale: 2_000.0,
        };
        let mut wounds = Wounds::default();
        for appearance in 1..=8 {
            wounds.begin_appearance();
            let expected = if appearance <= 4 { 300.0 } else { 0.0 };
            assert_eq!(wounds.inflict(300.0, &tuning), expected);
            wounds.inflict(9_999.0, &tuning);
            assert!(wounds.current <= 500.0);
            assert!(wounds.is_capped(&tuning));
            assert_eq!(wounds.total, (500.0 * appearance as f32).min(2_000.0));
        }
        assert!(wounds.health_left(&tuning) >= 8_000.0);
        assert_eq!(wounds.inflict(-50.0, &tuning), 0.0);
    }
}
