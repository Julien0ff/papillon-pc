//! Le champ de texte, utilisé au clavier.

use gpui::{ClipboardItem, Entity, EntityInputHandler, Focusable, TestAppContext, VisualTestContext};
use papillon_ui::{FieldEvent, TextField, bind_text_keys};

fn open(cx: &mut TestAppContext, masked: bool) -> (Entity<TextField>, &mut VisualTestContext) {
    cx.update(bind_text_keys);
    let (field, cx) = cx.add_window_view(|window, cx| {
        let field = TextField::new("Adresse", "https://", cx).max_chars(40);
        let field = if masked { field.masked() } else { field };
        window.focus(&field.focus_handle(cx), cx);
        field
    });
    cx.run_until_parked();
    (field, cx)
}

fn key(main: &str) -> String {
    format!("{}-{main}", if cfg!(target_os = "macos") { "cmd" } else { "ctrl" })
}

#[gpui::test]
fn saisie_accents_et_effacement(cx: &mut TestAppContext) {
    let (field, cx) = open(cx, false);
    cx.simulate_input("Élève 👩‍🔬");
    field.read_with(cx, |f, _| assert_eq!(f.text(), "Élève 👩‍🔬"));
    // Un emoji composé s'efface d'un coup
    cx.simulate_keystrokes("backspace backspace backspace");
    field.read_with(cx, |f, _| assert_eq!(f.text(), "Élèv"));
    cx.simulate_keystrokes("home delete");
    cx.simulate_input("é");
    field.read_with(cx, |f, _| assert_eq!(f.text(), "élèv"));
}

#[gpui::test]
fn touche_morte(cx: &mut TestAppContext) {
    let (field, cx) = open(cx, false);
    cx.simulate_input("for");
    field.update_in(cx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "^", Some(1..1), window, cx);
        assert_eq!(f.text(), "for^");
        f.replace_text_in_range(None, "ê", window, cx);
        assert_eq!(f.text(), "forê");
        assert_eq!(f.marked_text_range(window, cx), None);
    });
}

#[gpui::test]
fn selection_copie_et_collage(cx: &mut TestAppContext) {
    let (field, cx) = open(cx, false);
    cx.simulate_input("un deux");
    cx.simulate_keystrokes("shift-left shift-left shift-left shift-left");
    cx.simulate_keystrokes(&format!("{} end {}", key("x"), key("v")));
    field.read_with(cx, |f, _| assert_eq!(f.text(), "un deux"));
    cx.simulate_keystrokes(&key("a"));
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("  https://a.fr\n/pronote \n".into())));
    cx.simulate_keystrokes(&key("v"));
    field.read_with(cx, |f, _| assert_eq!(f.text(), "https://a.fr/pronote"));
}

#[gpui::test]
fn champ_masque_jamais_copie(cx: &mut TestAppContext) {
    let (field, cx) = open(cx, true);
    cx.simulate_input("1é34");
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("avant".into())));
    cx.simulate_keystrokes(&format!("{} {} {}", key("a"), key("c"), key("x")));
    field.read_with(cx, |f, _| assert_eq!(f.text(), "1é34"));
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|i| i.text()));
    assert_eq!(copied.as_deref(), Some("avant"));
    cx.simulate_keystrokes("end left backspace");
    field.read_with(cx, |f, _| assert_eq!(f.text(), "1é4"));
}

#[gpui::test]
fn longueur_limitee_et_validation(cx: &mut TestAppContext) {
    let (field, cx) = open(cx, false);
    cx.simulate_input(&"é".repeat(60));
    field.read_with(cx, |f, _| assert_eq!(f.text().chars().count(), 40));
    let submitted = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = submitted.clone();
    cx.update(|_, cx| cx.subscribe(&field, move |_, event, _| seen.set(*event == FieldEvent::Submitted)).detach());
    cx.simulate_keystrokes("enter");
    assert!(submitted.get());
}

#[gpui::test]
fn texte_sur_plusieurs_lignes(cx: &mut TestAppContext) {
    cx.update(bind_text_keys);
    let (field, cx) = cx.add_window_view(|window, cx| {
        let field = TextField::new("Message", "Écris ici", cx).rows(4);
        window.focus(&field.focus_handle(cx), cx);
        field
    });
    cx.run_until_parked();
    cx.simulate_input("Bonjour");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Merci");
    cx.run_until_parked();
    field.read_with(cx, |f, _| assert_eq!(f.text(), "Bonjour\nMerci"));
    // Monter garde la colonne, puis « début » et « fin » restent sur la ligne
    cx.simulate_keystrokes("up");
    cx.simulate_input("X");
    cx.run_until_parked();
    cx.simulate_keystrokes("end");
    cx.simulate_input("!");
    cx.run_until_parked();
    cx.simulate_keystrokes("down home");
    cx.simulate_input(">");
    field.read_with(cx, |f, _| assert_eq!(f.text().split('\n').nth(1), Some(">Merci")));
    field.read_with(cx, |f, _| assert!(f.text().starts_with("Bonjo") && f.text().contains("!\n"), "{}", f.text()));
}
