use papillon_core::settings::{Accent, Settings};
use papillon_store::Store;

fn violet() -> Settings {
    Settings { accent: Accent::Violet, active_account: "noe".into(), ..Default::default() }
}

#[test]
fn les_reglages_survivent_a_la_fermeture() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sous/dossier/papillon.db");
    let store = Store::open(&path).unwrap();
    assert_eq!(store.load_settings(), Settings::default());
    store.save_settings(&Settings::default()).unwrap();
    store.save_settings(&violet()).unwrap();
    drop(store);
    assert_eq!(Store::open(&path).unwrap().load_settings(), violet());
}

#[test]
fn json_invalide_donne_les_reglages_par_defaut() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papillon.db");
    let store = Store::open(&path).unwrap();
    for bad in ["pas du json", r#"{"accent":"Turquoise"}"#] {
        store.put("settings", bad).unwrap();
        assert_eq!(store.load_settings(), Settings::default());
    }
}

#[test]
fn base_illisible_mise_de_cote() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papillon.db");
    std::fs::write(&path, "ceci n'est pas une base SQLite, vraiment pas du tout").unwrap();
    let (store, recovered) = Store::open_or_recover(&path);
    assert!(recovered);
    store.save_settings(&violet()).unwrap();
    assert_eq!(store.load_settings(), violet());
    let kept = std::fs::read_to_string(dir.path().join("papillon.db.illisible")).unwrap();
    assert!(kept.starts_with("ceci"));
    drop(store);
    assert!(!Store::open_or_recover(&path).1);
}

#[test]
fn chemin_inaccessible_fonctionne_en_memoire() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("fichier");
    std::fs::write(&file, "x").unwrap();
    let (store, recovered) = Store::open_or_recover(&file.join("papillon.db"));
    assert!(recovered);
    store.save_settings(&violet()).unwrap();
    assert_eq!(store.load_settings(), violet());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "x");
}
