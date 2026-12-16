//! Le paysage de la journée : ciel selon l'heure, soleil ou lune, montagnes dans la brume et sapins.
//!
//! Ses couleurs ne dépendent que de l'heure et du thème, jamais de la couleur principale choisie.

use crate::{Theme, alpha, hsla};
use gpui::{
    Background, Bounds, IntoElement, ParentElement, PathBuilder, Pixels, Styled, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, px, size,
};
use papillon_core::color::{Rgb, daylight, sky};

/// Un relief : hauteur moyenne depuis le bas, vagues (longueur, hauteur, décalage), teinte, brume et sapins.
struct Ridge {
    height: f32,
    waves: [(f32, f32, f32); 3],
    color: Rgb,
    haze: f32,
    /// Taille des sapins. 0 : aucun.
    trees: f32,
}

const RIDGES: [Ridge; 5] = [
    Ridge {
        height: 262.0,
        waves: [(760.0, 30.0, 0.4), (290.0, 17.0, 1.9), (97.0, 6.0, 0.7)],
        color: Rgb(0x4A7DB0),
        haze: 0.5,
        trees: 0.0,
    },
    Ridge {
        height: 212.0,
        waves: [(930.0, 34.0, 2.6), (340.0, 15.0, 0.3), (120.0, 5.0, 2.2)],
        color: Rgb(0x38709A),
        haze: 0.32,
        trees: 0.0,
    },
    Ridge {
        height: 160.0,
        waves: [(680.0, 24.0, 4.1), (260.0, 9.0, 1.1), (88.0, 3.0, 0.2)],
        color: Rgb(0x2B6A7C),
        haze: 0.16,
        trees: 15.0,
    },
    Ridge {
        height: 112.0,
        waves: [(840.0, 20.0, 5.3), (310.0, 8.0, 2.8), (110.0, 2.0, 1.4)],
        color: Rgb(0x1F5B60),
        haze: 0.05,
        trees: 25.0,
    },
    Ridge {
        height: 66.0,
        waves: [(1100.0, 13.0, 1.2), (420.0, 5.0, 0.6), (150.0, 1.5, 3.0)],
        color: Rgb(0x16454A),
        haze: 0.0,
        trees: 0.0,
    },
];

const NIGHT: Rgb = Rgb(0x081226);

fn dim(c: Rgb, hour: f32, dark: bool) -> Rgb {
    let c = c.mix(NIGHT, (1.0 - daylight(hour)) * 0.62);
    if dark { c.mix(NIGHT, 0.28) } else { c }
}

fn horizon(hour: f32) -> Rgb {
    sky(hour).1
}

/// Teinte d'un relief, plus proche du ciel quand il est loin.
fn tint(ridge: &Ridge, hour: f32, dark: bool) -> Rgb {
    dim(ridge.color, hour, dark).mix(horizon(hour), ridge.haze)
}

/// Couleur du premier plan, sous les commandes écrites en blanc.
pub fn foreground(hour: f32, dark: bool) -> Rgb {
    tint(&RIDGES[RIDGES.len() - 1], hour, dark)
}

/// Nombre entre 0 et 1, toujours le même pour un même rang.
fn scatter(i: usize) -> f32 {
    let x = (i as f32 * 12.9898).sin() * 43758.547;
    x - x.floor()
}

fn top(ridge: &Ridge, x: f32) -> f32 {
    let wave = |(length, height, shift): (f32, f32, f32)| (x / length * std::f32::consts::TAU + shift).sin() * height;
    ridge.height + ridge.waves.into_iter().map(wave).sum::<f32>()
}

fn relief(ridge: &Ridge, b: Bounds<Pixels>, radius: f32) -> Option<gpui::Path> {
    let width = f32::from(b.size.width);
    let at = |x: f32, up: f32| point(b.left() + px(x), b.bottom() - px(up));
    let mut path = PathBuilder::fill();
    path.move_to(at(0.0, top(ridge, 0.0)));
    if ridge.trees > 0.0 {
        let (mut x, mut i) = (0.0, 0);
        while x < width {
            // Des bosquets séparés par des clairières, avec des sapins de tailles inégales
            let wood = (x / 190.0 + ridge.height).sin() + (x / 71.0).sin() * 0.5;
            let step = ridge.trees * (0.34 + 0.3 * scatter(i));
            let next = (x + step).min(width);
            if wood > -0.35 {
                let tall = ridge.trees * (0.65 + 0.75 * scatter(i + 500)) * (wood + 0.6).clamp(0.35, 1.0);
                let (mid, base) = ((x + next) / 2.0, top(ridge, (x + next) / 2.0));
                path.line_to(at(mid - step * 0.22, base + tall * 0.45));
                path.line_to(at(mid, base + tall));
                path.line_to(at(mid + step * 0.22, base + tall * 0.45));
            }
            path.line_to(at(next, top(ridge, next)));
            (x, i) = (next, i + 1);
        }
    } else {
        let steps = (width / 12.0).ceil().max(1.0) as usize;
        (1..=steps).for_each(|i| {
            let x = width * i as f32 / steps as f32;
            path.line_to(at(x, top(ridge, x)));
        });
    }
    // GPUI ne découpe pas un dessin selon l'arrondi de son parent : le relief arrondit lui-même ses coins
    path.line_to(at(width, radius));
    path.curve_to(at(width - radius, 0.0), at(width, 0.0));
    path.line_to(at(radius, 0.0));
    path.curve_to(at(0.0, radius), at(0.0, 0.0));
    path.close();
    path.build().ok()
}

