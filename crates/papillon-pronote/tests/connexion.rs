//! Connexion contre un faux serveur qui applique les mêmes règles de chiffrement que PRONOTE.

use chrono::NaiveDate;
use papillon_core::model::{Origin, Section};
use papillon_pronote::*;
mod faux_serveur;
use faux_serveur::Server;

fn auth(token: &str) -> Auth {
    Auth {
        url: "https://demo.fr/pronote".into(),
        username: "Eleve".into(),
        token: token.into(),
        device_uuid: "appareil".into(),
        navigator_id: None,
    }
}

fn ready(login: Login) -> (Box<Client>, Auth) {
    match login {
        Login::Ready(client, auth) => (client, auth),
        Login::Check(_) => panic!("vérification inattendue"),
    }
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2025, 10, 7).unwrap()
}

#[test]
fn chaque_connexion_donne_un_nouveau_jeton() {
    let server = Server::new("Secret");
    let (mut client, next) = ready(login_token(&auth("Secret"), Box::new(server.clone())).unwrap());
    // Rien d'autre n'est demandé tant que le nouveau jeton n'est pas rendu
    assert_eq!(server.state.lock().unwrap().calls.last().unwrap().0, "Authentification");
    let student = client.student().unwrap();
    assert_eq!((student.name.as_str(), student.class.as_str()), ("DURAND Camille", "1re 3"));
    assert_eq!((next.token.as_str(), next.navigator_id.as_deref()), ("JETON6", Some("nav")));
    // L'ancien jeton ne sert plus, le nouveau marche
    assert_eq!(login_token(&auth("Secret"), Box::new(server.clone())).err(), Some(PronoteError::Credentials));
    ready(login_token(&next, Box::new(server)).unwrap());
}

#[test]
fn serveur_sans_chiffrement() {
    let server =
        Server { page: "<a>PRONOTE 2025.2.8</a> Start({h:42,a:6})".into(), encrypted: false, ..Server::new("Secret") };
    ready(login_token(&auth("Secret"), Box::new(server)).unwrap());
}

#[test]
fn refus_et_pages_d_erreur() {
    let try_with = |server: Server| login_token(&auth("Secret"), Box::new(server)).err().unwrap();
    assert_eq!(try_with(Server { access: 10, ..Server::new("Secret") }), PronoteError::Disabled);
    assert_eq!(try_with(Server { access: 2, ..Server::new("Secret") }), PronoteError::AccessDenied);
    let page = |p: &str| Server { page: p.into(), ..Server::new("Secret") };
    assert_eq!(try_with(page("Votre adresse IP est provisoirement suspendue")), PronoteError::IpSuspended);
    assert_eq!(try_with(page("<html>en travaux</html>")), PronoteError::Unavailable);
    assert_eq!(try_with(page("")), PronoteError::Unavailable);
}

#[test]
fn rubriques_lues_et_rubrique_en_panne() {
    let server = Server { news: false, ..Server::new("Secret") };
    let (mut client, _) = ready(login_token(&auth("Secret"), Box::new(server.clone())).unwrap());
    let loaded = client.load("svc", day()).unwrap();
    assert_eq!(
        loaded.sections,
        [Section::Home, Section::Courses, Section::Tasks, Section::Grades, Section::Messages, Section::News]
    );
    // Seules les actualités échouent, et le reste est là
    assert_eq!(loaded.problems, [(Section::News, PronoteError::Unavailable)]);
    let data = loaded.data;
    assert_eq!(data.courses.len(), 6);
    assert_eq!(data.courses[0].start.format("%H:%M").to_string(), "09:00");
    assert!(data.courses.iter().all(|c| c.end > c.start && !c.teacher.is_empty()));
    assert!(data.homework.iter().any(|h| h.text.starts_with("Rédaction : raconter en 300 mots")));
    assert!(data.grades.iter().any(|g| g.value == Some(19.0) && g.out_of == 20.0 && g.title == "1er devoir"));
    // Chaque cours, devoir et note renvoie à une matière connue
    let known = |id: &str| data.subjects.iter().any(|s| s.id == id);
    assert!(data.courses.iter().all(|c| known(&c.subject_id)));
    assert!(data.homework.iter().all(|h| known(&h.subject_id)));
    assert!(data.grades.iter().all(|g| known(&g.subject_id)));
}

