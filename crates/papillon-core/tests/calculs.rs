use chrono::{NaiveDate, NaiveDateTime};
use papillon_core::color::{Rgb, sky};
use papillon_core::day::{DayState, clock, day_state, duration};
use papillon_core::grades::{general_average, history, subject_average};
use papillon_core::model::{Course, CourseStatus, Grade};

fn at(h: u32, m: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 15).unwrap().and_hms_opt(h, m, 0).unwrap()
}
fn course(id: &str, from: (u32, u32), to: (u32, u32)) -> Course {
    Course {
        id: id.into(),
        subject_id: "ma".into(),
        start: at(from.0, from.1),
        end: at(to.0, to.1),
        room: "B 204".into(),
        teacher: "Mme Lefèvre".into(),
        status: CourseStatus::Normal,
    }
}
fn grade(subject: &str, value: f64, out_of: f64, coefficient: f64) -> Grade {
    Grade {
        id: format!("{subject}-{value}-{coefficient}"),
        subject_id: subject.into(),
        title: "Contrôle".into(),
        date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        value: Some(value),
        out_of,
        coefficient,
        class_average: None,
        bonus: false,
        optional: false,
    }
}
fn close(a: Option<f64>, b: f64) {
    assert!((a.unwrap() - b).abs() < 1e-9, "{a:?} != {b}");
}

#[test]
fn couleurs_comme_papillon() {
    assert_eq!(Rgb(0x29947A).adjust(0.5), Rgb(0x94CABD));
    assert_eq!(Rgb(0x29947A).adjust(-1.0), Rgb(0));
    assert_eq!(Rgb(0x000000).mix(Rgb(0xFFFFFF), 1.0), Rgb(0xFFFFFF));
    assert_eq!("#29947a".parse::<Rgb>().unwrap(), Rgb(0x29947A));
    assert!("vert".parse::<Rgb>().is_err());
}

#[test]
fn ciel_continu_et_lisible() {
    assert_eq!(sky(-3.0), sky(0.0));
    assert_eq!(sky(30.0), sky(24.0));
    let steps = || (0..=240).map(|i| i as f32 / 10.0);
    for (a, b) in steps().zip(steps().skip(1)) {
        let jump = |x: Rgb, y: Rgb| x.channels().iter().zip(y.channels()).map(|(x, y)| x.abs_diff(y)).max().unwrap();
        assert!(jump(sky(a).0, sky(b).0) < 12 && jump(sky(a).1, sky(b).1) < 18, "saut à {a} h");
    }
    // Le titre de l'accueil est écrit en blanc sur le haut du ciel
    assert!(steps().all(|h| sky(h).0.contrast(Rgb::WHITE) >= 4.0));
}

#[test]
fn moyennes_ponderees() {
    close(subject_average(&[grade("ma", 10., 20., 1.), grade("ma", 16., 20., 3.)]), 14.5);
    close(subject_average(&[grade("ma", 5., 10., 1.)]), 10.);
    close(subject_average(&[grade("ma", 25., 50., 1.)]), 10.);
}

#[test]
fn facultatif_et_bonus() {
    let mut low = grade("ma", 4., 20., 1.);
    low.optional = true;
    close(subject_average(&[low, grade("ma", 15., 20., 1.)]), 15.);
    let mut bonus = grade("ma", 12., 20., 1.);
    bonus.bonus = true;
    close(subject_average(&[grade("ma", 10., 20., 1.), bonus]), 12. / 21. * 20.);
}

#[test]
fn rien_a_calculer_donne_none() {
    assert_eq!(subject_average(&[]), None);
    assert_eq!(general_average(&[]), None);
    assert_eq!(general_average(&[grade("ma", 12., 20., 0.)]), None);
    let mut absent = grade("ma", 0., 20., 1.);
    absent.value = None;
    assert_eq!(general_average(&[absent]), None);
    assert_eq!(subject_average(&[grade("ma", 12., 0., 1.)]), None);
}

#[test]
fn moyenne_generale_a_poids_egal() {
    let g = [grade("ma", 10., 20., 1.), grade("ma", 10., 20., 5.), grade("fr", 16., 20., 1.)];
    close(general_average(&g), 13.);
    let h = history(&g);
    assert_eq!(h.len(), 3);
    assert!((h[2].1 - 13.).abs() < 1e-9);
}

#[test]
fn etats_de_la_journee() {
    let (a, b) = (course("a", (10, 0), (11, 0)), course("b", (13, 0), (14, 0)));
    let day = [&a, &b];
    assert!(matches!(day_state(&day, 7.0), DayState::Before { next } if next.id == "a"));
    assert!(matches!(day_state(&day, 10.5), DayState::During { course, left_min: 30 } if course.id == "a"));
    assert!(matches!(day_state(&day, 11.5), DayState::Break { in_min: 90, label: "Pause méridienne", .. }));
    assert!(matches!(day_state(&day, 18.0), DayState::Finished));
    assert!(matches!(day_state(&[], 10.0), DayState::Empty));
}

#[test]
fn cours_annule_ignore() {
    let mut a = course("a", (10, 0), (11, 0));
    a.status = CourseStatus::Canceled;
    assert!(matches!(day_state(&[&a], 10.5), DayState::Empty));
}

#[test]
fn libelles_de_pause() {
    let (m, n, e) = (course("m", (8, 0), (9, 0)), course("n", (10, 0), (11, 0)), course("e", (16, 0), (17, 0)));
    assert!(matches!(day_state(&[&m, &n], 9.5), DayState::Break { label: "Pause matinale", .. }));
    assert!(matches!(day_state(&[&m, &e], 15.0), DayState::Break { label: "Pause de l'après-midi", .. }));
}

#[test]
fn heures_lisibles() {
    assert_eq!(clock(10.5), "10:30");
    assert_eq!(clock(9.9999), "10:00");
    assert_eq!(duration(75), "1 h 15");
    assert_eq!(duration(65), "1 h 05");
    assert_eq!(duration(60), "1 h");
    assert_eq!(duration(5), "5 min");
}

#[test]
fn cours_simultanes_en_colonnes() {
    use papillon_core::day::columns;
    let (a, b, c) = (course("a", (8, 0), (10, 0)), course("b", (9, 0), (11, 0)), course("c", (11, 0), (12, 0)));
    assert_eq!(columns(&[&a, &b, &c]), vec![(0, 2), (1, 2), (0, 1)]);
    assert!(columns(&[]).is_empty());
}
