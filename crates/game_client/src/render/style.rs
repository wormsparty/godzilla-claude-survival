//! Réglages du style, chargés depuis `assets/data/main.style.ron`.

use bevy::{prelude::*, reflect::TypePath};
use serde::{Deserialize, Deserializer, de::Error};

#[derive(Asset, TypePath, Clone, Debug, Deserialize)]
pub struct InkStyle {
    pub survival: Palette,
    pub monster: Palette,
    pub blend_in_seconds: f32,
    pub blend_out_seconds: f32,
    pub tones: Tones,
    pub hatch: Hatch,
    pub outline: Outline,
    pub fog: Fog,
    pub finish: Finish,
    pub moon: Moon,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Palette {
    #[serde(deserialize_with = "hex_color")]
    pub ink: LinearRgba,
    #[serde(deserialize_with = "hex_color")]
    pub shade: LinearRgba,
    #[serde(deserialize_with = "hex_color")]
    pub ambience: LinearRgba,
    #[serde(deserialize_with = "hex_color")]
    pub light: LinearRgba,
}

impl Palette {
    pub fn to_vec4s(self) -> [Vec4; 4] {
        [self.ink, self.shade, self.ambience, self.light].map(|c| c.to_vec4())
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Tones {
    pub bands: Vec3,
    pub hatch_width: f32,
    pub ambient: f32,
    pub sky_ambient: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Hatch {
    pub tile_pixels: f32,
    pub angle_degrees: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Outline {
    pub width_pixels: f32,
    pub irregularity: f32,
    pub crease_distance: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Fog {
    pub start: f32,
    pub end: f32,
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Finish {
    pub halftone_pixels: f32,
    pub paper_grain: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Moon {
    pub azimuth_degrees: f32,
    pub elevation_degrees: f32,
    pub radius_degrees: f32,
}

impl Moon {
    /// Direction vers la lune. Azimut 0 = -Z, positif vers +X.
    pub fn direction(&self) -> Vec3 {
        let (azimuth, elevation) = (
            self.azimuth_degrees.to_radians(),
            self.elevation_degrees.to_radians(),
        );
        Vec3::new(
            azimuth.sin() * elevation.cos(),
            elevation.sin(),
            -azimuth.cos() * elevation.cos(),
        )
    }
}

fn hex_color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<LinearRgba, D::Error> {
    let text = String::deserialize(deserializer)?;
    Srgba::hex(&text)
        .map(LinearRgba::from)
        .map_err(|error| D::Error::custom(format!("couleur « {text} » invalide : {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIPPED: &str = include_str!("../../../../assets/data/main.style.ron");

    #[test]
    fn shipped_style_is_valid() {
        let style: InkStyle = ron::from_str(SHIPPED).unwrap();
        let b = style.tones.bands;
        assert!(0.0 < b.x && b.x < b.y && b.y < b.z);
        assert!((0.3..=0.6).contains(&style.blend_in_seconds));
        assert!((6.0..=10.0).contains(&style.blend_out_seconds));
    }

    #[test]
    fn every_palette_goes_from_dark_to_light() {
        let style: InkStyle = ron::from_str(SHIPPED).unwrap();
        for palette in [style.survival, style.monster] {
            let l = [palette.ink, palette.shade, palette.ambience, palette.light]
                .map(|c| c.luminance());
            assert!(l.is_sorted(), "luminances : {l:?}");
        }
    }
}