#[test]
fn cocher_un_devoir_envoie_l_identifiant_de_la_session() {
    let server = Server::new("Secret");
    let (mut client, _) = ready(login_token(&auth("Secret"), Box::new(server.clone())).unwrap());
    let homework = client.load("svc", day()).unwrap().data.homework;
    let wanted = (homework[0].id.clone(), !homework[0].done);
    let kept = client.set_done("svc", &[wanted.clone(), ("disparu".into(), true)], day()).unwrap();
    assert!(kept.contains(&wanted), "état relu après l'envoi");
    let calls = server.state.lock().unwrap().calls.clone();
    let (name, data) = &calls[calls.len() - 2];
    assert_eq!(name, "SaisieTAFFaitEleve");
    assert_eq!(data["listeTAF"][0]["TAFFait"], !homework[0].done);
    assert_eq!(data["listeTAF"].as_array().unwrap().len(), 1);
    assert!(data["listeTAF"][0]["N"].as_str().unwrap().starts_with("147#"));
    // Rien à changer : rien n'est envoyé
    client.set_done("svc", &[wanted], day()).unwrap();
    let sent = |c: &&(String, serde_json::Value)| c.0 == "SaisieTAFFaitEleve";
    assert_eq!(server.state.lock().unwrap().calls.iter().filter(sent).count(), 1);
}

/// Une connexion neuve doit suffire à chaque action : c'est le cas après une reconnexion.
#[test]
fn chaque_action_marche_sur_une_connexion_neuve() {
    let server = Server::new("Secret");
    let mut auth = auth("Secret");
    let mut fresh = || {
        let (client, next) = ready(login_token(&auth, Box::new(server.clone())).unwrap());
        auth = next;
        client
    };
    let data = fresh().load("svc", day()).unwrap().data;
    let h = &data.homework[0];
    assert!(fresh().set_done("svc", &[(h.id.clone(), !h.done)], day()).unwrap().contains(&(h.id.clone(), !h.done)));
    let threads = fresh().threads("svc").unwrap();
    assert_eq!(fresh().conversation(&threads[0], "svc").unwrap().messages.len(), 1);
    fresh().trash(&threads[0], "svc").unwrap();
    assert!(!fresh().recipients().unwrap().is_empty());
    let news = &data.entries[&Section::News][0];
    assert_eq!(fresh().article(&news.id, "svc").unwrap().1.len(), 2);
}

