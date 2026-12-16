//! Carte de cantine en relief : chaque forme et chaque lettre est projetée en perspective.

use crate::{alpha, hsla};
use gpui::{
    Background, Bounds, IntoElement, PathBuilder, Pixels, Point, Styled, Window, canvas, linear_color_stop,
    linear_gradient, point, px,
};
use papillon_core::color::Rgb;
use ttf_parser::{Face, OutlineBuilder};

pub const WIDTH: f32 = 440.0;
pub const HEIGHT: f32 = 268.0;
const RADIUS: f32 = 24.0;
const PAD: f32 = 28.0;
/// Distance de l'œil : plus elle est courte, plus la perspective est marquée.
const EYE: f32 = 1100.0;

const BOLD: &[u8] = include_bytes!("../assets/fonts/SNPro-Bold.ttf");
const MEDIUM: &[u8] = include_bytes!("../assets/fonts/SNPro-Medium.ttf");

#[derive(Clone)]
pub struct Pass {
    pub heading: String,
    pub brand: String,
    pub balance: String,
    pub holder: String,
    pub detail: String,
}

/// Passage du plan de la carte, d'origine en haut à gauche, à l'écran.
#[derive(Clone, Copy)]
struct Camera {
    center: Point<Pixels>,
    sin: (f32, f32),
    cos: (f32, f32),
    z: f32,
}

impl Camera {
    fn new(b: Bounds<Pixels>, tilt: (f32, f32), z: f32) -> Self {
        Self { center: b.center(), sin: (tilt.0.sin(), tilt.1.sin()), cos: (tilt.0.cos(), tilt.1.cos()), z }
    }

    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        let (x, y) = (x - WIDTH / 2.0, y - HEIGHT / 2.0);
        // Autour de l'axe vertical, puis de l'axe horizontal
        let (x, z) = (x * self.cos.1 + self.z * self.sin.1, self.z * self.cos.1 - x * self.sin.1);
        let (y, z) = (y * self.cos.0 - z * self.sin.0, z * self.cos.0 + y * self.sin.0);
        let k = EYE / (EYE - z);
        point(self.center.x + px(x * k), self.center.y + px(y * k))
    }
}

/// Rectangle aux coins arrondis : haut gauche, haut droit, bas droit, bas gauche.
fn rectangle(cam: &Camera, (l, t, r, b): (f32, f32, f32, f32), radii: [f32; 4]) -> Option<gpui::Path> {
    let [tl, tr, br, bl] = radii;
    let mut path = PathBuilder::fill();
    path.move_to(cam.at(l + tl, t));
    path.line_to(cam.at(r - tr, t));
    path.curve_to(cam.at(r, t + tr), cam.at(r, t));
    path.line_to(cam.at(r, b - br));
    path.curve_to(cam.at(r - br, b), cam.at(r, b));
    path.line_to(cam.at(l + bl, b));
    path.curve_to(cam.at(l, b - bl), cam.at(l, b));
    path.line_to(cam.at(l, t + tl));
    path.curve_to(cam.at(l + tl, t), cam.at(l, t));
    path.close();
    path.build().ok()
}

struct Glyph<'a> {
    cam: &'a Camera,
    path: &'a mut PathBuilder,
    x: f32,
    baseline: f32,
    scale: f32,
}

impl Glyph<'_> {
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        self.cam.at(self.x + x * self.scale, self.baseline - y * self.scale)
    }
}

impl OutlineBuilder for Glyph<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.at(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.at(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.curve_to(self.at(x, y), self.at(x1, y1));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path.cubic_bezier_to(self.at(x, y), self.at(x1, y1), self.at(x2, y2));
    }
    fn close(&mut self) {
        self.path.close();
    }
}

fn advance(face: &Face, text: &str) -> f32 {
    let one = |c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(0) as f32;
    text.chars().map(one).sum()
}

struct Label<'a> {
    text: &'a str,
    font: &'static [u8],
    size: f32,
    x: f32,
    baseline: f32,
    /// Place disponible : un texte trop long est réduit.
    room: f32,
    right: bool,
    opacity: f32,
}

fn write(window: &mut Window, cam: &Camera, label: Label) {
    let Ok(face) = Face::parse(label.font, 0) else { return };
    let em = face.units_per_em() as f32;
    let width = advance(&face, label.text) / em;
    let size = label.size.min(label.room / width.max(0.01));
    let scale = size / em;
    let mut x = if label.right { label.x - width * size } else { label.x };
    // Une lettre par tracé, pour que deux lettres qui se touchent ne s'effacent pas
    for c in label.text.chars() {
        let Some(id) = face.glyph_index(c) else { continue };
        let mut path = PathBuilder::fill();
        face.outline_glyph(id, &mut Glyph { cam, path: &mut path, x, baseline: label.baseline, scale });
        if let Ok(path) = path.build() {
            window.paint_path(path, alpha(Rgb::WHITE, label.opacity));
        }
        x += face.glyph_hor_advance(id).unwrap_or(0) as f32 * scale;
    }
}