fn disc(window: &mut Window, center: gpui::Point<Pixels>, radius: f32, color: impl Into<Background>) {
    let area = Bounds::new(center - point(px(radius), px(radius)), size(px(radius * 2.0), px(radius * 2.0)));
    window.paint_quad(fill(area, color).corner_radii(px(radius)));
}

/// Nuage à fond plat, fait de quelques bosses.
fn cloud(window: &mut Window, left: Pixels, base: Pixels, scale: f32, strength: f32) {
    let at = |x: f32, up: f32| point(left + px(x * scale), base - px(up * scale));
    let mut path = PathBuilder::fill();
    path.move_to(at(0.0, 0.0));
    path.cubic_bezier_to(at(24.0, 17.0), at(-9.0, 1.0), at(2.0, 19.0));
    path.cubic_bezier_to(at(66.0, 31.0), at(28.0, 37.0), at(54.0, 43.0));
    path.cubic_bezier_to(at(112.0, 24.0), at(80.0, 48.0), at(110.0, 46.0));
    path.cubic_bezier_to(at(148.0, 0.0), at(140.0, 28.0), at(156.0, 4.0));
    path.close();
    if let Ok(path) = path.build() {
        let white = |a| alpha(Rgb::WHITE, a * strength);
        window.paint_path(
            path,
            linear_gradient(180.0, linear_color_stop(white(0.75), 0.0), linear_color_stop(white(0.12), 1.0)),
        );
    }
}

fn paint(b: Bounds<Pixels>, hour: f32, dark: bool, radius: f32, window: &mut Window) {
    let (width, day) = (f32::from(b.size.width), daylight(hour));
    let at = |x: f32, down: f32| point(b.left() + px(width * x), b.top() + px(down));
    if day < 0.6 {
        for i in 0..70 {
            let (x, y, shine) = (scatter(i), scatter(i + 100), scatter(i + 200));
            let color = alpha(Rgb::WHITE, (0.6 - day) * (0.35 + shine));
            disc(window, at(0.02 + x * 0.96, 14.0 + y * 190.0), 0.7 + shine, color);
        }
    }
    if day > 0.02 {
        // Le soleil se lève à gauche, se couche à droite et reste derrière les montagnes
        let along = ((hour - 6.0) / 14.0).clamp(0.0, 1.0);
        let center = at(0.12 + along * 0.76, 252.0 - 74.0 * (along * std::f32::consts::PI).sin());
        let light = Rgb(0xFFF3D6).mix(Rgb(0xFFC98A), (along * 2.0 - 1.0).abs().powi(3));
        let strength = day * if dark { 0.7 } else { 1.0 };
        for (size, a) in [(150.0, 0.07), (104.0, 0.1), (70.0, 0.16)] {
            disc(window, center, size, alpha(light, a * strength));
        }
        disc(window, center, 42.0, alpha(light, strength));
        for (x, down, scale, a) in
            [(0.06, 196.0, 1.0, 0.7), (0.34, 178.0, 0.7, 0.5), (0.6, 208.0, 1.25, 0.75), (0.87, 186.0, 0.85, 0.6)]
        {
            let drift = (hour - 12.0) * 0.006;
            cloud(window, at(x + drift, 0.0).x, at(0.0, down).y, scale, a * strength);
        }
    } else {
        let center = at(0.8, 150.0);
        disc(window, center, 46.0, alpha(Rgb::WHITE, 0.06));
        disc(window, center, 24.0, alpha(Rgb(0xF2F0E4), 0.95));
    }
    for ridge in &RIDGES {
        let color = tint(ridge, hour, dark);
        // Le pied de chaque relief se perd dans la brume
        let foot = color.mix(horizon(hour), ridge.haze * 0.75);
        if let Some(path) = relief(ridge, b, radius) {
            let gradient =
                linear_gradient(180.0, linear_color_stop(hsla(color), 0.0), linear_color_stop(hsla(foot), 0.8));
            window.paint_path(path, gradient);
        }
    }
}

/// Remplit son parent, qui doit être positionné.
pub fn landscape(hour: f32, radius: f32, theme: &Theme) -> impl IntoElement {
    let dark = theme.dark;
    let (top, bottom) = sky(hour);
    let sky = |c: Rgb| hsla(if dark { c.mix(NIGHT, 0.35) } else { c });
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .bg(linear_gradient(180.0, linear_color_stop(sky(top), 0.12), linear_color_stop(sky(bottom), 0.72)))
        .child(canvas(|_, _, _| (), move |b, _, window, _| paint(b, hour, dark, radius, window)).absolute().inset_0())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commandes_lisibles_a_toute_heure() {
        for dark in [false, true] {
            for i in 0..=48 {
                let hour = i as f32 / 2.0;
                assert!(foreground(hour, dark).contrast(Rgb::WHITE) >= 4.5, "{hour} h, sombre : {dark}");
            }
        }
    }
}
