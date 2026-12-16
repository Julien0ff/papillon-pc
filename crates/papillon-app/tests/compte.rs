//! Un compte Pronote, de la fenêtre de l'ENT jusqu'aux cours affichés.

#[path = "../../papillon-pronote/tests/faux_serveur/mod.rs"]
mod faux_serveur;

use chrono::NaiveDate;
use faux_serveur::Server;
use gpui::{Entity, TestAppContext, VisualTestContext};
use papillon_app::{
    live::{ACCOUNTS, Removal, cache_key},
    shell::{Shell, bind_keys},
    state::{AppState, Page},
};
use papillon_core::{
    account::{Account, ServiceKind},
    model::{Origin, Section},
    settings::Settings,
};
use papillon_services::{
    ent::Outcome,
    sync::{Cached, Sync},
};
use papillon_store::{Secrets, Store};
use std::sync::Arc;

struct App<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
    server: Server,
    path: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn open<'a>(cx: &'a mut TestAppContext, server: Server) -> App<'a> {
    cx.update(bind_keys);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papillon.db");
    let store = Store::open(&path).unwrap();
    let now = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap().and_hms_opt(10, 20, 0).unwrap();
    let state = AppState::new(Settings::default(), Vec::new(), Default::default(), now);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(state, Some(store), window, cx));
    let network = server.clone();
    let sync = Sync::new(Secrets::default(), move || Box::new(network.clone()), papillon_alise_absent());
    let downloads = dir.path().join("Papillon PC");
    shell.update(cx, |s, _| {
        s.sync = Some(Arc::new(sync));
        s.downloads = Some(downloads);
    });
    App { shell, cx, server, path, _dir: dir }
}

fn papillon_alise_absent() -> impl papillon_services::Pages {
    struct Absent;
    impl papillon_services::Pages for Absent {
        fn page(&self, _: &str, _: &str, _: &str) -> Result<String, papillon_services::AliseError> {
            Ok("<b>14,20 &#128; </b>".into())
        }
    }
    Absent
}

impl App<'_> {
    /// La fenêtre de l'ENT vient de rendre ce résultat.
    fn window(&mut self, outcome: Outcome) {
        self.shell.update(self.cx, |s, cx| {
            let id = s.connection.as_ref().unwrap().id().to_owned();
            s.window_closed(&id, "appareil".into(), outcome, cx);
        });
        self.cx.run_until_parked();
    }

    fn token(&mut self) {
        let token = self.server.state.lock().unwrap().token.clone();
        self.window(Outcome::Pronote { url: "https://demo.fr/pronote".into(), username: "Eleve".into(), token });
    }

    fn calls(&self, name: &str) -> usize {
        self.server.state.lock().unwrap().calls.iter().filter(|(n, _)| n == name).count()
    }
}

