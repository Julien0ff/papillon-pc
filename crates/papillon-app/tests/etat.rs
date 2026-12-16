use chrono::{NaiveDate, NaiveDateTime};
use papillon_app::state::{AppState, Detail, Page};
use papillon_core::{
    account::{Account, ServiceKind, ServiceLink},
    color::Rgb,
    day::DayState,
    model::{Entry, File, Homework, Origin, SchoolData, Section},
    settings::{Settings, Wallpaper},
};
use papillon_services::{demo, sync::Cached};

fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(h, m, 0).unwrap()
}
fn tuesday() -> AppState {
    AppState::new(Settings::default(), demo::accounts(), Default::default(), at(15, 10, 20))
}

#[test]
fn demarre_sur_l_heure_reelle() {
    let s = tuesday();
    assert_eq!(s.account().id, "camille");
    assert!(s.live());
    assert!(matches!(s.day_state(), DayState::During { course, left_min: 40 } if course.subject_id.ends_with("/ma")));
}

#[test]
fn compte_enregistre_inconnu_revient_au_premier() {
    let s = AppState::new(
        Settings { active_account: "parti".into(), ..Default::default() },
        demo::accounts(),
        Default::default(),
        at(15, 10, 0),
    );
    assert_eq!(s.account().id, "camille");
}

#[test]
fn changer_de_compte_coupe_tout() {
    let mut s = tuesday();
    let old: Vec<String> = s.data.courses.iter().map(|c| c.id.clone()).collect();
    s.go(Page::Section(Section::Cards));
    s.detail = Some(Detail::Course(old[0].clone()));
    s.toggle_play();
    s.switch_account("noe");
    assert!(!s.playing() && s.live());
    assert_eq!(s.page, Page::Section(Section::Home));
    assert_eq!(s.detail, None);
    assert_eq!(s.settings.active_account, "noe");
    assert!(s.data.courses.iter().all(|c| !old.contains(&c.id)));
    assert!(!s.visible_sections().contains(&Section::Cards));
    s.switch_account("personne");
    assert_eq!(s.account().id, "noe");
}

#[test]
fn taches_cochees_par_compte() {
    let mut s = tuesday();
    let before = s.remaining();
    let id = s.data.homework.iter().find(|h| !h.done).unwrap().id.clone();
    s.toggle_homework(&id);
    assert_eq!(s.remaining(), before - 1);
    s.switch_account("noe");
    let noe = s.remaining();
    assert_eq!(noe, s.data.homework.iter().filter(|h| !h.done).count());
    s.switch_account("camille");
    assert_eq!(s.remaining(), before - 1);
    s.toggle_homework(&id);
    assert_eq!(s.remaining(), before);
}

#[test]
fn lecture_de_la_journee() {
    let mut s = tuesday();
    s.set_hour(40.0);
    assert_eq!(s.hour(), 16.0);
    s.toggle_play();
    assert!(s.playing() && s.hour() == 8.0, "repart du matin");
    for _ in 0..1000 {
        s.tick(0.1);
    }
    assert!(!s.playing());
    assert_eq!(s.hour(), 16.0);
}

#[test]
fn l_horloge_ne_bouge_plus_le_papillon_une_fois_deplace() {
    let mut s = tuesday();
    s.set_now(at(15, 10, 30));
    assert_eq!(s.hour(), 10.5);
    s.set_hour(14.0);
    s.set_now(at(15, 10, 45));
    assert_eq!(s.hour(), 14.0);
    s.back_to_now();
    assert_eq!(s.hour(), 10.75);
}

#[test]
fn changement_de_jour_recharge() {
    let mut s = tuesday();
    s.set_now(at(16, 7, 30));
    assert_eq!(s.day, at(16, 0, 0).date());
    assert!(matches!(s.day_state(), DayState::Before { .. }));
}

#[test]
fn soir_et_week_end() {
    let night = AppState::new(Settings::default(), demo::accounts(), Default::default(), at(15, 22, 0));
    assert!(matches!(night.day_state(), DayState::Finished));
    assert_eq!(night.position(night.hour()), 1.0);
    let saturday = AppState::new(Settings::default(), demo::accounts(), Default::default(), at(19, 15, 0));
    assert_eq!(saturday.day, at(21, 0, 0).date());
    assert!(!saturday.live());
    assert!((0.0..=1.0).contains(&saturday.position(saturday.hour())));
}

