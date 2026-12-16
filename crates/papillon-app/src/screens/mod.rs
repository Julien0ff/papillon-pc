//! Les écrans, un fichier par rubrique.

pub mod absences;
pub mod average;
pub mod cards;
pub mod connect;
pub mod courses;
pub mod grades;
pub mod home;
pub mod menu;
pub mod messages;
pub mod news;
pub mod settings;
pub mod tasks;

use crate::shell::Shell;
use gpui::{prelude::*, *};
use papillon_core::model::{File, Origin};
use papillon_ui::{SEMIBOLD, Theme, assets::icon, hsla, motion::SPRING, pill, pressable, text};

/// Apparition d'un panneau : il monte de `offset` pixels avec le ressort de Papillon.
pub fn pop(panel: Div, id: impl Into<ElementId>, offset: f32, reduce: bool) -> AnyElement {
    if reduce {
        return panel.into_any_element();
    }
    let animation = SpringAnimation::new(SPRING).to(1.0f32).from(0.0f32);
    panel
        .with_spring(id, animation, move |el, k| el.mt(px(offset * (1.0 - k))).opacity(k.clamp(0.0, 1.0)))
        .into_any_element()
}

/// Fond d'un panneau de détail.
fn sheet(t: &Theme) -> Div {
    div().w(px(520.0)).p(px(14.0)).rounded(px(32.0)).bg(hsla(t.item)).shadow_2xl().occlude()
}

fn close_button(t: &Theme, cx: &mut Context<Shell>) -> Stateful<Div> {
    pill("fermer-detail", None, "Fermer", true, t)
        .h(px(50.0))
        .text_size(px(17.0))
        .on_click(cx.listener(|this, _, _, cx| this.change(cx, |s| s.detail = None)))
}

/// Pose un panneau au milieu de la fenêtre. Un clic à côté le ferme.
fn overlay(shell: &Shell, panel: Div, t: &Theme, cx: &mut Context<Shell>) -> AnyElement {
    let panel = pop(panel, "detail", 60.0, t.reduce_motion);
    div()
        .id("voile")
        .absolute()
        .inset_0()
        .rounded_b(px(shell.frame.corner()))
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(black().opacity(0.45))
        .on_click(cx.listener(|this, _, _, cx| this.change(cx, |s| s.detail = None)))
        // Un clic dans le panneau ne doit pas atteindre le voile
        .child(div().id("panneau").on_click(|_, _, cx| cx.stop_propagation()).child(panel))
        .into_any_element()
}

/// Pièces jointes et liens, à ouvrir d'un clic. `key` les distingue de ceux d'un autre élément.
fn attachments(files: Vec<(Origin, usize, File)>, key: &str, t: &Theme, cx: &mut Context<Shell>) -> Option<Div> {
    let border = hsla(t.accent_text);
    let button = |(n, (origin, index, file)): (usize, (Origin, usize, File))| {
        let name = if file.url.is_some() { "link" } else { "paper" };
        pressable(SharedString::from(format!("fichier-{key}-{n}")), format!("Ouvrir {}", file.name), t)
            .max_w_full()
            .px(px(14.0))
            .py(px(9.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(16.0))
            .bg(hsla(t.item))
            .border_1()
            .border_color(t.line)
            .text_color(hsla(t.text))
            .hover(move |s| s.border_color(border))
            .child(icon(name, 20.0, t.accent_text))
            .child(text(15.0, SEMIBOLD).line_height(px(20.0)).min_w_0().truncate().child(file.name.clone()))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.open_file(origin.clone(), index, &file, cx);
            }))
    };
    let buttons: Vec<_> = files.into_iter().enumerate().map(button).collect();
    (!buttons.is_empty()).then(|| div().w_full().flex().flex_col().items_start().gap(px(8.0)).children(buttons))
}

/// Texte long ramené à un seul paragraphe, pour un aperçu.
fn preview(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
