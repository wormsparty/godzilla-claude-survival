//! Raccourci pour poser des formes encrées, avec des matériaux partagés.

use bevy::{
    camera::primitives::MeshAabb,
    ecs::system::SystemParam,
    platform::collections::{HashMap, hash_map::Entry},
    prelude::*,
};

use super::{InkMaterial, InkParams, InkStyle, StyleAssets, ink_material::HatchTexture};

/// Matériaux déjà créés, par clarté et lueur en millièmes, pour un décor ou une peau.
#[derive(Resource, Default)]
pub struct InkCache(HashMap<(i32, i32, bool), Handle<InkMaterial>>);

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
        self.material(brightness, glow, false)
    }

    /// Pour un maillage déformé par un squelette : hachures selon les UV, envers visible.
    pub fn skin(&mut self, brightness: f32, glow: f32) -> MeshMaterial3d<InkMaterial> {
        self.material(brightness, glow, true)
    }

    fn material(&mut self, brightness: f32, glow: f32, skin: bool) -> MeshMaterial3d<InkMaterial> {
        let [bright, lit] = [brightness, glow].map(|value| (value * 1000.0).round() as i32);
        let key = (bright, lit, skin);
        if let Some(found) = self.cache.0.get(&key) {
            return MeshMaterial3d(found.clone());
        }
        let Some(style) = self.styles.get(&self.assets.style) else {
            return MeshMaterial3d(Handle::default());
        };
        let params = InkParams::new(style, brightness).with_glow(glow);
        let mut material = if skin {
            params.with_uv_hatching().material(&self.hatch)
        } else {
            params.material(&self.hatch)
        };
        if skin {
            // Une veste ouverte montre son envers.
            material.base.cull_mode = None;
        }
        let handle = self.materials.add(material);
        self.cache.0.insert(key, handle.clone());
        MeshMaterial3d(handle)
    }

    pub fn cube(&mut self, size: Vec3) -> Mesh3d {
        Mesh3d(self.meshes.add(Cuboid::from_size(size)))
    }
}

/// Formes fixes fondues en peu de maillages, par secteur ou par objet.
///
/// Chaque vue d'ombre, six par lampe et une par cascade de la lune, redessine chaque entité : des
/// centaines de petites boîtes coûtaient plus cher que tout le reste de l'image. Clarté et lueur
/// passent dans la couleur des sommets, pour fondre aussi des matériaux différents.
#[derive(Default)]
pub struct InkBatch(HashMap<(AssetId<InkMaterial>, Sector), (MeshMaterial3d<InkMaterial>, Mesh)>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Sector {
    Near(IVec2),
    /// Sol, mer, plafond : à part, sinon le secteur de leur centre serait toujours à l'écran.
    Vast,
}

impl InkBatch {
    /// Assez petit pour écarter les pièces hors champ, assez grand pour regrouper un meuble.
    const SECTOR: f32 = 8.0;
    /// Demi-longueur au-delà de laquelle une forme déborde trop de son secteur.
    const VAST: f32 = 30.0;

    pub fn add(&mut self, ink: &MeshMaterial3d<InkMaterial>, size: Vec3, at: Transform) {
        self.add_mesh(ink, Cuboid::from_size(size).mesh().build(), at);
    }

    pub fn add_mesh(&mut self, ink: &MeshMaterial3d<InkMaterial>, mesh: Mesh, at: Transform) {
        let mut mesh = mesh.transformed_by(at);
        // Hachures en espace objet : les UV ne servent pas, et une forme sans UV ne se fondrait
        // pas avec les autres.
        mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
        let vast = mesh
            .get_aabb()
            .is_some_and(|bounds| bounds.half_extents.max_element() > Self::VAST);
        let sector = if vast {
            Sector::Vast
        } else {
            Sector::Near((at.translation.xz() / Self::SECTOR).floor().as_ivec2())
        };
        join(&mut self.0, (ink.0.id(), sector), ink, mesh);
    }

    /// Une entité par secteur.
    pub fn spawn(self, commands: &mut Commands, kit: &mut InkKit) {
        for (ink, mesh) in self.bake(kit, |sector| sector) {
            commands.spawn((Mesh3d(kit.meshes.add(mesh)), ink, Transform::default()));
        }
    }

    /// Un seul objet, donc sans découpe en secteurs.
    pub fn spawn_under(self, parent: &mut ChildSpawnerCommands, kit: &mut InkKit) {
        for (ink, mesh) in self.bake(kit, |_| Sector::Vast) {
            parent.spawn((Mesh3d(kit.meshes.add(mesh)), ink, Transform::default()));
        }
    }

    fn bake(
        self,
        kit: &mut InkKit,
        group: impl Fn(Sector) -> Sector,
    ) -> Vec<(MeshMaterial3d<InkMaterial>, Mesh)> {
        let plain = kit.ink(1.0, 0.0);
        let mut baked = HashMap::default();
        for ((id, sector), (_, mut mesh)) in self.0 {
            let (brightness, glow) = kit.materials.get(id).map_or((1.0, 0.0), |material| {
                let params = &material.extension.params;
                (params.brightness, params.glow)
            });
            let color = [brightness, glow, 0.0, 1.0];
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![color; mesh.count_vertices()]);
            join(&mut baked, (plain.0.id(), group(sector)), &plain, mesh);
        }
        baked.into_values().collect()
    }
}

fn join(
    groups: &mut HashMap<(AssetId<InkMaterial>, Sector), (MeshMaterial3d<InkMaterial>, Mesh)>,
    key: (AssetId<InkMaterial>, Sector),
    ink: &MeshMaterial3d<InkMaterial>,
    mesh: Mesh,
) {
    match groups.entry(key) {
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
