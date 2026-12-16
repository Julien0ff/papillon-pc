//! Dégradés « mesh » de Papillon (`utils/generative.ts`), calculés sans dépendre de la carte graphique.

use gpui::RenderImage;
use image::{Frame, RgbaImage};
use papillon_core::color::Rgb;
use std::sync::Arc;

/// Même générateur que Papillon : une graine donne toujours le même dessin.
fn mulberry32(mut seed: u32) -> impl FnMut() -> f32 {
    move || {
        seed = seed.wrapping_add(0x6D2B79F5);
        let mut t = (seed ^ (seed >> 15)).wrapping_mul(1 | seed);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f32 / 4294967296.0
    }
}

/// Pixels BGRA, l'ordre attendu par GPUI.
pub fn pixels(colors: &[Rgb], seed: u32, width: u32, height: u32) -> Vec<u8> {
    let colors = if colors.is_empty() { &[Rgb(0x29947A)] } else { colors };
    let colors: Vec<[f32; 3]> = colors.iter().map(|c| c.channels().map(f32::from)).collect();
    let mut random = mulberry32(seed);
    let (w, h) = (width as f32, height as f32);
    let unit = w.max(h);
    let sigma = unit / 8.0;
    let blobs: Vec<_> = (0..colors.len() * 2)
        .chain(colors.len() * 2..4)
        .map(|i| (colors[i % colors.len()], random() * w, random() * h, unit * (0.15 + random() * 0.25)))
        .collect();

    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (x, y) = (x as f32, y as f32);
            let along = (x * w + y * h) / (w * w + h * h) * (colors.len() - 1) as f32;
            let i = (along as usize).min(colors.len().saturating_sub(2));
            let (a, b) = (colors[i], colors[(i + 1).min(colors.len() - 1)]);
            let mut p: [f32; 3] = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * (along - i as f32));
            for (color, cx, cy, radius) in &blobs {
                let distance = (x - cx).hypot(y - cy);
                // Bord d'un disque flouté, approché par une courbe logistique
                let cover = 1.0 / (1.0 + ((distance - radius) / sigma * 1.7).exp());
                p = std::array::from_fn(|c| p[c] + (color[c] - p[c]) * cover);
            }
            out.extend([p[2], p[1], p[0]].map(|v| v.round() as u8));
            out.push(255);
        }
    }
    out
}

pub fn render(colors: &[Rgb], seed: u32, width: u32, height: u32) -> Arc<RenderImage> {
    let buffer = RgbaImage::from_raw(width, height, pixels(colors, seed, width, height)).expect("taille exacte");
    Arc::new(RenderImage::new(vec![Frame::new(buffer)]))
}
