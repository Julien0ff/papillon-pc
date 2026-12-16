//! Dessine chaque écran dans un fichier PNG, sans ouvrir de fenêtre.
//! `cargo run -p papillon-app --example captures --features captures -- DOSSIER`

use chrono::NaiveDate;
use gpui::{AppContext, HeadlessAppContext, px, size};
use papillon_app::{
    live::{Connection, Step},
    mail::Load,
    shell::Shell,
    state::{AppState, Detail, Page},
    update::Progress,
};
use papillon_core::{
    account::ServiceKind,
    canteen::{Course, Day, Dish, Picture},
    color::Rgb,
    model::{File, Section},
    settings::{Accent, Settings, ThemeMode, Wallpaper},
};
use papillon_services::demo;
use papillon_services::update::{Asset, Release};
use papillon_ui::assets::{Assets, load_fonts};
use std::{path::PathBuf, sync::Arc, time::Duration};

/// Menu inventé, comme s'il avait été lu sur une image.
fn canteen(s: &mut Shell) {
    let site = "https://lycee.exemple.fr/cantine";
    let dish = |course, name: &str, allergens: &str| Dish { course, name: name.into(), allergens: allergens.into() };
    let day = |d| Day {
        date: NaiveDate::from_ymd_opt(2026, 12, d).expect("date valide"),
        lunch: vec![
            dish(Course::Starter, "Carottes râpées au citron", "Moutarde"),
            dish(Course::Starter, "Soupe de potiron", "Lait"),
            dish(Course::Main, "Lasagnes aux légumes", "Gluten, lait, œufs"),
            dish(Course::Main, "Filet de merlu, sauce à l'aneth", "Poisson, lait"),
            dish(Course::Side, "Haricots verts", ""),
            dish(Course::Side, "Riz pilaf", ""),
            dish(Course::Dairy, "Yaourt nature", "Lait"),
            dish(Course::Dessert, "Tarte aux pommes", "Gluten, œufs, lait"),
            dish(Course::Dessert, "Clémentine", ""),
        ],
        dinner: if d == 18 {
            vec![]
        } else {
            vec![dish(Course::Main, "Gratin de pâtes", "Gluten, lait"), dish(Course::Dessert, "Compote", "")]
        },
    };
    s.state.set_menu_page(Some(site.into()));
    s.state.settings.read_menu = true;
    s.state.canteen.add(site, Picture { hash: "a".into(), days: (14..19).map(day).collect() });
    let found = vec![File { name: "Image du menu".into(), url: Some("https://lycee.exemple.fr/menu.png".into()) }];
    s.menus = Some((site.into(), Load::Ready(found)));
}

