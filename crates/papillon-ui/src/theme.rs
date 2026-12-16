//! Couleurs de l'interface, d'après le design system de Papillon.

use gpui::{Hsla, Rgba};
use papillon_core::{
    color::Rgb,
    settings::{Settings, ThemeMode},
};

pub fn hsla(c: Rgb) -> Hsla {
    alpha(c, 1.0)
}

pub fn alpha(c: Rgb, a: f32) -> Hsla {
    let [r, g, b] = c.channels().map(|v| v as f32 / 255.0);
    Rgba { r, g, b, a }.into()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub reduce_motion: bool,
    pub font: &'static str,
    /// Couleur choisie, telle quelle.
    pub accent: Rgb,
    /// Fond des boutons pleins, et texte posé dessus.
    pub fill: Rgb,
    pub on_fill: Rgb,
    /// Couleur principale lisible sur une carte.
    pub accent_text: Rgb,
    pub over: Rgb,
    pub item: Rgb,
    pub text: Rgb,
    pub secondary: Hsla,
    pub line: Hsla,
    pub soft: Hsla,
}

/// Assombrit ou éclaircit `color` par petits pas jusqu'à un contraste de 4,5 avec `other`.
fn readable(color: Rgb, other: Rgb, step: f32) -> Rgb {
    (0..=20)
        .map(|i| color.adjust(step * i as f32))
        .find(|c| c.contrast(other) >= 4.5)
        .unwrap_or(color.adjust(step.signum()))
}

impl Theme {
    pub fn new(settings: &Settings, system_dark: bool) -> Self {
        let dark = match settings.theme {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::Auto => system_dark,
        };
        let accent = settings.accent.color();
        let (text, item, over) =
            if dark { (Rgb::WHITE, Rgb(0x121212), Rgb::BLACK) } else { (Rgb::BLACK, Rgb::WHITE, Rgb(0xF3F6F7)) };
        let (fill, on_fill) = if accent.contrast(Rgb::WHITE) >= 3.0 {
            (readable(accent, Rgb::WHITE, -0.05), Rgb::WHITE)
        } else {
            (accent, Rgb::BLACK)
        };
        Theme {
            dark,
            reduce_motion: settings.reduce_motion,
            font: settings.font.family(),
            accent,
            fill,
            on_fill,
            accent_text: readable(accent, item, if dark { 0.05 } else { -0.05 }),
            over,
            item,
            text,
            secondary: alpha(text, 0.65),
            line: alpha(text, if dark { 0.18 } else { 0.125 }),
            soft: alpha(text, if dark { 0.12 } else { 0.07 }),
        }
    }

    /// Couleur d'une matière, lisible comme texte sur une carte.
    pub fn tinted(&self, color: Rgb) -> Rgb {
        readable(color, self.item, if self.dark { 0.05 } else { -0.05 })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CourseColors {
    pub top: Rgb,
    pub bottom: Rgb,
    pub border: Hsla,
    pub ink: Rgb,
}

pub fn course_colors(color: Rgb, dark: bool, canceled: bool) -> CourseColors {
    if canceled {
        let (bg, ink) = if dark { (Rgb(0x1C1C1C), Rgb(0xB0B0B0)) } else { (Rgb(0xF2F2F2), Rgb(0x5C5C5C)) };
        return CourseColors { top: bg, bottom: bg, border: alpha(ink, 0.2), ink };
    }
    let [top, bottom, border, ink] =
        if dark { [-0.7, -0.8, 0.7, 0.45] } else { [0.85, 0.6, -0.7, -0.5] }.map(|p| color.adjust(p));
    CourseColors { top, bottom, border: alpha(border, 0.21), ink }
}
