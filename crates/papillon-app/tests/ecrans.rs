//! Ouvre chaque écran et s'en sert comme le ferait quelqu'un, sans affichage.

use chrono::NaiveDate;
use gpui::{
    Entity, Focusable, KeyUpEvent, Keystroke, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, px,
    size,
};
use papillon_app::{
    frame::BAR,
    live::{Removal, clean_address},
    shell::{Shell, bind_keys},
    state::{AppState, Detail, Page},
};
use papillon_core::{
    color::Rgb,
    model::Section,
    settings::{Settings, Wallpaper},
};
use papillon_services::{demo, ent::Outcome};
use papillon_store::Store;

fn open(cx: &mut TestAppContext, settings: Settings, store: Option<Store>) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(bind_keys);
    let now = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap().and_hms_opt(10, 20, 0).unwrap();
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut shell =
            Shell::new(AppState::new(settings, demo::accounts(), Default::default(), now), store, window, cx);
        // Windows et macOS l'ont toujours : la même disposition partout
        shell.show_bar = true;
        shell
    });
    cx.simulate_resize(size(px(1440.0), px(900.0 + BAR)));
    cx.run_until_parked();
    (shell, cx)
}

/// Un point du contenu, sous la barre de titre.
fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y + BAR))
}

#[gpui::test]
fn tous_les_ecrans_s_affichent(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    for account in ["camille", "noe"] {
        for reduce in [false, true] {
            for (w, h) in [(1440.0, 900.0), (900.0, 600.0), (2560.0, 1440.0)] {
                cx.simulate_resize(size(px(w), px(h)));
                let sections = Section::ALL.map(Page::Section);
                for page in sections.into_iter().chain([Page::Settings]) {
                    shell.update(cx, |s, cx| {
                        s.change(cx, |s| {
                            s.switch_account(account);
                            s.settings.reduce_motion = reduce;
                        });
                        s.go(page, cx);
                    });
                    cx.run_until_parked();
                }
            }
        }
    }
}

#[gpui::test]
fn chaque_fond_s_affiche(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    for wallpaper in [
        Wallpaper::Gradient { colors: vec![Rgb(0xDD007D)], seed: 1 },
        Wallpaper::Gradient { colors: vec![], seed: 1 },
        Wallpaper::Image { path: "/nulle/part.png".into() },
    ] {
        for page in [Page::Section(Section::Home), Page::Settings] {
            let w = wallpaper.clone();
            shell.update(cx, |s, cx| {
                s.change(cx, |s| s.account_settings_mut().wallpaper = w);
                s.go(page, cx);
            });
            cx.run_until_parked();
        }
    }
}

#[gpui::test]
fn navigation_au_clavier_et_a_la_souris(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    // Deuxième ligne de la barre latérale : Cours
    cx.simulate_click(at(100.0, 146.0), Modifiers::none());
    shell.update(cx, |s, _| assert_eq!(s.state.page, Page::Section(Section::Courses)));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-," } else { "ctrl-," });
    shell.update(cx, |s, _| assert_eq!(s.state.page, Page::Settings));
}

#[gpui::test]
fn tab_puis_entree_ouvre_une_rubrique(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    // Accueil, puis Cours
    cx.simulate_keystrokes("tab tab enter");
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    shell.update(cx, |s, _| assert_eq!(s.state.page, Page::Section(Section::Courses)));
}

#[gpui::test]
fn curseur_d_heure_a_la_souris_puis_au_clavier(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    // Bout droit du curseur, en bas du paysage
    cx.simulate_click(at(1390.0, 449.0), Modifiers::none());
    let hour = shell.update(cx, |s, _| s.state.hour());
    assert!(hour > 15.5, "heure après le clic : {hour}");
    shell.update(cx, |s, _| assert!(!s.state.live()));
    cx.simulate_keystrokes("left left");
    let after = shell.update(cx, |s, _| s.state.hour());
    assert!(after < hour, "les flèches déplacent l'heure : {hour} puis {after}");
}

