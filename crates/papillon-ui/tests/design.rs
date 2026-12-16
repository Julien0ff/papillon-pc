use gpui::AssetSource;
use papillon_core::color::{GRADIENT_PALETTE, Rgb};
use papillon_core::settings::{Accent, Settings, ThemeMode};
use papillon_ui::{
    assets::{Assets, ICONS},
    mesh,
    theme::{Theme, course_colors},
};

#[test]
fn toutes_les_icones_existent() {
    for name in ICONS {
        let file = Assets.load(&format!("icons/{name}.svg")).unwrap().unwrap_or_else(|| panic!("{name} manque"));
        assert!(std::str::from_utf8(&file).unwrap().contains("<svg"), "{name}");
    }
    assert!(Assets.load("icons/rien.svg").unwrap().is_none());
    assert_eq!(papillon_ui::assets::fonts().len(), 17);
}

#[test]
fn couleurs_de_cours_comme_papillon() {
    let c = Rgb(0x3568D4);
    let light = course_colors(c, false, false);
    assert_eq!((light.top, light.bottom, light.ink), (c.adjust(0.85), c.adjust(0.6), c.adjust(-0.5)));
    let dark = course_colors(c, true, false);
    assert_eq!((dark.top, dark.bottom, dark.ink), (c.adjust(-0.7), c.adjust(-0.8), c.adjust(0.45)));
    assert_eq!(course_colors(c, false, true), course_colors(Rgb(0xD94B64), false, true));
}

#[test]
fn textes_lisibles_pour_chaque_couleur_et_theme() {
    for accent in Accent::ALL {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let t = Theme::new(&Settings { accent, theme: mode, ..Default::default() }, false);
            assert!(t.fill.contrast(t.on_fill) >= 4.5, "{accent:?} {mode:?} bouton");
            assert!(t.accent_text.contrast(t.item) >= 4.5, "{accent:?} {mode:?} texte");
        }
    }
}

#[test]
fn theme_automatique_suit_le_systeme() {
    let s = Settings::default();
    assert!(Theme::new(&s, true).dark && !Theme::new(&s, false).dark);
}

#[test]
fn degrade_reproductible() {
    let colors = &GRADIENT_PALETTE[..3];
    let a = mesh::pixels(colors, 42, 60, 30);
    assert_eq!(a.len(), 60 * 30 * 4);
    assert_eq!(a, mesh::pixels(colors, 42, 60, 30));
    assert_ne!(a, mesh::pixels(colors, 43, 60, 30));
    assert!(a.chunks(4).all(|p| p[3] == 255));
    assert_eq!(mesh::pixels(&[], 1, 4, 4).len(), 64);
    // Une seule couleur : une image unie, en BGRA
    assert!(mesh::pixels(&[Rgb(0x102030)], 1, 4, 4).chunks(4).all(|p| p == [0x30, 0x20, 0x10, 255]));
}