#[gpui::test]
fn de_l_ent_aux_cours(cx: &mut TestAppContext) {
    let mut app = open(cx, Server::new("Secret"));
    app.token();
    let service = app.shell.update(app.cx, |s, _| {
        assert!(s.connection.is_none(), "l'écran de connexion se ferme");
        let account = s.state.account();
        assert_eq!((account.first_name.as_str(), account.last_name.as_str()), ("Camille", "DURAND"));
        assert_eq!((account.class_name.as_str(), s.state.data.courses.len()), ("1re 3", 6));
        assert!(!s.syncing());
        s.state.service(ServiceKind::Pronote).unwrap().id.clone()
    });
    // Une seule connexion pour tout ça
    assert_eq!(app.calls("Authentification"), 1);

    // Tout est enregistré, sauf le jeton
    let store = Store::open(&app.path).unwrap();
    assert_eq!(store.load::<Vec<Account>>(ACCOUNTS).unwrap().len(), 1);
    assert_eq!(store.load::<Cached>(&cache_key(&service)).unwrap().data.courses.len(), 6);
    let bytes = std::fs::read(&app.path).unwrap();
    let secret = app.server.state.lock().unwrap().token.clone();
    assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()), "jeton dans la base");

    // Un devoir coché part tout de suite, sans nouvelle connexion
    let id = app.shell.update(app.cx, |s, cx| {
        let id = s.state.data.homework.iter().find(|h| !s.state.is_done(h)).unwrap().id.clone();
        s.toggle_homework(&id, cx);
        id
    });
    app.cx.run_until_parked();
    assert_eq!((app.calls("SaisieTAFFaitEleve"), app.calls("Authentification")), (1, 1));
    assert!(app.server.state.lock().unwrap().done.values().any(|done| *done), "gardé par Pronote");
    app.shell.update(app.cx, |s, cx| s.refresh(true, cx));
    app.cx.run_until_parked();
    assert_eq!(app.calls("SaisieTAFFaitEleve"), 1, "pas de deuxième envoi");
    app.shell.update(app.cx, |s, _| {
        assert!(s.state.is_done(s.state.data.homework.iter().find(|h| h.id == id).unwrap()));
    });

    // Se reconnecter garde le même compte et le même service
    app.shell.update(app.cx, |s, cx| s.connect(ServiceKind::Pronote, None, cx));
    app.token();
    app.shell.update(app.cx, |s, _| {
        assert_eq!(s.state.accounts.len(), 1);
        assert_eq!(s.state.service(ServiceKind::Pronote).unwrap().id, service);
    });

    // La cantine s'ajoute au même compte
    app.shell.update(app.cx, |s, cx| {
        let id = s.state.account().id.clone();
        s.connect(ServiceKind::Alise, Some(id), cx);
    });
    app.window(Outcome::Alise { host: "webparent.paiementdp.com".into(), session: "SESSION".into() });
    app.shell.update(app.cx, |s, _| {
        let cards = &s.state.data.entries[&Section::Cards];
        assert_eq!(cards[0].trailing, "14,20 €");
    });

    // Retirer le compte efface tout
    app.shell.update(app.cx, |s, cx| {
        let id = Removal::Account(s.state.account().id.clone());
        s.remove(id.clone(), cx);
        s.remove(id, cx);
    });
    app.cx.run_until_parked();
    let store = Store::open(&app.path).unwrap();
    assert!(store.load::<Cached>(&cache_key(&service)).is_none());
    let sync = app.shell.update(app.cx, |s, _| s.sync.clone().unwrap());
    assert_eq!(sync.secrets.get(&service).unwrap(), None);
}

#[gpui::test]
fn actualite_lue_puis_son_fichier_ouvert(cx: &mut TestAppContext) {
    let mut app = open(cx, Server::new("Secret"));
    app.token();
    app.shell.update(app.cx, |s, cx| {
        assert!(s.state.entries(Section::News)[0].body.is_empty(), "la liste ne donne que le titre");
        s.go(Page::Section(Section::News), cx);
    });
    app.cx.run_until_parked();
    let news = app.shell.update(app.cx, |s, _| s.state.entries(Section::News)[0].clone());
    assert_eq!((news.body.as_str(), news.files.len()), ("Le forum est ici", 2));
    let asked = app.calls("PageActualites");

    // Le texte lu survit à une mise à jour, sans être redemandé
    app.shell.update(app.cx, |s, cx| s.refresh(true, cx));
    app.cx.run_until_parked();
    let again = app.shell.update(app.cx, |s, _| s.state.entries(Section::News)[0].clone());
    assert_eq!((again.body, app.calls("PageActualites")), (news.body, asked + 1));

    // Le lien va au navigateur, le fichier est enregistré
    let origin = Origin::News(news.id.clone());
    app.shell.update(app.cx, |s, cx| s.open_file(origin.clone(), 1, &news.files[1], cx));
    assert_eq!(app.cx.opened_url().as_deref(), Some("https://exemple.fr/plan"));
    app.shell.update(app.cx, |s, cx| s.open_file(origin, 0, &news.files[0], cx));
    app.cx.run_until_parked();
    let saved = app.path.with_file_name("Papillon PC").join("plan du forum.pdf");
    assert!(saved.is_file());
    assert_eq!(app.cx.opened_path(), Some(saved));
    app.shell.update(app.cx, |s, _| assert_eq!(s.notice, None));
}

#[gpui::test]
fn code_pin_demande(cx: &mut TestAppContext) {
    let mut app = open(cx, Server { double_auth: Some("[3]"), ..Server::new("Secret") });
    app.token();
    for (pin, done) in [("0000", false), ("1234", true)] {
        app.shell.update(app.cx, |s, cx| {
            s.pin.update(cx, |f, cx| f.set_text(pin, cx));
            s.send_pin(cx);
        });
        app.cx.run_until_parked();
        app.shell.update(app.cx, |s, _| assert_eq!(s.connection.is_none(), done, "code {pin}"));
    }
}

