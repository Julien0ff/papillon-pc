//! Personnalisation de l'appli et de chaque compte.

use crate::{
    color::Rgb,
    model::{Homework, Section},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    Pink,
    Yellow,
    #[default]
    Green,
    Violet,
    Blue,
    Black,
}

impl Accent {
    pub const ALL: [Accent; 6] =
        [Accent::Green, Accent::Pink, Accent::Yellow, Accent::Violet, Accent::Blue, Accent::Black];

    pub fn color(self) -> Rgb {
        Rgb(match self {
            Accent::Pink => 0xDD007D,
            Accent::Yellow => 0xE8B048,
            Accent::Green => 0x29947A,
            Accent::Violet => 0xC400DD,
            Accent::Blue => 0x48B7E8,
            Accent::Black => 0x6D6D6D,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Accent::Pink => "Rose",
            Accent::Yellow => "Jaune",
            Accent::Green => "Vert",
            Accent::Violet => "Violet",
            Accent::Blue => "Bleu",
            Accent::Black => "Noir",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontChoice {
    #[default]
    SnPro,
    FixelText,
    Oxanium,
    Courgette,
    IbmPlexSerif,
}

impl FontChoice {
    pub const ALL: [FontChoice; 5] = [
        FontChoice::SnPro,
        FontChoice::FixelText,
        FontChoice::Oxanium,
        FontChoice::Courgette,
        FontChoice::IbmPlexSerif,
    ];

    pub fn family(self) -> &'static str {
        match self {
            FontChoice::SnPro => "SN Pro",
            FontChoice::FixelText => "Fixel Text",
            FontChoice::Oxanium => "Oxanium",
            FontChoice::Courgette => "Courgette",
            FontChoice::IbmPlexSerif => "IBM Plex Serif",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GradeScale {
    #[default]
    Twenty,
    Ten,
    Five,
    Percent,
}

impl GradeScale {
    pub const ALL: [GradeScale; 4] = [GradeScale::Twenty, GradeScale::Ten, GradeScale::Five, GradeScale::Percent];

    fn max(self) -> f64 {
        match self {
            GradeScale::Twenty => 20.0,
            GradeScale::Ten => 10.0,
            GradeScale::Five => 5.0,
            GradeScale::Percent => 100.0,
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            GradeScale::Twenty => "/20",
            GradeScale::Ten => "/10",
            GradeScale::Five => "/5",
            GradeScale::Percent => "%",
        }
    }

    /// Valeur et barème affichés. Seules les notes sur 20 sont converties, comme dans Papillon.
    pub fn format(self, value: f64, out_of: f64) -> (String, String) {
        if out_of == 20.0 {
            (number(value / 20.0 * self.max()), self.suffix().into())
        } else {
            (number(value), format!("/{}", number(out_of)))
        }
    }
}

/// Deux décimales au plus, avec une virgule.
pub fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Wallpaper {
    #[default]
    Landscape,
    Gradient {
        colors: Vec<Rgb>,
        seed: u32,
    },
    Image {
        path: PathBuf,
    },
}

impl Wallpaper {
    /// Fond réellement affichable : une image disparue laisse place au paysage.
    pub fn effective(&self) -> Wallpaper {
        match self {
            Wallpaper::Image { path } if !path.is_file() => Wallpaper::Landscape,
            Wallpaper::Gradient { colors, .. } if colors.is_empty() => Wallpaper::Landscape,
            other => other.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubjectStyle {
    pub name: Option<String>,
    pub color: Option<Rgb>,
    pub emoji: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountSettings {
    pub wallpaper: Wallpaper,
    pub hidden: BTreeSet<Section>,
    pub subjects: BTreeMap<String, SubjectStyle>,
    pub hide_name: bool,
    /// Tâches cochées ou décochées à la main.
    pub done: BTreeMap<String, bool>,
    /// Tâches ajoutées à la main.
    pub tasks: Vec<Homework>,
    /// Adresse utilisée pour se connecter, proposée de nouveau à la reconnexion.
    pub portal: Option<String>,
    /// Rester connecté à l'ENT d'une fois sur l'autre.
    pub keep_ent: bool,
    /// Photo de profil, copiée dans le dossier de l'appli.
    pub photo: Option<PathBuf>,
    /// Actualités déjà ouvertes ici.
    pub read: BTreeSet<String>,
    /// Page du site de l'établissement où se trouve le menu de la cantine.
    pub menu_page: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub accent: Accent,
    pub theme: ThemeMode,
    pub font: FontChoice,
    pub reduce_motion: bool,
    pub grade_scale: GradeScale,
    /// Installer les nouvelles versions de l'appli à l'ouverture.
    pub auto_update: bool,
    /// Faire lire les images du menu par Groq. La clé est dans le trousseau, jamais ici.
    pub read_menu: bool,
    pub active_account: String,
    pub accounts: BTreeMap<String, AccountSettings>,
}

impl Settings {
    pub fn account(&self, id: &str) -> AccountSettings {
        self.accounts.get(id).cloned().unwrap_or_default()
    }

    pub fn account_mut(&mut self, id: &str) -> &mut AccountSettings {
        self.accounts.entry(id.to_owned()).or_default()
    }
}