#[test]
fn semaine_sans_cours() {
    let mut s = tuesday();
    for _ in 0..8 {
        s.shift_week(1);
    }
    s.select_day(s.week);
    assert!(matches!(s.day_state(), DayState::Empty));
    assert_eq!(s.bounds(), (8.0, 17.0));
}

#[test]
fn rubriques_masquees_mais_jamais_l_accueil() {
    let mut s = tuesday();
    s.go(Page::Section(Section::News));
    s.toggle_section(Section::News);
    assert!(!s.visible_sections().contains(&Section::News));
    assert_eq!(s.page, Page::Section(Section::Home));
    s.toggle_section(Section::Home);
    assert!(s.visible_sections().contains(&Section::Home));
    s.toggle_section(Section::News);
    assert!(s.visible_sections().contains(&Section::News));
}

#[test]
fn personnalisation_par_compte() {
    let mut s = tuesday();
    let id = s.data.subjects[0].id.clone();
    let original = s.subject(&id);
    s.account_settings_mut().subjects.entry(id.clone()).or_default().color = Some(Rgb(0xDD004A));
    s.account_settings_mut().wallpaper = Wallpaper::Gradient { colors: vec![Rgb(1)], seed: 3 };
    assert_eq!(s.subject(&id).color, Rgb(0xDD004A));
    assert_eq!(s.subject(&id).name, original.name);
    s.switch_account("noe");
    assert_eq!(s.account_settings().wallpaper, Wallpaper::Landscape);
    assert!(s.account_settings().subjects.is_empty());
}

#[test]
fn matiere_inconnue_reste_affichable() {
    assert_eq!(tuesday().subject("absente").name, "Matière inconnue");
}

#[test]
fn dates_en_francais() {
    use papillon_app::dates::{due, long, short_day};
    let d = at(15, 0, 0).date();
    assert_eq!(long(d), "Mardi 15 décembre");
    assert_eq!(short_day(d), "mar.");
    assert_eq!(due(d, d), "aujourd'hui");
    assert_eq!(due(at(16, 0, 0).date(), d), "demain");
    assert_eq!(due(at(18, 0, 0).date(), d), "dans 3 jours");
    assert_eq!(due(at(14, 0, 0).date(), d), "en retard");
}

#[test]
fn couleurs_du_degrade() {
    use papillon_app::screens::settings::{random_colors, toggle_color};
    for seed in [0, 1, 255, 70_000, u32::MAX] {
        let colors = random_colors(seed);
        let unique: std::collections::BTreeSet<u32> = colors.iter().map(|c| c.0).collect();
        assert!((2..=4).contains(&colors.len()) && unique.len() == colors.len());
    }
    let mut colors = vec![Rgb(1)];
    toggle_color(&mut colors, Rgb(1));
    assert_eq!(colors, [Rgb(1)], "il reste toujours une couleur");
    (2..=6).for_each(|c| toggle_color(&mut colors, Rgb(c)));
    assert_eq!(colors, [Rgb(2), Rgb(3), Rgb(4), Rgb(5), Rgb(6)]);
}

fn pronote_account() -> Account {
    Account {
        id: "c1".into(),
        first_name: "Alex".into(),
        last_name: "EXEMPLE".into(),
        class_name: "2de 1".into(),
        school: "Lycée".into(),
        services: vec![ServiceLink { id: "svc".into(), kind: ServiceKind::Pronote }],
    }
}

fn cached(done: bool) -> Cached {
    let homework = Homework {
        id: "svc/tache/1".into(),
        subject_id: "svc/matiere/1".into(),
        text: "Lire".into(),
        due: at(16, 0, 0).date(),
        done,
        custom: false,
        files: Vec::new(),
    };
    Cached {
        data: SchoolData { homework: vec![homework], ..Default::default() },
        sections: vec![Section::Home, Section::Tasks],
        ..Default::default()
    }
}

#[test]
fn aucun_compte_puis_un_vrai() {
    let mut s = AppState::new(Settings::default(), Vec::new(), Default::default(), at(15, 10, 0));
    assert!(s.account().id.is_empty() && s.data.homework.is_empty());
    s.set_now(at(16, 10, 0));
    s.add_account(pronote_account());
    assert_eq!((s.account().first_name.as_str(), s.settings.active_account.as_str()), ("Alex", "c1"));
    s.apply("svc", cached(false));
    assert_eq!(s.data.homework.len(), 1);
    assert_eq!(s.remove_account("c1"), ["svc"]);
    assert!(s.accounts.is_empty() && s.caches.is_empty() && s.settings.accounts.is_empty());
}