#[test]
fn actualite_ouverte_avec_son_texte_et_ses_fichiers() {
    let server = Server::new("Secret");
    let (mut client, _) = ready(login_token(&auth("Secret"), Box::new(server)).unwrap());
    let data = client.load("svc", day()).unwrap().data;
    let news = &data.entries[&Section::News][0];
    assert_eq!((news.title.as_str(), news.body.as_str()), ("Forum", ""), "la liste ne donne que le titre");
    let (body, files) = client.article(&news.id, "svc").unwrap();
    assert_eq!(body, "Le forum est ici");
    let seen: Vec<_> = files.iter().map(|f| (f.name.as_str(), f.url.as_deref())).collect();
    assert_eq!(seen, [("plan du forum.pdf", None), ("ici", Some("https://exemple.fr/plan"))]);

    let origin = Origin::News(news.id.clone());
    let got = client.file(&origin, (0, "plan du forum.pdf"), "svc", day()).unwrap();
    assert_eq!(String::from_utf8(got).unwrap(), r#"{"N":"f#1","Actif":true} plan%20du%20forum.pdf?Session=42"#);
    assert_eq!(client.file(&origin, (0, "autre.pdf"), "svc", day()), Err(PronoteError::ItemGone));
    assert_eq!(client.article("disparue", "svc"), Err(PronoteError::ItemGone));
}

#[test]
fn messages_lus_repondus_et_jetes() {
    let server = Server::new("Secret");
    let (mut client, _) = ready(login_token(&auth("Secret"), Box::new(server.clone())).unwrap());
    let threads = client.threads("svc").unwrap();
    assert_eq!((threads[0].title.as_str(), threads[0].body.as_str(), threads[0].unread), ("Sortie", "Mme Moreau", 1));
    let read = client.conversation(&threads[0], "svc").unwrap();
    assert_eq!(
        (read.messages[0].text.as_str(), read.reply.as_deref()),
        ("Bonjour & bienvenue", Some("Envoyer à Mme Moreau"))
    );
    // Le bouton montré n'est plus celui du serveur : rien ne part
    assert_eq!(client.reply(&threads[0], "svc", "Envoyer à tous", "Merci"), Err(PronoteError::AccessDenied));
    assert!(server.state.lock().unwrap().sent.is_empty());
    client.reply(&threads[0], "svc", "Envoyer à Mme Moreau", "Merci").unwrap();
    let last = client.conversation(&threads[0], "svc").unwrap().messages.pop().unwrap();
    assert_eq!((last.author, last.text.as_str()), (None, "Merci"));
    client.trash(&threads[0], "svc").unwrap();
    assert_eq!(client.trash(&threads[0], "svc"), Err(PronoteError::ThreadGone));
    assert_eq!(server.state.lock().unwrap().threads, ["Exposé"]);

    let people = client.recipients().unwrap();
    let names: Vec<_> = people.iter().map(|p| (p.name.as_str(), p.detail.as_str())).collect();
    assert_eq!(names, [("Mme Moreau", "SVT"), ("Vie scolaire", "SVT")]);
    client.write(&people[..1], "Question", "Bonjour").unwrap();
    assert!(client.write(&[], "Question", "Bonjour").is_err());
    assert_eq!(client.threads("svc").unwrap().len(), 2);
}

#[test]
fn code_pin_faux_puis_juste() {
    let server = Server { double_auth: Some("[3]"), ..Server::new("Secret") };
    let Login::Check(check) = login_token(&auth("Secret"), Box::new(server)).unwrap() else { panic!("vérification") };
    assert!(check.needs_pin);
    let Err(check) = check.answer(Some("0000"), "Papillon PC").unwrap() else { panic!("mauvais code accepté") };
    let Ok(login) = check.answer(Some("1234"), "Papillon PC").unwrap() else { panic!("bon code refusé") };
    assert_eq!(ready(login).1.token, "JETON-APRES-VERIFICATION");
}

#[test]
fn verification_impossible_dans_l_appli() {
    let server = Server { double_auth: Some("[0,1]"), ..Server::new("Secret") };
    assert_eq!(login_token(&auth("Secret"), Box::new(server)).err(), Some(PronoteError::UnsupportedCheck));
}

/// Serveur de démonstration public d'Index Éducation : `cargo test -p papillon-pronote -- --ignored`
#[test]
#[ignore = "utilise internet"]
fn serveur_de_demonstration() {
    let demo = Auth {
        url: "https://demo.index-education.net/pronote".into(),
        username: "demonstration".into(),
        token: "pronotevs".into(),
        device_uuid: "papillon-pc-essai".into(),
        navigator_id: None,
    };
    // Ce serveur n'enregistre rien : le jeton qu'il donne est refusé ensuite. On s'arrête donc au mot de passe.
    let (mut client, next) =
        login_password(&demo, Box::new(Web::default())).map(ready).unwrap_or_else(|e| panic!("{e}"));
    assert!(!next.token.is_empty());
    println!("{:?}", client.student().unwrap().class);
    let loaded = client.load("demo", chrono::Local::now().date_naive()).unwrap();
    println!("rubriques {:?}\nproblèmes {:?}", loaded.sections, loaded.problems);
    let d = &loaded.data;
    println!("{} cours, {} devoirs, {} notes", d.courses.len(), d.homework.len(), d.grades.len());
    println!("{:?}\n{:#?}", d.subjects.iter().map(|s| &s.name).collect::<Vec<_>>(), d.courses.first());
    println!("{:#?}", d.entries.iter().map(|(s, e)| (s, e.len(), e.first())).collect::<Vec<_>>());
    println!("moyenne {:?}, {:#?}", d.average, d.absences);
    assert!(!d.courses.is_empty());
    let joined = d.homework.iter().flat_map(|h| h.files.iter().enumerate().map(move |f| (h, f)));
    for (h, (i, f)) in joined.filter(|(_, (_, f))| f.url.is_none()).take(3) {
        let got = client.file(&Origin::Homework(h.id.clone()), (i, &f.name), "demo", chrono::Local::now().date_naive());
        println!(
            "fichier {:?} : {:?}",
            f.name,
            got.map(|b| (b.len(), String::from_utf8_lossy(&b[..b.len().min(8)]).into_owned()))
        );
    }
    println!("liens {:?}", d.homework.iter().flat_map(|h| &h.files).filter(|f| f.url.is_some()).collect::<Vec<_>>());
    // Un devoir coché est-il gardé ? On le remet ensuite comme avant.
    let today = chrono::Local::now().date_naive();
    if let Some(h) = d.homework.first() {
        for done in [!h.done, h.done] {
            let kept = client.set_done("demo", &[(h.id.clone(), done)], today).unwrap();
            println!("devoir mis à {done}, gardé : {}", kept.contains(&(h.id.clone(), done)));
        }
    }
}
