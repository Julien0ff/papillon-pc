//! Données scolaires, communes à tous les services.

use crate::color::Rgb;
use chrono::{NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Section {
    Home,
    Courses,
    Tasks,
    Grades,
    Messages,
    Cards,
    Menu,
    Absences,
    News,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::Home,
        Section::Courses,
        Section::Tasks,
        Section::Grades,
        Section::Messages,
        Section::Cards,
        Section::Menu,
        Section::Absences,
        Section::News,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Home => "Accueil",
            Section::Courses => "Cours",
            Section::Tasks => "Tâches",
            Section::Grades => "Notes",
            Section::Messages => "Messages",
            Section::Cards => "Cartes",
            Section::Menu => "Menu",
            Section::Absences => "Absences",
            Section::News => "Actualités",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subject {
    pub id: String,
    pub name: String,
    pub emoji: String,
    pub color: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CourseStatus {
    Normal,
    Canceled,
    Edited,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Course {
    pub id: String,
    pub subject_id: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub room: String,
    pub teacher: String,
    pub status: CourseStatus,
}

/// Identifiant d'un élément, le même d'une connexion à l'autre : ceux des services changent souvent.
pub fn stable_id(service: &str, kind: &str, parts: &[&str]) -> String {
    // FNV-1a : court, et surtout identique d'une version de Rust à l'autre
    let hash = parts
        .iter()
        .flat_map(|p| p.bytes().chain([0]))
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{service}/{kind}/{hash:016x}")
}

impl Course {
    pub fn start_hour(&self) -> f32 {
        hour_of(self.start)
    }
    pub fn end_hour(&self) -> f32 {
        hour_of(self.end)
    }
    pub fn canceled(&self) -> bool {
        self.status == CourseStatus::Canceled
    }
}

pub fn hour_of(t: NaiveDateTime) -> f32 {
    t.num_seconds_from_midnight() as f32 / 3600.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Homework {
    pub id: String,
    pub subject_id: String,
    pub text: String,
    pub due: NaiveDate,
    pub done: bool,
    pub custom: bool,
    #[serde(default)]
    pub files: Vec<File>,
}

/// Pièce jointe.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedFile")]
pub struct File {
    pub name: String,
    /// Adresse d'un lien. `None` : fichier gardé par l'établissement.
    pub url: Option<String>,
}

/// Les premières versions n'enregistraient que le nom.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedFile {
    Name(String),
    Full { name: String, url: Option<String> },
}

impl From<SavedFile> for File {
    fn from(saved: SavedFile) -> Self {
        match saved {
            SavedFile::Name(name) => Self { name, url: None },
            SavedFile::Full { name, url } => Self { name, url },
        }
    }
}

/// Élément qui porte une pièce jointe, pour la retrouver à la connexion suivante.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    Homework(String),
    News(String),
    Message(Box<Entry>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grade {
    pub id: String,
    pub subject_id: String,
    pub title: String,
    pub date: NaiveDate,
    /// `None` : absent, dispensé ou non noté.
    pub value: Option<f64>,
    pub out_of: f64,
    pub coefficient: f64,
    pub class_average: Option<f64>,
    pub bonus: bool,
    pub optional: bool,
}

/// Ligne d'une rubrique simple : conversation, menu, carte ou actualité.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub body: String,
    pub trailing: String,
    /// Auteur d'une actualité.
    pub author: String,
    /// Messages non lus.
    pub unread: u64,
    pub files: Vec<File>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AbsenceKind {
    Absence,
    Delay,
    Punishment,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Absence {
    pub kind: AbsenceKind,
    pub reason: String,
    pub start: NaiveDateTime,
    /// Temps manqué. 0 : inconnu.
    pub minutes: u32,
    pub justified: bool,
}

/// Message d'une conversation ouverte.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// `None` : c'est moi.
    pub author: Option<String>,
    pub text: String,
    pub date: Option<NaiveDateTime>,
    pub files: Vec<File>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conversation {
    /// Du plus ancien au plus récent.
    pub messages: Vec<Message>,
    /// Bouton de réponse tel que l'établissement le nomme. `None` : on ne peut pas répondre.
    pub reply: Option<String>,
}

/// Personne à qui l'on peut écrire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient {
    pub kind: u32,
    pub name: String,
    /// Matières enseignées ou fonction.
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SchoolData {
    pub subjects: Vec<Subject>,
    pub courses: Vec<Course>,
    pub homework: Vec<Homework>,
    pub grades: Vec<Grade>,
    pub entries: BTreeMap<Section, Vec<Entry>>,
    pub absences: Vec<Absence>,
    /// Moyenne générale calculée par l'établissement, sur 20.
    pub average: Option<f64>,
    /// Premier et dernier jour dont les cours sont connus. `None` : pas de limite.
    pub courses_known: Option<(NaiveDate, NaiveDate)>,
}
