//! Définition réduite : la 3D est dessinée dans une image, agrandie sous l'interface.

use bevy::{
    camera::{ImageRenderTarget, RenderTarget},
    prelude::*,
    render::render_resource::TextureFormat,
    window::{PrimaryWindow, WindowRef},
};

use super::InkCamera;
use crate::settings::{Settings, fraction};

pub struct ScalePlugin;

impl Plugin for ScalePlugin {
    fn build(&self, app: &mut App) {
        // Avant `PostUpdate`, où la caméra mesure sa cible.
        app.add_systems(Last, fit_resolution);
    }
}

/// Caméra et image plein écran qui montrent le rendu réduit.
#[derive(Component)]
struct Enlarged;

fn fit_resolution(
    mut commands: Commands,
    settings: Res<Settings>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut cameras: Query<&mut RenderTarget, With<InkCamera>>,
    enlarged: Query<Entity, With<Enlarged>>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let scale = fraction(settings.resolution);
    let Some(mut target) = cameras.iter_mut().next().filter(|_| scale < 1.0) else {
        for mut target in &mut cameras {
            if target.as_image().is_some() {
                *target = RenderTarget::Window(WindowRef::Primary);
            }
        }
        for entity in &enlarged {
            commands.entity(entity).despawn();
        }
        return;
    };
    let size = (window.physical_size().as_vec2() * scale)
        .round()
        .as_uvec2()
        .max(UVec2::ONE);
    let current = target.as_image().and_then(|handle| images.get(handle));
    if current.is_some_and(|image| image.size() == size) && !enlarged.is_empty() {
        return;
    }
    let image = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    *target = RenderTarget::Image(ImageRenderTarget {
        handle: image.clone(),
        // La taille logique reste celle de la fenêtre : le viseur en dépend.
        scale_factor: window.scale_factor() * scale,
    });
    for entity in &enlarged {
        commands.entity(entity).despawn();
    }
    commands.spawn((Enlarged, Camera2d));
    commands.spawn((
        Enlarged,
        ImageNode::new(image),
        GlobalZIndex(-100),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
    ));
}
