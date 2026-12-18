//! Raccourci pour poser des formes encrées, avec des matériaux partagés.

use bevy::{
    ecs::system::SystemParam,
    platform::collections::{HashMap, hash_map::Entry},
    prelude::*,
};

use super::{InkMaterial, InkParams, InkStyle, StyleAssets, ink_material::HatchTexture};

/// Matériaux déjà créés, par clarté et lueur en millièmes.
#[derive(Resource, Default)]
pub struct InkCache(HashMap<(i32, i32), Handle<InkMaterial>>);

#[derive(SystemParam)]
pub struct InkKit<'w> {
    pub meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<InkMaterial>>,
    styles: Res<'w, Assets<InkStyle>>,
    assets: Res<'w, StyleAssets>,
    hatch: Res<'w, HatchTexture>,
    cache: ResMut<'w, InkCache>,
}

impl InkKit<'_> {
    pub fn style(&self) -> Option<&InkStyle> {
        self.styles.get(&self.assets.style)
    }

    /// Clarté propre de la surface, puis lumière ajoutée.
    pub fn ink(&mut self, brightness: f32, glow: f32) -> MeshMaterial3d<InkMaterial> {
        let key = [brightness, glow].map(|value| (value * 1000.0).round() as i32);
        if let Some(found) = self.cache.0.get(&(key[0], key[1])) {
            return MeshMaterial3d(found.clone());
        }
        let Some(style) = self.styles.get(&self.assets.style) else {
            return MeshMaterial3d(Handle::default());
        };
        let params = InkParams::new(style, brightness).with_glow(glow);
        let handle = self.materials.add(params.material(&self.hatch));
        self.cache.0.insert((key[0], key[1]), handle.clone());
        MeshMaterial3d(handle)
    }

    /// Pour un maillage déformé par un squelette : hachures selon les UV, envers visible.
    pub fn skin(&mut self, brightness: f32) -> MeshMaterial3d<InkMaterial> {
        let Some(style) = self.styles.get(&self.assets.style) else {
            return MeshMaterial3d(Handle::default());
        };
        let params = InkParams::new(style, brightness).with_uv_hatching();
        let mut material = params.material(&self.hatch);
        // Une veste ouverte montre son envers.
        material.base.cull_mode = None;
        MeshMaterial3d(self.materials.add(material))
    }

    pub fn cube(&mut self, size: Vec3) -> Mesh3d {
        Mesh3d(self.meshes.add(Cuboid::from_size(size)))
    }
}

/// Boîtes fixes fondues par matériau et par secteur.
///
/// Chaque lampe à ombres redessine six fois chaque entité : des centaines de petites boîtes
/// coûtaient plus cher que tout le reste de l'image.
#[derive(Default)]
pub struct InkBatch(HashMap<(AssetId<InkMaterial>, IVec2), (MeshMaterial3d<InkMaterial>, Mesh)>);

impl InkBatch {
    /// Assez petit pour écarter les pièces hors champ, assez grand pour regrouper un meuble.
    const SECTOR: f32 = 8.0;

    pub fn add(&mut self, ink: &MeshMaterial3d<InkMaterial>, size: Vec3, at: Transform) {
        self.add_mesh(ink, Cuboid::from_size(size).mesh().build(), at);
    }

    pub fn add_mesh(&mut self, ink: &MeshMaterial3d<InkMaterial>, mesh: Mesh, at: Transform) {
        let mesh = mesh.transformed_by(at);
        let sector = (at.translation.xz() / Self::SECTOR).floor().as_ivec2();
        match self.0.entry((ink.0.id(), sector)) {
            Entry::Vacant(entry) => {
                entry.insert((ink.clone(), mesh));
            }
            Entry::Occupied(mut entry) => {
                if let Err(error) = entry.get_mut().1.merge(&mesh) {
                    error!("décor incomplet : {error}");
                }
            }
        }
    }

    pub fn spawn(self, commands: &mut Commands, kit: &mut InkKit) {
        for (ink, mesh) in self.0.into_values() {
            commands.spawn((Mesh3d(kit.meshes.add(mesh)), ink, Transform::default()));
        }
    }

    pub fn spawn_under(self, parent: &mut ChildSpawnerCommands, kit: &mut InkKit) {
        for (ink, mesh) in self.0.into_values() {
            parent.spawn((Mesh3d(kit.meshes.add(mesh)), ink, Transform::default()));
        }
    }
}