#[test]
fn devoir_coche_envoye_une_seule_fois() {
    let mut s = AppState::new(Settings::default(), vec![pronote_account()], Default::default(), at(15, 10, 0));
    s.apply("svc", cached(false));
    s.toggle_homework("svc/tache/1");
    assert_eq!(s.pending("svc"), [("svc/tache/1".to_owned(), true)]);
    // Pronote n'a pas encore enregistré : notre choix reste affiché
    s.apply("svc", cached(false));
    assert!(s.is_done(&s.data.homework[0].clone()));
    s.apply("svc", cached(true));
    assert!(s.pending("svc").is_empty() && s.is_done(&s.data.homework[0].clone()));
    // Décoché depuis le téléphone : on suit Pronote
    s.apply("svc", cached(false));
    assert!(!s.is_done(&s.data.homework[0].clone()));
}

/// Un devoir de Pronote : numéro, matière, jour, texte et pièce jointe.
fn posted(n: u32, subject: &str, day: u32, text: &str, file: Option<&str>) -> Homework {
    Homework {
        id: format!("svc/tache/{n}"),
        subject_id: format!("svc/matiere/{subject}"),
        text: text.into(),
        due: at(day, 0, 0).date(),
        done: false,
        custom: false,
        files: file.map(|name| File { name: name.into(), url: None }).into_iter().collect(),
    }
}

fn with_homework(homework: Vec<Homework>) -> AppState {
    let mut s = AppState::new(Settings::default(), vec![pronote_account()], Default::default(), at(15, 10, 0));
    let data = SchoolData { homework, ..Default::default() };
    s.apply("svc", Cached { data, sections: vec![Section::Home, Section::Tasks], ..Default::default() });
    s
}

#[test]
fn devoir_poste_quatre_fois_montre_une_fois() {
    let long = "Regarder la vidéo sur la guerre froide et noter trois dates importantes";
    let mut s = with_homework(vec![
        posted(1, "hg", 17, long, Some("a.pdf")),
        posted(2, "hg", 17, &format!(" {} ", long.to_uppercase()), None),
        posted(3, "hggsp", 17, long, Some("b.pdf")),
        posted(4, "hggsp", 17, long, Some("a.pdf")),
        posted(5, "hg", 18, long, None),
    ]);
    let shown: Vec<_> = s.tasks().map(|h| h.id.clone()).collect();
    assert_eq!(shown, ["svc/tache/1", "svc/tache/5"], "le même texte un autre jour est un autre devoir");
    assert_eq!(s.remaining(), 2);
    let first = s.data.homework[0].clone();
    let files: Vec<_> = s.files(&first).into_iter().map(|(origin, _, f)| (origin, f.name)).collect();
    assert_eq!(files.len(), 2);
    assert_eq!(files[1], (Origin::Homework("svc/tache/3".into()), "b.pdf".into()));

    // Cocher l'un coche les quatre, et Pronote doit l'apprendre pour chacun
    s.toggle_homework("svc/tache/1");
    assert!(s.is_done(&first));
    assert_eq!(s.pending("svc").len(), 4);
    s.toggle_homework("svc/tache/1");
    assert!(!s.is_done(&first) && s.pending("svc").is_empty());
}

#[test]
fn devoirs_proches_jamais_confondus() {
    // Deux matières, un texte court : ce sont sans doute deux leçons
    let s = with_homework(vec![
        posted(1, "hg", 17, "Réviser la leçon", None),
        posted(2, "ma", 17, "Réviser la leçon", None),
    ]);
    assert_eq!(s.tasks().count(), 2);
    // Une consigne vague avec des fichiers différents
    let vague = "Voir la pièce jointe";
    let s = with_homework(vec![posted(1, "hg", 17, vague, Some("a.pdf")), posted(2, "hg", 17, vague, Some("b.pdf"))]);
    assert_eq!(s.tasks().count(), 2);
    let s = with_homework(vec![posted(1, "hg", 17, vague, Some("a.pdf")), posted(2, "ma", 17, vague, Some("a.pdf"))]);
    assert_eq!(s.tasks().count(), 1);
}