#[gpui::test]
fn echap_ferme_le_detail_d_un_cours(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    shell.update(cx, |s, cx| {
        s.go(Page::Section(Section::Courses), cx);
        s.change(cx, |s| s.detail = Some(Detail::Course(s.data.courses[0].id.clone())));
    });
    cx.run_until_parked();
    // Un clic au milieu du panneau ne le ferme pas
    cx.simulate_click(at(720.0, 400.0), Modifiers::none());
    shell.update(cx, |s, _| assert!(s.state.detail.is_some()));
    cx.simulate_keystrokes("escape");
    shell.update(cx, |s, _| assert!(s.state.detail.is_none()));
    shell.update(cx, |s, cx| s.change(cx, |s| s.detail = Some(Detail::Course(s.data.courses[0].id.clone()))));
    cx.run_until_parked();
    cx.simulate_click(at(300.0, 880.0), Modifiers::none());
    shell.update(cx, |s, _| assert!(s.state.detail.is_none(), "un clic à côté ferme"));
}

#[gpui::test]
fn chaque_changement_est_enregistre(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papillon.db");
    let (shell, cx) = open(cx, Settings::default(), Some(Store::open(&path).unwrap()));
    shell.update(cx, |s, cx| {
        s.change(cx, |s| {
            s.toggle_section(Section::News);
            s.switch_account("noe");
        });
    });
    let saved = Store::open(&path).unwrap().load_settings();
    assert_eq!(saved.active_account, "noe");
    assert!(saved.account("camille").hidden.contains(&Section::News));
    assert!(saved.account("noe").hidden.is_empty());
}

fn empty_app(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(bind_keys);
    let now = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap().and_hms_opt(10, 20, 0).unwrap();
    let state = AppState::new(Settings::default(), Vec::new(), Default::default(), now);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(state, None, window, cx));
    cx.run_until_parked();
    (shell, cx)
}

#[gpui::test]
fn premier_lancement_puis_compte_d_exemple(cx: &mut TestAppContext) {
    let (shell, cx) = empty_app(cx);
    for (w, h) in [(1440.0, 900.0), (900.0, 600.0)] {
        cx.simulate_resize(size(px(w), px(h)));
        cx.run_until_parked();
    }
    shell.update(cx, |s, _| assert!(s.connection.is_some()));
    // Sans compte, rien ne permet de quitter l'accueil
    shell.update(cx, |s, cx| s.cancel_connection(cx));
    shell.update(cx, |s, _| assert!(s.connection.is_some()));
    shell.update(cx, |s, cx| s.open_ent("pas une adresse", cx));
    shell.update(cx, |s, _| assert!(s.connection.as_ref().unwrap().error.is_some()));
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.use_demo(cx));
    cx.run_until_parked();
    shell.update(cx, |s, _| {
        assert!(s.connection.is_none());
        assert_eq!((s.state.accounts.len(), s.state.account().id.as_str()), (2, "camille"));
    });
}

#[gpui::test]
fn retirer_un_compte_demande_confirmation(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    let removal = |id: &str| Removal::Account(id.into());
    shell.update(cx, |s, cx| s.remove(removal("camille"), cx));
    shell.update(cx, |s, _| assert_eq!(s.state.accounts.len(), 2));
    // Changer de page annule la demande
    shell.update(cx, |s, cx| s.go(Page::Settings, cx));
    shell.update(cx, |s, cx| s.remove(removal("camille"), cx));
    shell.update(cx, |s, _| assert_eq!(s.state.accounts.len(), 2));
    shell.update(cx, |s, cx| s.remove(removal("camille"), cx));
    shell.update(cx, |s, _| assert_eq!(s.state.account().id, "noe"));
    for _ in 0..2 {
        shell.update(cx, |s, cx| s.remove(removal("noe"), cx));
    }
    cx.run_until_parked();
    shell.update(cx, |s, _| assert!(s.state.accounts.is_empty() && s.connection.is_some()));
}

