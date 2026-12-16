//! Menu de la cantine lu sur une image : les jours, les repas et les plats.

use chrono::{Datelike, NaiveDate, TimeDelta};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Course {
    Starter,
    Main,
    Side,
    Dairy,
    Dessert,
}

impl Course {
    pub const ALL: [Course; 5] = [Course::Starter, Course::Main, Course::Side, Course::Dairy, Course::Dessert];

    pub fn label(self) -> &'static str {
        match self {
            Course::Starter => "Entrées",
            Course::Main => "Plats",
            Course::Side => "Accompagnements",
            Course::Dairy => "Laitages",
            Course::Dessert => "Desserts",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dish {
    pub course: Course,
    pub name: String,
    /// Tels qu'ils sont écrits sur le menu. Vide : rien d'indiqué, ce qui ne veut pas dire qu'il n'y en a pas.
    pub allergens: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    pub date: NaiveDate,
    pub lunch: Vec<Dish>,
    pub dinner: Vec<Dish>,
}

impl Day {
    /// Résumé du midi en une ligne, par ses plats.
    pub fn summary(&self) -> String {
        let meal = if self.lunch.is_empty() { &self.dinner } else { &self.lunch };
        let mains = meal.iter().filter(|d| d.course == Course::Main).map(|d| d.name.as_str());
        mains.collect::<Vec<_>>().join(", ")
    }
}

/// Image déjà lue, reconnue à son empreinte : elle n'est envoyée qu'une fois.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub hash: String,
    pub days: Vec<Day>,
}

/// Images lues, pour chaque page de menu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Canteen {
    pages: BTreeMap<String, Vec<Picture>>,
}

impl Canteen {
    pub fn knows(&self, page: &str, hash: &str) -> bool {
        self.pages.get(page).is_some_and(|p| p.iter().any(|p| p.hash == hash))
    }

    pub fn add(&mut self, page: &str, picture: Picture) {
        let pictures = self.pages.entry(page.to_owned()).or_default();
        pictures.retain(|p| p.hash != picture.hash);
        pictures.push(picture);
    }

    /// Oublie les images qui ne sont plus sur la page.
    pub fn keep_only(&mut self, page: &str, hashes: &[String]) {
        if let Some(pictures) = self.pages.get_mut(page) {
            pictures.retain(|p| hashes.contains(&p.hash));
        }
    }

    /// Oublie les pages que plus aucun compte n'utilise.
    pub fn keep_pages(&mut self, pages: &[&str]) {
        self.pages.retain(|page, _| pages.contains(&page.as_str()));
    }

    /// Jours connus, à partir du lundi de cette semaine.
    pub fn days(&self, page: &str, today: NaiveDate) -> Vec<&Day> {
        let monday = today - TimeDelta::days(today.weekday().num_days_from_monday().into());
        let days = self.pages.get(page).into_iter().flatten().flat_map(|p| &p.days);
        let days: BTreeMap<_, _> = days.filter(|d| d.date >= monday).map(|d| (d.date, d)).collect();
        days.into_values().collect()
    }
}

/// Jour à montrer d'abord : aujourd'hui, sinon le prochain, sinon le dernier.
pub fn first_shown<'a>(days: &[&'a Day], today: NaiveDate) -> Option<&'a Day> {
    days.iter().find(|d| d.date >= today).or(days.last()).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> Day {
        Day { date: NaiveDate::from_ymd_opt(2026, 12, d).unwrap(), lunch: vec![], dinner: vec![] }
    }

    #[test]
    fn jours_de_la_semaine() {
        let mut canteen = Canteen::default();
        let picture =
            |hash: &str, days: &[u32]| Picture { hash: hash.into(), days: days.iter().map(|d| day(*d)).collect() };
        canteen.add("p", picture("a", &[7, 11]));
        canteen.add("p", picture("b", &[17, 14, 18]));
        let today = day(16).date;
        let days = canteen.days("p", today);
        assert_eq!(days.iter().map(|d| d.date.day()).collect::<Vec<_>>(), [14, 17, 18]);
        assert_eq!(first_shown(&days, today).unwrap().date.day(), 17);
        assert_eq!(first_shown(&days, day(20).date).unwrap().date.day(), 18);
        assert!(canteen.knows("p", "a") && !canteen.knows("autre", "a"));
        canteen.keep_pages(&["p"]);
        assert!(canteen.knows("p", "a"));
        canteen.keep_only("p", &["a".into()]);
        assert!(canteen.days("p", today).is_empty() && first_shown(&[], today).is_none());
        canteen.keep_pages(&[]);
        assert_eq!(canteen, Canteen::default());
    }
}
