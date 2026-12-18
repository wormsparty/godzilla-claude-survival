//! Grands volumes du décor. Certains se brisent : la version intacte cède la place à une carcasse
//! préparée d'avance.

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::Shape;
use crate::{AppState, NetId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockKind {
    Building,
    /// Toit ou dalle suspendue.
    Slab,
    /// Muret de béton : abri solide.
    Barrier,
    Bus,
    Car,
    Van,
    /// Camion-citerne : explose quand il se brise.
    Tanker,
    StreetLamp,
}

impl BlockKind {
    /// Vrai si une attaque du monstre peut le réduire en carcasse.
    pub fn is_fragile(self) -> bool {
        matches!(self, Self::Car | Self::Van | Self::Tanker)
    }

    /// Part de la hauteur qui reste debout une fois brisé.
    pub fn wreck_height(self) -> f32 {
        match self {
            Self::Building => 0.1,
            _ => 0.35,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct BlockSpec {
    pub kind: BlockKind,
    pub at: Vec2,
    pub size: Vec3,
    /// Degrés.
    #[serde(default)]
    pub yaw: f32,
    /// Hauteur du dessous.
    #[serde(default)]
    pub base: f32,
    /// S'effondre à l'arrivée du monstre.
    #[serde(default)]
    pub falls: bool,
}

impl BlockSpec {
    pub fn shape(&self) -> Shape {
        Shape {
            center: Vec3::new(self.at.x, self.base + self.size.y / 2.0, self.at.y),
            size: self.size,
            yaw: self.yaw.to_radians(),
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub size: Vec3,
    pub falls: bool,
    pub broken: bool,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct BlockBroken {
    pub block: NetId,
    pub kind: BlockKind,
    /// Au sol, au centre du volume.
    pub at: Vec3,
}

fn body(size: Vec3) -> Collider {
    Collider::compound(vec![(
        Vec3::Y * size.y / 2.0,
        Quat::IDENTITY,
        Collider::cuboid(size.x, size.y, size.z),
    )])
}

pub(super) fn spawn(commands: &mut Commands, id: NetId, spec: &BlockSpec) {
    commands.spawn((
        Block {
            kind: spec.kind,
            size: spec.size,
            falls: spec.falls,
            broken: false,
        },
        id,
        RigidBody::Static,
        body(spec.size),
        Transform::from_xyz(spec.at.x, spec.base, spec.at.y)
            .with_rotation(Quat::from_rotation_y(spec.yaw.to_radians())),
        DespawnOnExit(AppState::InGame),
    ));
}

impl Block {
    /// Remplace le volume par sa carcasse. Sans effet la seconde fois.
    pub fn shatter(
        &mut self,
        entity: Entity,
        id: NetId,
        at: &Transform,
        commands: &mut Commands,
        broken: &mut MessageWriter<BlockBroken>,
    ) {
        if self.broken {
            return;
        }
        self.wreck(entity, commands);
        broken.write(BlockBroken {
            block: id,
            kind: self.kind,
            at: at.translation,
        });
    }

    /// Carcasse posée sans bruit ni annonce, pour reprendre une partie.
    pub fn wreck(&mut self, entity: Entity, commands: &mut Commands) {
        self.broken = true;
        commands.entity(entity).insert(body(Vec3::new(
            self.size.x,
            self.size.y * self.kind.wreck_height(),
            self.size.z,
        )));
    }

    /// Distance au sol entre ce point et l'emprise du volume.
    pub fn distance_to(&self, at: &Transform, point: Vec2) -> f32 {
        let local = at.rotation.inverse() * (Vec3::new(point.x, 0.0, point.y) - at.translation);
        (local.xz().abs() - self.size.xz() / 2.0)
            .max(Vec2::ZERO)
            .length()
    }
}