#[gpui::test]
fn ajouter_une_tache_au_clavier(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    let before = shell.update(cx, |s, _| s.state.data.homework.len());
    shell.update_in(cx, |s, window, cx| {
        s.go(Page::Section(Section::Tasks), cx);
        s.new_task = Some((s.state.data.subjects[0].id.clone(), 1));
        window.focus(&s.task_text.focus_handle(cx), cx);
    });
    cx.run_until_parked();
    cx.simulate_input("Préparer l'exposé");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    shell.update(cx, |s, _| {
        assert!(s.new_task.is_none());
        assert_eq!(s.state.data.homework.len(), before + 1);
        assert_eq!(s.state.data.homework.last().unwrap().text, "Préparer l'exposé");
    });
}

#[gpui::test]
fn renommer_une_matiere_au_clavier(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    let id = shell.update_in(cx, |s, window, cx| {
        s.go(Page::Settings, cx);
        let id = s.state.data.subjects[0].id.clone();
        s.edit_subject(Some(id.clone()), cx);
        window.focus(&s.rename.focus_handle(cx), cx);
        id
    });
    cx.run_until_parked();
    cx.simulate_input("Maths");
    shell.update(cx, |s, _| assert_eq!(s.state.subject(&id).name, "Maths"));
}

#[gpui::test]
fn resultat_d_une_connexion_abandonnee_ignore(cx: &mut TestAppContext) {
    let (shell, cx) = empty_app(cx);
    let outcome = Outcome::Failed("trop tard".into());
    shell.update(cx, |s, cx| s.window_closed("autre", "u".into(), outcome.clone(), cx));
    shell.update(cx, |s, _| assert!(s.connection.as_ref().unwrap().error.is_none()));
}

#[test]
fn adresses_saisies() {
    assert_eq!(clean_address(" ent.exemple.fr ").as_deref(), Some("https://ent.exemple.fr"));
    assert_eq!(clean_address("http://a.fr/pronote").as_deref(), Some("https://a.fr/pronote"));
    for bad in ["", "ent", "javascript://a.fr", "file:///etc/passwd", "https://a.fr@b.fr", "mon lycée.fr"] {
        assert_eq!(clean_address(bad), None, "{bad}");
    }
}

#[gpui::test]
fn la_souris_parcourt_la_moyenne(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    shell.update(cx, |s, cx| s.go(Page::Section(Section::Grades), cx));
    cx.run_until_parked();
    let mut seen = Vec::new();
    for x in [560.0, 900.0, 1370.0] {
        cx.simulate_mouse_move(at(x, 180.0), None, Modifiers::none());
        seen.push(shell.update(cx, |s, _| s.scrub.expect("une note sous la souris")));
    }
    assert!(seen.is_sorted() && seen[0] < seen[2], "{seen:?}");
    cx.simulate_mouse_move(at(900.0, 700.0), None, Modifiers::none());
    shell.update(cx, |s, _| assert_eq!(s.scrub, None, "la moyenne actuelle revient"));
}

#[gpui::test]
fn cocher_n_ouvre_pas_le_devoir(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    let count = |s: &Shell| s.state.remaining();
    let before = shell.update(cx, |s, _| count(s));
    // La coche de la première tâche, sur l'Accueil
    cx.simulate_click(at(417.0, 828.0), Modifiers::none());
    shell.update(cx, |s, _| assert_eq!((count(s), s.state.detail.is_none()), (before - 1, true)));
    // Le reste de la carte ouvre le texte entier
    cx.simulate_click(at(320.0, 730.0), Modifiers::none());
    shell.update(cx, |s, _| assert!(matches!(s.state.detail, Some(Detail::Task(_)))));
}

