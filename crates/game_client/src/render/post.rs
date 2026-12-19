//! Passe finale : contours, brouillard, ciel, trame, puis traduction des tons en couleurs.

use bevy::{
    anti_alias::smaa::{Smaa, SmaaPreset},
    camera::Hdr,
    core_pipeline::{
        fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin},
        prepass::DepthPrepass,
        tonemapping::{DebandDither, Tonemapping},
    },
    light::cluster::{ClusterConfig, ClusterZConfig, GlobalClusterSettings},
    prelude::*,
    render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType},
    shader::ShaderRef,
    transform::TransformSystems,
};

use super::{InkStyle, PaletteBlend, StyleAssets};

pub struct InkPostPlugin;

impl Plugin for InkPostPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FullscreenMaterialPlugin::<InkPost>::default())
            .add_systems(Update, bound_clusters)
            .add_systems(
                PostUpdate,
                update_ink_post
                    .after(TransformSystems::Propagate)
                    .run_if(resource_exists::<StyleAssets>),
            );
    }
}

/// À poser sur la caméra du monde.
#[derive(Component, Default)]
#[require(
    Camera3d,
    Camera = Camera { clear_color: ClearColorConfig::Custom(EMPTY), ..default() },
    Hdr,
    // Bevy ne l'ajoute sinon qu'une image plus tard, hors de portée de `bound_clusters`.
    ClusterConfig,
    Msaa = Msaa::Off,
    Tonemapping = Tonemapping::None,
    DebandDither = DebandDither::Disabled,
    // La profondeur d'abord : sans elle, les pièces cachées derrière un mur sont éclairées et
    // hachurées pour rien.
    DepthPrepass,
    Smaa = Smaa { preset: SmaaPreset::High },
    InkPost
)]
pub struct InkCamera;

/// Sans storage buffer, donc en WebGL2, la liste « quelles lampes dans quelle tuile » tient dans
/// 16 384 entrées. Au-delà, les dernières tuiles, en bas à droite, restent noires. Bevy ne réduit
/// alors sa grille qu'une image sur deux, d'où un clignotement : on la borne donc d'avance.
const SMALL_GRID_TILES: u32 = 512;

fn bound_clusters(
    limits: Option<Res<GlobalClusterSettings>>,
    mut cameras: Query<&mut ClusterConfig, Added<InkCamera>>,
) {
    if limits.is_none_or(|limits| limits.supports_storage_buffers) {
        return;
    }
    for mut config in &mut cameras {
        *config = ClusterConfig::FixedZ {
            total: SMALL_GRID_TILES,
            z_slices: 8,
            z_config: ClusterZConfig::default(),
            dynamic_resizing: false,
        };
    }
}

/// Profondeur nulle : rien n'a été dessiné ici, la passe finale y peint le ciel.
const EMPTY: Color = Color::LinearRgba(LinearRgba::new(2.0, 0.0, 0.0, 0.0));

/// Doit rester identique à `InkPost` dans `ink_post.wesl`.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default)]
#[extract_app(RenderApp)]
pub struct InkPost {
    survival: [Vec4; 4],
    monster: [Vec4; 4],
    /// xyz = axe, w = demi-tangente du champ de vision.
    camera_right: Vec4,
    camera_up: Vec4,
    camera_forward: Vec4,
    camera_position: Vec4,
    /// xyz = direction, w = cosinus du rayon.
    moon: Vec4,
    /// Début, fin, force, pixels par ligne de référence (1080).
    fog: Vec4,
    /// Épaisseur, irrégularité, distance des arêtes, trame.
    outline: Vec4,
    /// Origine de la tache (UV), avancement, douceur.
    stain: Vec4,
    /// Grain du papier, puis réserve.
    finish: Vec4,
}

impl FullscreenMaterial for InkPost {
    fn fragment_shader() -> ShaderRef {
        "shaders/ink_post.wesl".into()
    }
}

fn update_ink_post(
    assets: Res<StyleAssets>,
    styles: Res<Assets<InkStyle>>,
    blend: Res<PaletteBlend>,
    mut cameras: Query<(&Camera, &GlobalTransform, &Projection, &mut InkPost)>,
) {
    let Some(style) = styles.get(&assets.style) else {
        return;
    };
    for (camera, transform, projection, mut post) in &mut cameras {
        let Projection::Perspective(lens) = projection else {
            continue;
        };
        let size = camera.physical_viewport_size().unwrap_or(UVec2::ONE);
        let half_height = (lens.fov * 0.5).tan();
        let half_width = half_height * size.x as f32 / size.y.max(1) as f32;
        let pixel_scale = size.y as f32 / 1080.0;

        *post = InkPost {
            survival: style.survival.to_vec4s(),
            monster: style.monster.to_vec4s(),
            camera_right: transform.right().extend(half_width),
            camera_up: transform.up().extend(half_height),
            camera_forward: transform.forward().extend(0.0),
            camera_position: transform.translation().extend(1.0),
            moon: style
                .moon
                .direction()
                .extend(style.moon.radius_degrees.to_radians().cos()),
            fog: Vec4::new(
                style.fog.start,
                style.fog.end,
                style.fog.strength,
                pixel_scale,
            ),
            outline: Vec4::new(
                style.outline.width_pixels,
                style.outline.irregularity,
                style.outline.crease_distance,
                style.finish.halftone_pixels,
            ),
            stain: stain(&blend, camera, transform),
            finish: Vec4::new(style.finish.paper_grain, 0.0, 0.0, 0.0),
        };
    }
}

fn stain(blend: &PaletteBlend, camera: &Camera, transform: &GlobalTransform) -> Vec4 {
    // Hors champ, l'encre entre par le bord le plus proche du monstre.
    let origin = match camera.world_to_ndc(transform, blend.origin) {
        Some(ndc) if ndc.z > 0.0 => Vec2::new(ndc.x, -ndc.y) * 0.5 + 0.5,
        _ => Vec2::new(0.5, 1.2),
    }
    .clamp(Vec2::splat(-0.2), Vec2::splat(1.2));
    let softness = if blend.receding { 0.9 } else { 0.012 };
    // La tache doit être absente à 0 et couvrir tout l'écran à 1, quelle que soit sa douceur.
    let front = (-(softness + 0.3)).lerp(2.7 + softness, blend.value);
    Vec4::new(origin.x, origin.y, front, softness)
}

#[cfg(test)]
mod tests {
    use game_core::level::{BlockKind, LevelData};

    use super::*;

    #[test]
    fn no_level_can_overflow_the_small_grid() {
        const ENTRIES: u32 = 16_384;
        // Lampes torches, tir, explosion, et de la marge.
        const SPARE: usize = 8;
        for text in [
            include_str!("../../../../assets/levels/hospital.level.ron"),
            include_str!("../../../../assets/levels/street.level.ron"),
            include_str!("../../../../assets/levels/avenue.level.ron"),
        ] {
            let level: LevelData = ron::from_str(text).unwrap();
            let street = level
                .blocks
                .iter()
                .filter(|block| block.kind == BlockKind::StreetLamp);
            // Au pire, chaque lampe touche toutes les tuiles.
            let lights = (level.lamps.len() + street.count() + SPARE) as u32;
            assert!(lights * SMALL_GRID_TILES <= ENTRIES, "{}", level.name);
        }
    }
}