#[gpui::test]
fn connexion_refusee_expliquee(cx: &mut TestAppContext) {
    let mut app = open(cx, Server { access: 10, ..Server::new("Secret") });
    app.token();
    app.shell.update(app.cx, |s, _| {
        assert!(s.state.accounts.is_empty());
        assert!(s.connection.as_ref().unwrap().error.as_ref().unwrap().contains("désactivé"));
    });
}

#[gpui::test]
fn messages_lus_repondus_et_jetes(cx: &mut TestAppContext) {
    let mut app = open(cx, Server::new("Secret"));
    app.token();
    let threads = |app: &mut App| app.shell.update(app.cx, |s, _| s.state.entries(Section::Messages).to_vec());
    let before = threads(&mut app);
    assert_eq!(before.len(), 2);

    app.shell.update(app.cx, |s, cx| {
        s.go(Page::Section(Section::Messages), cx);
        s.open_thread(before[0].clone(), cx);
    });
    app.cx.run_until_parked();
    app.shell.update(app.cx, |s, cx| {
        let content = s.thread.as_ref().unwrap().content.ready().expect("conversation lue");
        assert!(content.messages[0].text.contains("Bonjour & bienvenue"));
        // Une réponse vide ne part pas
        s.send_reply(cx);
        assert!(!s.thread.as_ref().unwrap().sending);
        s.reply.update(cx, |f, cx| f.set_text("Merci !", cx));
        s.send_reply(cx);
        // Un double clic n'envoie pas deux fois
        s.send_reply(cx);
    });
    app.cx.run_until_parked();
    app.shell.update(app.cx, |s, cx| {
        assert_eq!(s.reply.read(cx).text(), "", "{:?}", s.notice);
        s.trash_thread(cx);
    });
    assert_eq!(app.server.state.lock().unwrap().sent.len(), 1);
    app.cx.run_until_parked();
    assert_eq!(threads(&mut app).len(), 2, "un seul clic ne supprime rien");
    app.shell.update(app.cx, |s, cx| s.trash_thread(cx));
    app.cx.run_until_parked();
    let after = threads(&mut app);
    assert_eq!((after.len(), after[0].title.as_str()), (1, before[1].title.as_str()));
    app.shell.update(app.cx, |s, _| assert!(s.thread.is_none()));
}

/// Une version 0.3.0 publiée, dont l'installateur pose un fichier dans le dossier personnel.
#[cfg(target_os = "linux")]
mod mise_a_jour {
    use super::*;
    use papillon_app::update::Progress;
    use papillon_services::update::{Updater, Web};
    use sha2::{Digest, Sha256};
    use std::{path::Path, process::Command, time::Duration};

    struct GitHub(Vec<u8>);

    impl Web for GitHub {
        fn get(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
            if !url.contains("api.github.com") {
                return Ok(Some(self.0.clone()));
            }
            let page = "https://github.com/Julien0ff/papillon-pc/releases/";
            let name = "papillon-pc-0.3.0-linux-x86_64.tar.gz";
            let digest: String = Sha256::digest(&self.0).iter().map(|b| format!("{b:02x}")).collect();
            let asset = serde_json::json!({
                "name": name,
                "browser_download_url": format!("{page}download/v0.3.0/{name}"),
                "digest": format!("sha256:{digest}"),
            });
            let answer = serde_json::json!({
                "tag_name": "v0.3.0", "html_url": format!("{page}tag/v0.3.0"), "assets": [asset],
            });
            Ok(Some(answer.to_string().into_bytes()))
        }
    }

    fn prepare(app: &mut App, program: &Path) {
        let dir = app.path.with_file_name("source");
        std::fs::create_dir_all(dir.join("papillon")).unwrap();
        let script = "mkdir -p \"$HOME/.local/bin\" && echo neuf > \"$HOME/.local/bin/papillon-pc\"";
        std::fs::write(dir.join("papillon/installer.sh"), script).unwrap();
        let mut tar = Command::new("tar");
        tar.arg("-czf").arg(dir.join("a.tar.gz")).arg("-C").arg(&dir).arg("papillon");
        assert!(tar.status().unwrap().success());
        let web = GitHub(std::fs::read(dir.join("a.tar.gz")).unwrap());
        let home = app.path.with_file_name("maison");
        let updater = Updater::new(web, "0.2.0", program.into(), home);
        let folder = app.path.with_file_name("donnees");
        app.shell.update(app.cx, |s, _| (s.updater, s.folder) = (Some(Arc::new(updater)), Some(folder)));
    }