/// Ondes du paiement sans contact.
fn waves(window: &mut Window, cam: &Camera, x: f32, y: f32) {
    for i in 0..3 {
        let r = 7.0 + i as f32 * 6.5;
        let mut path = PathBuilder::stroke(px(2.6));
        path.move_to(cam.at(x + r * 0.6, y - r * 0.9));
        path.curve_to(cam.at(x + r * 0.6, y + r * 0.9), cam.at(x + r * 1.35, y));
        if let Ok(path) = path.build() {
            window.paint_path(path, alpha(Rgb::WHITE, 0.9));
        }
    }
}

fn paint(pass: &Pass, b: Bounds<Pixels>, tilt: (f32, f32), window: &mut Window) {
    let mut shape = |cam: &Camera, area, radii, color: Background| {
        if let Some(path) = rectangle(cam, area, radii) {
            window.paint_path(path, color);
        }
    };
    let whole = (0.0, 0.0, WIDTH, HEIGHT);
    // Ombre portée, puis tranche de la carte, visible quand elle s'incline
    for i in 0..18 {
        let grow = i as f32 * 1.9;
        let cam = Camera::new(b + point(px(-tilt.1 * 50.0), px(22.0 + tilt.0 * 30.0)), tilt, -30.0);
        let area = (8.0 - grow, 8.0 - grow, WIDTH - 8.0 + grow, HEIGHT - 8.0 + grow);
        shape(&cam, area, [RADIUS + grow; 4], alpha(Rgb(0x06243F), 0.016).into());
    }
    for z in 0..6 {
        let edge = Rgb(0x0C4A80).adjust(z as f32 * 0.05);
        shape(&Camera::new(b, tilt, z as f32 - 6.0), whole, [RADIUS; 4], hsla(edge).into());
    }
    let cam = Camera::new(b, tilt, 0.0);
    let blue = linear_gradient(
        150.0,
        linear_color_stop(hsla(Rgb(0x2F97DA)), 0.0),
        linear_color_stop(hsla(Rgb(0x0F5CA8)), 1.0),
    );
    shape(&cam, whole, [RADIUS; 4], blue);
    for (left, top, a) in [(0.46, 0.4, 0.13), (0.59, 0.585, 0.17), (0.72, 0.77, 0.2)] {
        let area = (WIDTH * left, HEIGHT * top, WIDTH, HEIGHT);
        shape(&cam, area, [26.0, 0.0, RADIUS, 0.0], alpha(Rgb(0xBFE6FF), a).into());
    }
    // Reflet qui glisse avec l'inclinaison
    let shine = 0.16 + tilt.1 * 0.5 - tilt.0 * 0.25;
    let glare = linear_gradient(
        125.0 + tilt.1.to_degrees() * 2.0,
        linear_color_stop(alpha(Rgb::WHITE, shine.clamp(0.03, 0.36)), 0.0),
        linear_color_stop(alpha(Rgb::WHITE, 0.0), 0.62),
    );
    shape(&cam, whole, [RADIUS; 4], glare);

    let room = WIDTH - PAD * 2.0;
    let left = Label { text: "", font: MEDIUM, size: 16.0, x: PAD, baseline: 0.0, room, right: false, opacity: 1.0 };
    write(window, &cam, Label { text: &pass.heading, font: BOLD, size: 20.0, baseline: 48.0, room: 250.0, ..left });
    let brand = Label { text: &pass.brand, font: BOLD, size: 26.0, x: WIDTH - PAD - 34.0, baseline: 50.0, ..left };
    write(window, &cam, Label { right: true, room: 130.0, ..brand });
    waves(window, &cam, WIDTH - PAD - 22.0, 41.0);
    write(window, &cam, Label { text: "Solde", baseline: 122.0, opacity: 0.85, ..left });
    write(window, &cam, Label { text: &pass.balance, font: BOLD, size: 62.0, baseline: 178.0, room: 300.0, ..left });
    write(window, &cam, Label { text: &pass.holder, font: BOLD, size: 17.0, baseline: 222.0, room: 280.0, ..left });
    write(window, &cam, Label { text: &pass.detail, baseline: 243.0, opacity: 0.85, room: 280.0, ..left });
}

/// `tilt` : inclinaison en radians autour des axes horizontal puis vertical.
pub fn pass_card(pass: Pass, tilt: (f32, f32)) -> impl IntoElement {
    canvas(|_, _, _| (), move |b, _, window, _| paint(&pass, b, tilt, window)).w(px(WIDTH)).h(px(HEIGHT))
}
