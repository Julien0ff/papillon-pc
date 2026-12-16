//! Dates en français.

use chrono::{Datelike, NaiveDate};

const DAYS: [&str; 7] = ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche"];
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

pub fn day_name(d: NaiveDate) -> &'static str {
    DAYS[d.weekday().num_days_from_monday() as usize]
}

pub fn day_month(d: NaiveDate) -> String {
    let day = if d.day() == 1 { "1er".to_owned() } else { d.day().to_string() };
    format!("{day} {}", MONTHS[d.month0() as usize])
}

pub fn long(d: NaiveDate) -> String {
    format!("{} {}", day_name(d), day_month(d))
}

pub fn short_day(d: NaiveDate) -> String {
    let name: String = day_name(d).to_lowercase().chars().take(3).collect();
    format!("{name}.")
}

/// Date passée, vue depuis `today`.
pub fn ago(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => "aujourd'hui".into(),
        1 => "hier".into(),
        n @ 2..7 => format!("il y a {n} jours"),
        _ => format!("le {}", day_month(date)),
    }
}

/// Échéance d'une tâche, vue depuis `today`.
pub fn due(date: NaiveDate, today: NaiveDate) -> String {
    match (date - today).num_days() {
        ..0 => "en retard".into(),
        0 => "aujourd'hui".into(),
        1 => "demain".into(),
        n => format!("dans {n} jours"),
    }
}
