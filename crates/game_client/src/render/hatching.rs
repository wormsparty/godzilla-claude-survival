//! Génération des hachures.
//!
//! C'est une « tonal art map » repliée dans une seule texture : chaque pixel contient le rang du
//! premier ton qui le couvre d'encre. Les valeurs sont égalisées, donc garder les pixels
//! au-dessus de `1 - d` noircit exactement une fraction `d` de la surface.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use rand::{Rng, SeedableRng};
use rand_pcg::Pcg32;

const SIZE: usize = 512;
const STROKES: usize = 420;

pub fn hatch_texture() -> Image {
    let levels = mip_chain(&equalize(&draw_strokes()));
    let mut image = Image::new_uninit(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = levels.len() as u32;
    image.data = Some(levels.concat());
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

/// Traits presque horizontaux, répétables dans les deux axes. Les premiers tracés dominent.
fn draw_strokes() -> Vec<f32> {
    let mut rng = Pcg32::seed_from_u64(0x1_4B5);
    let mut pixels = vec![0.0f32; SIZE * SIZE];
    for index in 0..STROKES {
        let priority = 1.0 - index as f32 / STROKES as f32;
        let length = rng.random_range(0.35..0.95) * SIZE as f32;
        let half_width = rng.random_range(1.6..3.4f32);
        let (x0, slope) = (
            rng.random_range(0.0..SIZE as f32),
            rng.random_range(-0.035..0.035f32),
        );
        // Positions bien réparties pour que les traits ne s'agglutinent pas (suite du nombre d'or).
        let y0 = (index as f32 * 0.618_034).fract() * SIZE as f32 + rng.random_range(-2.0..2.0);
        let (bend, wobble) = (
            rng.random_range(-5.0..5.0f32),
            rng.random_range(0.0..std::f32::consts::TAU),
        );
        for step in 0..length as usize {
            let t = step as f32 / length;
            let y = y0
                + slope * step as f32
                + bend * (t * std::f32::consts::PI).sin()
                + 0.7 * (t * 23.0 + wobble).sin();
            // Le trait s'épaissit vite puis s'effile, comme une plume qu'on relève.
            let pressure = (t * 9.0).min(1.0) * (1.0 - t).powf(0.45);
            let width = half_width * pressure;
            let x = (x0 as usize + step) % SIZE;
            for row in (y - width - 1.0).floor() as i32..=(y + width + 1.0).ceil() as i32 {
                let coverage = (width + 0.5 - (row as f32 - y).abs()).clamp(0.0, 1.0);
                let pixel = &mut pixels[row.rem_euclid(SIZE as i32) as usize * SIZE + x];
                *pixel = pixel.max(priority * coverage);
            }
        }
    }
    pixels
}

/// Remplace chaque valeur par son rang, entre 0 et 1.
fn equalize(pixels: &[f32]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..pixels.len()).collect();
    order.sort_by(|&a, &b| pixels[a].total_cmp(&pixels[b]));
    let mut ranked = vec![0.0; pixels.len()];
    for (rank, index) in order.into_iter().enumerate() {
        ranked[index] = rank as f32 / (pixels.len() - 1) as f32;
    }
    ranked
}

fn mip_chain(base: &[f32]) -> Vec<Vec<u8>> {
    let to_bytes = |level: &[f32]| level.iter().map(|v| (v * 255.0).round() as u8).collect();
    let mut levels = vec![to_bytes(base)];
    let (mut current, mut size) = (base.to_vec(), SIZE);
    while size > 1 {
        let half = size / 2;
        current = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let row = y * size + x;
                (current[row] + current[row + 1] + current[row + size] + current[row + size + 1])
                    / 4.0
            })
            .collect();
        size = half;
        levels.push(to_bytes(&current));
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_gives_the_requested_coverage() {
        let ranked = equalize(&draw_strokes());
        for darkness in [0.1, 0.35, 0.7] {
            let inked = ranked.iter().filter(|v| **v > 1.0 - darkness).count();
            let coverage = inked as f32 / ranked.len() as f32;
            assert!(
                (coverage - darkness).abs() < 0.01,
                "{darkness} -> {coverage}"
            );
        }
    }

    #[test]
    fn mip_chain_is_complete() {
        let image = hatch_texture();
        let expected: usize = (0..10).map(|i| (SIZE >> i).pow(2)).sum();
        assert_eq!(image.texture_descriptor.mip_level_count, 10);
        assert_eq!(image.data.unwrap().len(), expected);
    }
}
