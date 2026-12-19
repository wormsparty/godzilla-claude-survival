//! Matériau encré : lumière découpée en bandes, hachures ancrées à la surface.

use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

use super::{InkStyle, hatching};

pub type InkMaterial = ExtendedMaterial<StandardMaterial, InkExtension>;

pub struct InkMaterialPlugin;

impl Plugin for InkMaterialPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<InkMaterial>::default())
            .add_systems(Startup, create_hatch_texture);
    }
}

#[derive(Resource)]
pub struct HatchTexture(pub Handle<Image>);

fn create_hatch_texture(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(HatchTexture(images.add(hatching::hatch_texture())));
}

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub struct InkExtension {
    #[uniform(100)]
    pub params: InkParams,
    #[texture(101)]
    #[sampler(102)]
    pub hatch: Handle<Image>,
}

#[derive(ShaderType, Reflect, Clone, Copy, Debug, Default)]
pub struct InkParams {
    /// Luminosités séparant les quatre tons.
    pub bands: Vec3,
    pub hatch_width: f32,
    /// Direction des traits (cosinus, sinus).
    pub hatch_direction: Vec2,
    pub hatch_tile_pixels: f32,
    pub ambient: f32,
    pub sky_ambient: f32,
    /// Clarté propre de la surface : sous 1 elle tombe plus vite dans l'encre.
    pub brightness: f32,
    /// Luminosité ajoutée, pour une fenêtre allumée ou une branchie.
    pub glow: f32,
    /// 1 = hachures selon les UV (personnages), 0 = triplanaire en espace objet (décors).
    pub hatch_from_uv: f32,
}

impl InkParams {
    pub fn new(style: &InkStyle, brightness: f32) -> Self {
        let (sin, cos) = style.hatch.angle_degrees.to_radians().sin_cos();
        Self {
            bands: style.tones.bands,
            hatch_width: style.tones.hatch_width,
            hatch_direction: Vec2::new(cos, sin),
            hatch_tile_pixels: style.hatch.tile_pixels,
            ambient: style.tones.ambient,
            sky_ambient: style.tones.sky_ambient,
            brightness,
            glow: 0.0,
            hatch_from_uv: 0.0,
        }
    }

    pub fn with_glow(mut self, glow: f32) -> Self {
        self.glow = glow;
        self
    }

    /// Pour les maillages déformés par un squelette : les traits suivent la peau.
    pub fn with_uv_hatching(mut self) -> Self {
        self.hatch_from_uv = 1.0;
        self
    }

    pub fn material(self, hatch: &HatchTexture) -> InkMaterial {
        ExtendedMaterial {
            base: StandardMaterial::default(),
            extension: InkExtension {
                params: self,
                hatch: hatch.0.clone(),
            },
        }
    }
}

impl MaterialExtension for InkExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/ink_material.wesl".into()
    }

    fn enable_prepass() -> bool {
        // Profondeur seule, voir `DepthPrepass` dans `post.rs`. Celle que lit `InkPost`, avec la
        // normale, reste écrite par la passe principale.
        true
    }
}