    #[gpui::test]
    fn bouton_puis_redemarrage(cx: &mut TestAppContext) {
        let mut app = open(cx, Server::new("Secret"));
        let program = app.path.with_file_name("maison").join(".local/bin/papillon-pc");
        prepare(&mut app, &program);
        let mut restart = app.cx.expect_restart();
        app.shell.update(app.cx, |s, cx| s.check_update(false, cx));
        app.cx.run_until_parked();
        app.shell.update(app.cx, |s, _| assert_eq!(s.release.as_ref().unwrap().version, "0.3.0"));
        assert!(!program.exists(), "sans l'option, rien ne s'installe sans clic");
        app.shell.update(app.cx, |s, cx| s.update_now(false, cx));
        app.cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "neuf\n");
        assert_eq!(restart.try_recv().unwrap().unwrap().0, Some(program));
    }

    #[gpui::test]
    fn a_l_ouverture_sans_couper_un_texte_ni_tourner_en_rond(cx: &mut TestAppContext) {
        let mut app = open(cx, Server::new("Secret"));
        let program = app.path.with_file_name("maison").join(".local/bin/papillon-pc");
        prepare(&mut app, &program);
        let mut restart = app.cx.expect_restart();
        app.shell.update(app.cx, |s, cx| {
            s.change(cx, |s| s.settings.auto_update = true);
            s.reply.update(cx, |f, cx| f.set_text("Bonjour", cx));
            s.check_update(false, cx);
        });
        app.cx.run_until_parked();
        app.shell.update(app.cx, |s, cx| {
            assert!(matches!(s.progress, Progress::Working(step) if step.contains("écrire")));
            s.reply.update(cx, |f, cx| f.set_text("", cx));
        });
        app.cx.executor().advance_clock(Duration::from_secs(1));
        app.cx.run_until_parked();
        assert_eq!(restart.try_recv().unwrap().unwrap().0, Some(program.clone()));

        // Relancée avec l'ancienne version : elle propose, mais n'insiste pas
        std::fs::remove_file(&program).unwrap();
        app.shell.update(app.cx, |s, cx| {
            s.progress = Progress::Idle;
            s.check_update(false, cx);
        });
        app.cx.run_until_parked();
        assert!(!program.exists());
        app.shell.update(app.cx, |s, _| assert!(s.release.is_some()));
    }

    #[gpui::test]
    fn paquet_du_systeme_ouvre_la_page(cx: &mut TestAppContext) {
        let mut app = open(cx, Server::new("Secret"));
        prepare(&mut app, Path::new("/usr/bin/papillon-pc"));
        app.shell.update(app.cx, |s, cx| {
            s.change(cx, |s| s.settings.auto_update = true);
            s.check_update(false, cx);
        });
        app.cx.run_until_parked();
        assert_eq!(app.cx.opened_url(), None);
        app.shell.update(app.cx, |s, cx| s.update_now(false, cx));
        let page = "https://github.com/Julien0ff/papillon-pc/releases/tag/v0.3.0";
        assert_eq!(app.cx.opened_url().as_deref(), Some(page));
    }
}

#[gpui::test]
fn cle_groq_rangee_puis_retiree(cx: &mut TestAppContext) {
    use papillon_services::groq::SECRET;
    let App { shell, cx, .. } = open(cx, Server::new("Secret"));
    let key = "gsk_abcdefghijklmnopqrstuvwxyz";
    for (typed, kept) in [("bonjour", None), (key, Some(key))] {
        shell.update(cx, |s, cx| {
            s.groq_key.update(cx, |f, cx| f.set_text(typed, cx));
            s.save_groq_key(cx);
        });
        cx.run_until_parked();
        shell.update(cx, |s, cx| {
            assert_eq!(s.sync.as_ref().unwrap().secrets.get(SECRET).unwrap().as_deref(), kept);
            assert_eq!(s.state.settings.read_menu, kept.is_some());
            // Elle ne va ni dans les réglages, ni à l'écran
            assert!(!serde_json::to_string(&s.state.settings).unwrap().contains("gsk_"));
            assert_eq!(s.groq_key.read(cx).text().is_empty(), kept.is_some());
        });
    }
    shell.update(cx, |s, cx| s.remove_groq_key(cx));
    cx.run_until_parked();
    shell.update(cx, |s, _| {
        assert_eq!(s.sync.as_ref().unwrap().secrets.get(SECRET).unwrap(), None);
        assert!(!s.state.settings.read_menu);
    });
}
