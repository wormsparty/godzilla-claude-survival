//! Posture de Ressac. La simulation en tire les volumes touchables, l'affichage ses articulations :
//! les deux voient donc toujours le même corps.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Le haut du corps bascule autour du bassin. Repère du corps : face à +Z, pieds à l'origine.
const PELVIS: Vec3 = Vec3::new(0.0, 20.0, -9.0);
/// Inclinaison du buste à `bow` = 1 : la gueule frôle alors la rue.
const DEEPEST_BOW: f32 = 0.5;
/// Articulations de l'épaule et longueur du bras, pour un côté.
const SHOULDER: Vec3 = Vec3::new(5.5, 38.0, 1.5);
pub const UPPER_ARM: f32 = 14.0;
pub const FOREARM: f32 = 29.0;
/// Là où se posent les mains au repos.
pub const HAND_REST: Vec3 = Vec3::new(13.0, 0.0, 18.0);

/// Côtés du corps, dans l'ordre de `Stance::hands`.
pub const SIDES: [f32; 2] = [-1.0, 1.0];

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stance {
    pub at: Vec3,
    /// Orientation autour de la verticale, en radians. 0 = face à +Z.
    pub yaw: f32,
    /// 0 = dressé, 1 = tête au ras du sol.
    pub bow: f32,
    /// Ouverture des branchies, 0 à 1.
    pub gills: f32,
    /// Paumes, dans le monde.
    pub hands: [Vec3; 2],
}

impl Stance {
    pub fn standing(at: Vec3, yaw: f32) -> Self {
        let mut stance = Self {
            at,
            yaw,
            bow: 0.0,
            gills: 0.0,
            hands: [Vec3::ZERO; 2],
        };
        stance.hands = [0, 1].map(|hand| stance.hand_rest(hand));
        stance
    }

    pub fn body(&self) -> Transform {
        Transform::from_translation(self.at).with_rotation(Quat::from_rotation_y(self.yaw))
    }

    /// Repère du buste, des bras et de la tête, dans les mêmes coordonnées que le corps.
    pub fn torso(&self) -> Transform {
        let bend = Transform::from_translation(PELVIS)
            .with_rotation(Quat::from_rotation_x(self.bow * DEEPEST_BOW));
        self.body() * bend * Transform::from_translation(-PELVIS)
    }

    pub fn shoulder(&self, hand: usize) -> Vec3 {
        self.torso() * with_side(SHOULDER, hand)
    }

    /// Coude d'un bras dont la paume est imposée. Il pointe vers le haut et l'extérieur.
    pub fn elbow(&self, hand: usize) -> Vec3 {
        let (shoulder, palm) = (self.shoulder(hand), self.hands[hand]);
        let path = palm - shoulder;
        let length = path.length().max(0.01);
        let along = path / length;
        let total = UPPER_ARM + FOREARM;
        if length >= total {
            return shoulder + path * (UPPER_ARM / total);
        }
        let near = ((UPPER_ARM.powi(2) - FOREARM.powi(2) + length * length) / (2.0 * length))
            .clamp(-UPPER_ARM, UPPER_ARM);
        let rise = (UPPER_ARM.powi(2) - near * near).sqrt();
        let pole = self.body().rotation * with_side(Vec3::new(1.0, 0.75, -0.6), hand);
        let out = (pole - along * pole.dot(along)).normalize_or(Vec3::Y);
        shoulder + along * near + out * rise
    }

    pub fn hand_rest(&self, hand: usize) -> Vec3 {
        (self.body() * with_side(HAND_REST, hand)).with_y(self.at.y.min(0.0))
    }

    /// Centre de l'éventail de branchies d'un côté du cou.
    pub fn gill(&self, hand: usize) -> Vec3 {
        let reach = 3.6 + 3.2 * self.gills;
        self.torso() * with_side(Vec3::new(reach, 35.5, 8.0), hand)
    }

    pub fn mouth(&self) -> Vec3 {
        self.torso() * Vec3::new(0.0, 25.0, 27.0)
    }
}

pub fn with_side(point: Vec3, hand: usize) -> Vec3 {
    Vec3::new(point.x * SIDES[hand.min(1)], point.y, point.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arms_keep_their_length_within_reach() {
        let mut stance = Stance::standing(Vec3::new(3.0, -4.0, -99.0), 0.1);
        for bow in [0.0, 0.5, 1.0] {
            stance.bow = bow;
            for (hand, target) in [
                (0, Vec3::new(-4.0, 0.0, -78.0)),
                (1, Vec3::new(8.0, 20.0, -70.0)),
            ] {
                stance.hands[hand] = target;
                let elbow = stance.elbow(hand);
                assert!((elbow.distance(stance.shoulder(hand)) - UPPER_ARM).abs() < 0.1);
                assert!((elbow.distance(target) - FOREARM).abs() < 0.1);
            }
        }
    }

    #[test]
    fn bowing_brings_the_mouth_down_to_the_street() {
        let mut stance = Stance::standing(Vec3::ZERO, 0.0);
        assert!(stance.mouth().y > 20.0);
        stance.bow = 1.0;
        let mouth = stance.mouth();
        assert!((3.0..12.0).contains(&mouth.y), "gueule en {mouth}");
        assert!(mouth.z > 15.0);
    }
}
