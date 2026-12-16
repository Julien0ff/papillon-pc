//! Couleurs et fonctions de teinte reprises de Papillon (`utils/adjustColor.ts`).

use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Rgb(pub u32);

impl Rgb {
    pub const WHITE: Rgb = Rgb(0xFFFFFF);
    pub const BLACK: Rgb = Rgb(0);

    pub fn channels(self) -> [u8; 3] {
        let [_, r, g, b] = self.0.to_be_bytes();
        [r, g, b]
    }

    pub fn from_channels([r, g, b]: [u8; 3]) -> Self {
        Rgb(u32::from_be_bytes([0, r, g, b]))
    }

    /// Éclaircit (`percent` positif) ou assombrit (négatif) la couleur.
    pub fn adjust(self, percent: f32) -> Self {
        let target = if percent < 0.0 { Rgb::BLACK } else { Rgb::WHITE };
        self.mix(target, percent.abs())
    }

    pub fn mix(self, other: Rgb, k: f32) -> Self {
        let (a, b, k) = (self.channels(), other.channels(), k.clamp(0.0, 1.0));
        Self::from_channels(std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8))
    }

    /// Contraste WCAG entre deux couleurs, de 1 à 21.
    pub fn contrast(self, other: Rgb) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn luminance(self) -> f32 {
        let [r, g, b] = self.channels().map(|c| {
            let c = c as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

impl fmt::Debug for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:06X}", self.0)
    }
}

impl From<Rgb> for String {
    fn from(c: Rgb) -> String {
        format!("{c:?}")
    }
}

#[derive(Debug, thiserror::Error)]
#[error("couleur invalide : {0}")]
pub struct InvalidColor(String);

impl FromStr for Rgb {
    type Err = InvalidColor;
    fn from_str(s: &str) -> Result<Self, InvalidColor> {
        s.strip_prefix('#')
            .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .map(Rgb)
            .ok_or_else(|| InvalidColor(s.to_owned()))
    }
}

impl TryFrom<String> for Rgb {
    type Error = InvalidColor;
    fn try_from(s: String) -> Result<Self, InvalidColor> {
        s.parse()
    }
}

/// Palette des matières de Papillon.
pub const SUBJECT_COLORS: [Rgb; 20] = [
    Rgb(0xC50017),
    Rgb(0xDA2400),
    Rgb(0xDD6B00),
    Rgb(0xE8901C),
    Rgb(0xE8B048),
    Rgb(0x6BAE00),
    Rgb(0x37BB12),
    Rgb(0x12BB67),
    Rgb(0x26B290),
    Rgb(0x26ABB2),
    Rgb(0x2DB9D8),
    Rgb(0x009EC5),
    Rgb(0x007FDA),
    Rgb(0x3A56D0),
    Rgb(0x7600CA),
    Rgb(0x962DD8),
    Rgb(0xB300CA),
    Rgb(0xC50066),
    Rgb(0xDD004A),
    Rgb(0xDD0030),
];

/// Palette des dégradés de fond de Papillon.
pub const GRADIENT_PALETTE: [Rgb; 12] = [
    Rgb(0xDD007D),
    Rgb(0xFF6B6B),
    Rgb(0xFF9F43),
    Rgb(0xE8B048),
    Rgb(0x26B290),
    Rgb(0x1DD1A1),
    Rgb(0x48B7E8),
    Rgb(0x2E86DE),
    Rgb(0x5F27CD),
    Rgb(0xC400DD),
    Rgb(0x222F3E),
    Rgb(0xF5F6FA),
];

const SKY: [(f32, Rgb, Rgb); 11] = [
    (0.0, Rgb(0x0A1734), Rgb(0x1E3A66)),
    (5.5, Rgb(0x0E1E42), Rgb(0x35507F)),
    (7.0, Rgb(0x2F4C8A), Rgb(0xE79A84)),
    (8.5, Rgb(0x3C72B4), Rgb(0xF9CFA8)),
    (11.0, Rgb(0x2A74BB), Rgb(0xB4DCF2)),
    (14.5, Rgb(0x2870B8), Rgb(0xA8D5F0)),
    (16.5, Rgb(0x3B68AE), Rgb(0xF7CB98)),
    (18.0, Rgb(0x43428A), Rgb(0xEE8B70)),
    (19.5, Rgb(0x1B2655), Rgb(0x67558C)),
    (21.0, Rgb(0x0C1A3A), Rgb(0x223F6D)),
    (24.0, Rgb(0x0A1734), Rgb(0x1E3A66)),
];

/// Haut et bas du ciel à une heure donnée.
pub fn sky(hour: f32) -> (Rgb, Rgb) {
    let hour = hour.clamp(0.0, 24.0);
    let i = SKY.iter().position(|s| s.0 > hour).unwrap_or(SKY.len() - 1);
    let (a, b) = (SKY[i - 1], SKY[i]);
    let k = (hour - a.0) / (b.0 - a.0);
    (a.1.mix(b.1, k), a.2.mix(b.2, k))
}

/// Lumière du jour, de 0 la nuit à 1 en pleine journée.
pub fn daylight(hour: f32) -> f32 {
    let edge = |from: f32, to: f32| ((hour - from) / (to - from)).clamp(0.0, 1.0);
    edge(5.5, 9.0).min(1.0 - edge(17.0, 20.5))
}