#[test]
fn taches_de_la_semaine_par_jour() {
    let mut s = with_homework(vec![
        posted(1, "ma", 23, "Plus tard", None),
        posted(2, "ma", 17, "Jeudi", None),
        posted(3, "ma", 14, "Lundi passé", None),
        posted(4, "ma", 15, "Aujourd'hui", None),
        posted(5, "hg", 17, "Jeudi aussi", None),
    ]);
    let days = |s: &AppState| -> Vec<(String, usize)> {
        s.tasks_by_day().iter().map(|(d, list)| (d.format("%d").to_string(), list.len())).collect()
    };
    let seen = |list: &[(&str, usize)]| list.iter().map(|(d, n)| ((*d).to_owned(), *n)).collect::<Vec<_>>();
    assert_eq!(days(&s), seen(&[("15", 1), ("17", 2), ("14", 1)]), "aujourd'hui d'abord, le passé à la fin");
    s.shift_tasks_week(1);
    assert_eq!(days(&s), seen(&[("23", 1)]));
    s.back_to_now();
    assert_eq!(days(&s).len(), 3);
    // Le week-end montre déjà la semaine qui vient
    s.set_now(at(19, 10, 0));
    assert_eq!(days(&s), seen(&[("23", 1)]));
}

#[test]
fn donnees_d_avant_les_pieces_jointes() {
    let old = r#"{"id":"a","subject_id":"b","text":"Lire","due":"2026-12-16","done":false,"custom":false}"#;
    assert!(serde_json::from_str::<Homework>(old).unwrap().files.is_empty());
    let news: Entry = serde_json::from_str(r#"{"id":"n","files":["plan.pdf"]}"#).unwrap();
    assert_eq!(news.files, [File { name: "plan.pdf".into(), url: None }]);
    let again = serde_json::to_string(&news).unwrap();
    assert_eq!(serde_json::from_str::<Entry>(&again).unwrap(), news);
}

#[test]
fn menu_du_site_ajoute_la_rubrique() {
    let mut s = with_homework(Vec::new());
    assert!(!s.available_sections().contains(&Section::Menu));
    s.set_menu_page(Some("https://lycee.exemple.fr".into()));
    assert!(s.available_sections().contains(&Section::Menu));
    s.set_menu_page(None);
    assert!(!s.available_sections().contains(&Section::Menu));
}

#[test]
fn matinee_seule_sans_moitie_vide() {
    let mut s = tuesday();
    let day = s.day;
    s.data.courses.retain(|c| c.start.date() != day || c.end_hour() <= 12.0);
    assert_eq!(s.bounds(), (8.0, 13.0));
    s.data.courses.clear();
    assert_eq!(s.bounds(), (8.0, 17.0));
}

#[test]
fn mise_a_jour_sans_changer_le_jour_affiche() {
    let mut s = AppState::new(Settings::default(), vec![pronote_account()], Default::default(), at(15, 10, 0));
    let friday = at(18, 0, 0).date();
    s.select_day(friday);
    s.apply("svc", cached(false));
    assert_eq!(s.day, friday);
}

#[test]
fn taches_a_soi_et_matiere_renommee() {
    let mut s = tuesday();
    let (before, subject) = (s.data.homework.len(), s.data.subjects[0].id.clone());
    s.add_task(&subject, "  Réviser  ", at(17, 0, 0).date());
    s.add_task(&subject, "   ", at(17, 0, 0).date());
    assert_eq!(s.data.homework.len(), before + 1);
    let task = s.data.homework.last().unwrap().clone();
    assert!(task.custom && task.text == "Réviser");
    s.switch_account("noe");
    assert!(!s.data.homework.contains(&task));
    s.switch_account("camille");
    s.remove_task(&task.id);
    assert_eq!(s.data.homework.len(), before);
    let name = s.subject(&subject).name;
    s.rename_subject(&subject, "Maths");
    assert_eq!(s.subject(&subject).name, "Maths");
    s.rename_subject(&subject, " ");
    assert_eq!(s.subject(&subject).name, name);
}

#[test]
fn menu_lu_sur_une_image() {
    use papillon_core::canteen::{Day, Picture};
    let page = "https://lycee.exemple.fr/cantine";
    let mut s = with_homework(Vec::new());
    let day = |d| Day { date: at(d, 0, 0).date(), lunch: vec![], dinner: vec![] };
    s.canteen.add(page, Picture { hash: "a".into(), days: vec![day(11), day(15), day(16)] });
    assert!(s.canteen_days().is_empty());
    s.set_menu_page(Some(page.into()));
    assert_eq!(s.canteen_days().len(), 2);
}