fn main() -> anyhow::Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "target/captures".into()));
    std::fs::create_dir_all(&folder)?;
    let light = Settings { theme: ThemeMode::Light, ..Default::default() };
    let dark = Settings { theme: ThemeMode::Dark, ..Default::default() };
    let mut gradient = Settings { theme: ThemeMode::Light, accent: Accent::Violet, ..Default::default() };
    gradient.account_mut("camille").wallpaper =
        Wallpaper::Gradient { colors: vec![Rgb(0xDD007D), Rgb(0x5F27CD), Rgb(0x48B7E8)], seed: 7 };
    let noe = Settings { active_account: "noe".into(), accent: Accent::Blue, ..light.clone() };
    let page = |s| Page::Section(s);
    let at = |h, m| NaiveDate::from_ymd_opt(2026, 12, 15).and_then(|d| d.and_hms_opt(h, m, 0)).expect("date valide");
    type Setup = Box<dyn FnOnce(&mut Shell)>;
    let shots: Vec<(&str, Settings, (f32, f32), Setup)> = vec![
        ("accueil-clair", light.clone(), (1440., 900.), Box::new(|_| {})),
        ("accueil-sombre", dark.clone(), (1440., 900.), Box::new(|_| {})),
        ("accueil-petit", light.clone(), (900., 1300.), Box::new(|_| {})),
        ("accueil-degrade", gradient.clone(), (1440., 900.), Box::new(|_| {})),
        ("accueil-noe", noe, (1440., 900.), Box::new(|s| s.accounts_open = true)),
        (
            "accueil-mercredi",
            light.clone(),
            (1440., 900.),
            Box::new(move |s| {
                s.state.set_now(at(16, 0));
                let day = s.state.week_days()[2];
                s.state.select_day(day);
                s.notice = Some(
                    "Ton devoir n'est pas encore à jour dans Pronote. Pronote refuse l'accès à cette page.".into(),
                );
            }),
        ),
        ("cours-clair", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Courses)))),
        (
            "cours-detail",
            dark.clone(),
            (1440., 900.),
            Box::new(move |s| {
                s.state.go(page(Section::Courses));
                let id = s.state.courses_on(s.state.day)[2].id.clone();
                s.state.detail = Some(Detail::Course(id));
            }),
        ),
        ("taches", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Tasks)))),
        ("notes", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Grades)))),
        ("notes-sombre", dark.clone(), (900., 900.), Box::new(move |s| s.state.go(page(Section::Grades)))),
        ("bienvenue", light.clone(), (1440., 900.), Box::new(|s| drop(s.state.accounts.drain(..)))),
        (
            "bienvenue-sombre",
            dark.clone(),
            (900., 640.),
            Box::new(|s| {
                s.state.accounts.clear();
                if let Some(c) = &mut s.connection {
                    c.step = Step::Pin { check: None, wrong: true };
                }
            }),
        ),
        (
            "nouvelle-tache",
            light.clone(),
            (1440., 900.),
            Box::new(move |s| {
                s.state.go(page(Section::Tasks));
                s.new_task = Some((s.state.data.subjects[0].id.clone(), 1));
            }),
        ),
        ("accueil-nuit", light.clone(), (1440., 900.), Box::new(move |s| s.state.set_now(at(22, 10)))),
        ("accueil-matin", light.clone(), (1440., 900.), Box::new(move |s| s.state.set_now(at(8, 5)))),
        (
            "accueil-survol",
            light.clone(),
            (1440., 900.),
            Box::new(|s| {
                s.scrub = Some(6);
                let id = s.state.data.homework[0].id.clone();
                s.state.toggle_homework(&id);
                s.just_checked.insert(id);
            }),
        ),
        (
            "tache-detail",
            light.clone(),
            (1440., 900.),
            Box::new(|s| s.state.detail = Some(Detail::Task(s.state.data.homework[2].id.clone()))),
        ),
        (
            "tache-fichiers",
            light.clone(),
            (1440., 900.),
            Box::new(|s| {
                let id = s.state.data.homework.iter().find(|h| !h.files.is_empty()).map(|h| h.id.clone());
                s.state.detail = id.map(Detail::Task);
            }),
        ),
        (
            "tache-doublon",
            dark.clone(),
            (1440., 900.),
            Box::new(move |s| {
                s.state.go(page(Section::Tasks));
                let id = s.state.tasks().find(|h| s.state.copies(h).len() > 1).map(|h| h.id.clone());
                s.state.detail = id.map(Detail::Task);
            }),
        ),
        (
            "note-detail",
            light.clone(),
            (1440., 900.),
            Box::new(move |s| {
                s.state.go(page(Section::Grades));
                s.state.detail = Some(Detail::Grade(s.state.data.grades[14].id.clone()));
            }),
        ),
        ("messages", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Messages)))),
        ("message-ouvert", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Messages)))),
        ("message-nouveau", dark.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Messages)))),
        ("actualites", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::News)))),
        (
            "actualite-fichier",
            light.clone(),
            (1440., 900.),
            Box::new(move |s| {
                s.state.go(page(Section::News));
                s.reading = Some(s.state.entries(Section::News)[1].id.clone());
            }),
        ),
        (
            "menu-site",
            light.clone(),
            (1440., 900.),
            Box::new(move |s| {
                s.state.set_menu_page(Some("https://lycee.exemple.fr/cantine".into()));
                s.state.go(page(Section::Menu));
                let file = |n: &str| File { name: n.into(), url: Some("https://lycee.exemple.fr/menu.pdf".into()) };
                let found = vec![file("Menu du 14 au 18 décembre"), file("Menu du 7 au 11 décembre")];
                s.menus = Some(("https://lycee.exemple.fr/cantine".into(), Load::Ready(found)));
            }),
        ),
        (
            "menu-image",
            light.clone(),
            (1440., 900.),
            Box::new(move |s| {
                canteen(s);
                s.state.go(page(Section::Menu));
            }),
        ),
        (
            "menu-image-sombre",
            dark.clone(),
            (900., 1000.),
            Box::new(move |s| {
                canteen(s);
                s.state.settings.read_menu = false;
                s.state.go(page(Section::Menu));
            }),
        ),
        ("accueil-menu", light.clone(), (1440., 900.), Box::new(canteen)),
        (
            "mise-a-jour",
            light.clone(),
            (1440., 2700.),
            Box::new(|s| {
                s.state.go(Page::Settings);
                let asset = Some(Asset { url: String::new(), sha256: String::new() });
                s.release = Some(Release { version: "0.3.0".into(), page: String::new(), asset });
                s.progress = Progress::Checked("La version 0.3.0 est disponible.".into());
            }),
        ),
        ("absences", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Absences)))),
        ("absences-sombre", dark.clone(), (900., 900.), Box::new(move |s| s.state.go(page(Section::Absences)))),
        ("carte", light.clone(), (1440., 900.), Box::new(move |s| s.state.go(page(Section::Cards)))),
        ("carte-sombre", dark.clone(), (900., 900.), Box::new(move |s| s.state.go(page(Section::Cards)))),
        (
            "reglages",
            gradient,
            (1440., 2100.),
            Box::new(|s| {
                s.state.go(Page::Settings);
                s.edited_subject = Some(s.state.data.subjects[0].id.clone());
            }),
        ),
    ];
    let only = std::env::args().nth(2);
    for (name, settings, (w, h), setup) in shots {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("SN Pro"));
        let mut cx =
            HeadlessAppContext::with_platform(text, Arc::new(Assets), gpui_platform::current_headless_renderer);
        cx.update(|cx| load_fonts(cx))?;
        let now = NaiveDate::from_ymd_opt(2026, 12, 15).and_then(|d| d.and_hms_opt(10, 21, 0)).expect("date valide");
        let window = cx.open_window(size(px(w), px(h)), |window, cx| {
            cx.new(|cx| {
                let mut shell =
                    Shell::new(AppState::new(settings, demo::accounts(), Default::default(), now), None, window, cx);
                if name.starts_with("bienvenue") {
                    shell.connection = Some(Connection::new(ServiceKind::Pronote, None));
                }
                shell.show_bar = true;
                setup(&mut shell);
                match name {
                    "message-ouvert" => {
                        let entry = shell.state.entries(Section::Messages)[0].clone();
                        shell.open_thread(entry, cx);
                    }
                    "message-nouveau" => shell.start_compose(cx),
                    _ => {}
                }
                shell
            })
        })?;
        // Laisse les animations d'entrée se terminer, à l'horloge réelle et à l'horloge simulée
        for _ in 0..24 {
            cx.advance_clock(Duration::from_millis(100));
            std::thread::sleep(Duration::from_millis(70));
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                let _ = window.draw(cx);
            })?;
        }
        let path = folder.join(format!("{name}.png"));
        cx.capture_screenshot(window.into())?.save(&path)?;
        println!("{}", path.display());
    }
    Ok(())
}
