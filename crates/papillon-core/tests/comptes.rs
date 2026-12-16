use papillon_core::account::ServiceKind;
use papillon_core::color::Rgb;
use papillon_core::settings::{Accent, GradeScale, Settings, Wallpaper};

#[test]
fn reglages_aller_retour() {
    let mut s = Settings { accent: Accent::Violet, ..Default::default() };
    s.account_mut("camille").wallpaper = Wallpaper::Gradient { colors: vec![Rgb(0xDD007D), Rgb(0x48B7E8)], seed: 7 };
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
}

#[test]
fn json_vide_donne_les_reglages_par_defaut() {
    let s: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(s, Settings::default());
    assert_eq!(s.accent.color(), Rgb(0x29947A));
    assert_eq!(s.account("inconnu").wallpaper, Wallpaper::Landscape);
}

#[test]
fn bareme() {
    assert_eq!(GradeScale::Twenty.format(15.0, 20.0), ("15".into(), "/20".into()));
    assert_eq!(GradeScale::Percent.format(15.0, 20.0), ("75".into(), "%".into()));
    assert_eq!(GradeScale::Ten.format(15.5, 20.0), ("7,75".into(), "/10".into()));
    // Comme Papillon, une note qui n'est pas sur 20 garde son barème
    assert_eq!(GradeScale::Ten.format(7.0, 10.0), ("7".into(), "/10".into()));
    assert_eq!(GradeScale::Five.format(30.0, 40.0), ("30".into(), "/40".into()));
}

#[test]
fn cantines_reconnues() {
    assert!(ServiceKind::Alise.is_canteen());
    assert!(!ServiceKind::Pronote.is_canteen());
}

#[test]
fn fond_image_disparu_revient_au_paysage() {
    let gone = Wallpaper::Image { path: "/nulle/part/photo.png".into() };
    assert_eq!(gone.effective(), Wallpaper::Landscape);
    assert_eq!(Wallpaper::Gradient { colors: vec![], seed: 1 }.effective(), Wallpaper::Landscape);
}

#[test]
fn le_fond_est_propre_a_chaque_compte() {
    let mut s = Settings::default();
    s.account_mut("camille").wallpaper = Wallpaper::Gradient { colors: vec![Rgb(1)], seed: 1 };
    assert_eq!(s.account("noe").wallpaper, Wallpaper::Landscape);
}