#[gpui::test]
fn chaque_detail_s_affiche(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    let all: Vec<Detail> = shell.update(cx, |s, _| {
        let grades = s.state.data.grades.iter().map(|g| Detail::Grade(g.id.clone()));
        let tasks = s.state.data.homework.iter().map(|h| Detail::Task(h.id.clone()));
        grades.chain(tasks).chain([Detail::Task("inconnue".into())]).collect()
    });
    for detail in all {
        shell.update(cx, |s, cx| s.change(cx, |s| s.detail = Some(detail)));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn messages_du_compte_d_exemple(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    shell.update(cx, |s, cx| {
        s.go(Page::Section(Section::Messages), cx);
        s.open_thread(s.state.entries(Section::Messages)[0].clone(), cx);
    });
    for (w, h) in [(1440.0, 900.0), (900.0, 600.0)] {
        cx.simulate_resize(size(px(w), px(h)));
        cx.run_until_parked();
    }
    shell.update(cx, |s, cx| {
        let count = |s: &Shell| s.thread.as_ref().unwrap().content.ready().unwrap().messages.len();
        let before = count(s);
        s.reply.update(cx, |f, cx| f.set_text("D'accord", cx));
        s.send_reply(cx);
        assert_eq!(count(s), before + 1);
        let left = s.state.entries(Section::Messages).len();
        s.trash_thread(cx);
        s.trash_thread(cx);
        assert_eq!(s.state.entries(Section::Messages).len(), left - 1);
        s.start_compose(cx);
        // Sans destinataire, rien ne part et le texte reste
        s.letter.update(cx, |f, cx| f.set_text("Bonjour", cx));
        s.send_letter(cx);
        assert!(s.compose.is_some() && s.notice.is_some());
        let person = s.compose.as_ref().unwrap().people.ready().unwrap()[0].clone();
        s.toggle_recipient(&person, cx);
        s.subject.update(cx, |f, cx| f.set_text("Question", cx));
    });
    cx.run_until_parked();
    shell.update(cx, |s, cx| {
        s.send_letter(cx);
        assert!(s.compose.is_none());
    });
}

#[gpui::test]
fn retirer_un_autre_compte_garde_le_mien(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, Settings::default(), None);
    for _ in 0..2 {
        shell.update(cx, |s, cx| s.remove(Removal::Account("noe".into()), cx));
    }
    cx.run_until_parked();
    shell.update(cx, |s, _| assert_eq!((s.state.accounts.len(), s.state.account().id.as_str()), (1, "camille")));
}

#[test]
fn photo_recadree_en_carre() {
    let dir = tempfile::tempdir().unwrap();
    let (source, target) = (dir.path().join("a.jpg"), dir.path().join("photos/b.png"));
    image::RgbImage::from_pixel(900, 300, image::Rgb([200, 30, 30])).save(&source).unwrap();
    papillon_app::photo::square(&source, &target).unwrap();
    assert_eq!(image::image_dimensions(&target).unwrap(), (320, 320));
    std::fs::write(&source, "pas une image").unwrap();
    assert!(papillon_app::photo::square(&source, &target).is_err());
}

#[gpui::test]
fn menu_lu_sur_une_image(cx: &mut TestAppContext) {
    use papillon_core::canteen::{Course, Day, Dish, Picture};
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("papillon.db");
    let (shell, cx) = open(cx, Settings::default(), Some(Store::open(&path).unwrap()));
    let site = "https://lycee.exemple.fr/cantine";
    let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    let dish = Dish { course: Course::Main, name: "Lasagnes".into(), allergens: "Lait".into() };
    shell.update(cx, |s, cx| {
        s.menu_page.update(cx, |f, cx| f.set_text(site, cx));
        s.save_menu_page(cx);
        let day = Day { date, lunch: vec![dish.clone()], dinner: vec![dish] };
        s.state.canteen.add(site, Picture { hash: "a".into(), days: vec![day] });
        s.save_canteen();
        assert_eq!(s.state.page, Page::Section(Section::Menu));
    });
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.go(Page::Section(Section::Home), cx));
    cx.run_until_parked();
    let saved = || Store::open(&path).unwrap().load::<papillon_core::canteen::Canteen>("canteen").unwrap();
    assert!(saved().knows(site, "a"));
    // Retirer la page efface aussi ses menus
    shell.update(cx, |s, cx| {
        s.menu_page.update(cx, |f, cx| f.set_text("", cx));
        s.save_menu_page(cx);
    });
    assert!(!saved().knows(site, "a"));
}
