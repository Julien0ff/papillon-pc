use chrono::{Datelike, Days, NaiveDate, Weekday};
use papillon_core::model::{SchoolData, Section};
use papillon_services::{demo, load_account};
use std::collections::BTreeSet;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}
fn ids(d: &SchoolData) -> BTreeSet<String> {
    let courses = d.courses.iter().map(|c| &c.id);
    let homework = d.homework.iter().map(|h| &h.id);
    courses.chain(homework).chain(d.grades.iter().map(|g| &g.id)).cloned().collect()
}

#[test]
fn chaque_compte_a_sa_cantine_ou_pas() {
    let accounts = demo::accounts();
    let (_, camille) = load_account(&accounts[0], day(15), |_| None).unwrap();
    let (data, noe) = load_account(&accounts[1], day(15), |_| None).unwrap();
    assert!(camille.contains(&Section::Cards) && camille.contains(&Section::Menu));
    assert!(!noe.contains(&Section::Cards) && !noe.contains(&Section::Menu));
    assert!(!data.entries.contains_key(&Section::Cards));
}

#[test]
fn identifiants_uniques_et_disjoints() {
    let accounts = demo::accounts();
    let a = load_account(&accounts[0], day(15), |_| None).unwrap().0;
    let b = load_account(&accounts[1], day(15), |_| None).unwrap().0;
    assert_eq!(ids(&a).len(), a.courses.len() + a.homework.len() + a.grades.len());
    assert!(ids(&a).is_disjoint(&ids(&b)));
    for d in [&a, &b] {
        let known: BTreeSet<_> = d.subjects.iter().map(|s| &s.id).collect();
        assert!(d.courses.iter().all(|c| known.contains(&c.subject_id) && c.start < c.end));
        assert!(d.homework.iter().all(|h| known.contains(&h.subject_id)));
        assert!(d.grades.iter().all(|g| known.contains(&g.subject_id)));
    }
}

#[test]
fn semaine_de_cours_autour_du_jour() {
    let camille = &demo::accounts()[0];
    // Mardi 15, puis samedi 19 et dimanche 20 qui ouvrent sur la semaine suivante
    for (today, monday) in [(15, 14), (19, 21), (20, 21)] {
        let data = load_account(camille, day(today), |_| None).unwrap().0;
        for i in 0..5 {
            let d = day(monday) + Days::new(i);
            assert!(data.courses.iter().any(|c| c.start.date() == d), "aucun cours le {d}");
        }
        assert!(data.courses.iter().all(|c| !matches!(c.start.weekday(), Weekday::Sat | Weekday::Sun)));
        assert!(data.homework.iter().all(|h| h.due > day(today)));
        assert!(data.grades.iter().all(|g| g.date <= day(today)));
    }
}

#[test]
fn service_pas_encore_disponible() {
    let mut a = demo::accounts().remove(0);
    a.services[0].kind = papillon_core::account::ServiceKind::EcoleDirecte;
    assert!(load_account(&a, day(15), |_| None).is_err());
}
