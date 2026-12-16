//! Actualités : la liste à gauche, l'article à droite.

use crate::{
    mail::Load,
    screens::{attachments, preview},
    shell::Shell,
};
use gpui::{prelude::*, *};
use papillon_core::model::{Entry, Origin, Section};
use papillon_ui::{
    BOLD, MEDIUM, SEMIBOLD, Theme, alpha, assets::icon, card, empty, hsla, linked, motion::enter, pill, pressable,
    round, text, title,
};

/// Sous cette largeur, la liste et l'élément ouvert ne tiennent plus côte à côte.
pub const TWO_PANES: f32 = 800.0;
pub const LIST: f32 = 350.0;

pub fn render(shell: &Shell, t: &Theme, (width, height): (f32, f32), cx: &mut Context<Shell>) -> Div {
    let entries = shell.state.entries(Section::News);
    let page = div().p(px(10.0)).flex().flex_col().gap(px(16.0)).child(title(Section::News.label()));
    if entries.is_empty() {
        return page.child(card(t, 20.0).child(empty("Rien à signaler", "Aucune actualité pour le moment.", t)));
    }
    let wide = width > TWO_PANES;
    let opened = entries.iter().find(|e| Some(&e.id) == shell.reading.as_ref());
    let shown = opened.or_else(|| entries.first().filter(|_| wide));
    let current = shown.filter(|_| wide).map(|e| e.id.as_str());
    let rows: Vec<_> =
        entries.iter().enumerate().map(|(i, e)| row(e, i, current == Some(e.id.as_str()), t, cx)).collect();
    let list = div()
        .id("liste-actualites")
        .h_full()
        .flex_none()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .children(rows);
    let panes = div().h(px((height - 76.0).max(320.0))).flex().gap(px(16.0));
    page.child(match (shown, wide) {
        (Some(e), true) => panes.child(list.w(px(LIST))).child(article(shell, e, false, t, cx)),
        (Some(e), false) => panes.child(article(shell, e, true, t, cx)),
        (None, _) => panes.child(list.w_full()),
    })
}

fn row(e: &Entry, i: usize, on: bool, t: &Theme, cx: &mut Context<Shell>) -> AnyElement {
    let (id, soft) = (e.id.clone(), t.soft);
    let el = pressable(SharedString::from(format!("actualite-{i}")), e.title.clone(), t)
        .aria_selected(on)
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .rounded(px(20.0))
        .border_1()
        .map(|el| {
            if on {
                el.bg(alpha(t.accent, if t.dark { 0.22 } else { 0.1 })).border_color(alpha(t.accent, 0.35))
            } else {
                el.bg(hsla(t.item)).border_color(t.line).hover(move |s| s.bg(soft))
            }
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(e.unread > 0, |el| {
                    el.child(div().size(px(9.0)).flex_none().rounded_full().bg(hsla(t.accent_text)))
                })
                .child(text(17.0, BOLD).line_height(px(23.0)).flex_1().min_w_0().truncate().child(e.title.clone())),
        )
        .when(!e.body.is_empty(), |el| {
            el.child(
                text(15.0, MEDIUM)
                    .line_height(px(20.0))
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_color(t.secondary)
                    .child(preview(&e.body)),
            )
        })
        .child(
            div()
                .mt(px(6.0))
                .flex()
                .gap(px(8.0))
                .text_size(px(14.0))
                .font_weight(SEMIBOLD)
                .text_color(hsla(t.accent_text))
                .child(div().flex_1().min_w_0().truncate().child(e.author.clone()))
                .child(div().flex_none().child(e.trailing.clone())),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.reading = Some(id.clone());
            this.change(cx, |s| s.mark_read(Section::News, &id));
            this.articles.retain(|_, load| !matches!(load, Load::Failed(_)));
            this.load_article(cx);
        }));
    enter(div().flex_none().child(el), format!("actu-{i}"), i, t.reduce_motion)
}

fn article(shell: &Shell, e: &Entry, back: bool, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let (body, failed) = match shell.articles.get(&e.id) {
        _ if !e.body.is_empty() => (e.body.clone(), false),
        Some(Load::Loading) => ("Lecture du texte…".to_owned(), false),
        Some(Load::Failed(error)) => (error.to_string(), true),
        _ if !e.files.is_empty() => (String::new(), false),
        _ => ("Cette actualité n'a pas de texte.".to_owned(), false),
    };
    let files = e.files.iter().cloned().enumerate().map(|(i, f)| (Origin::News(e.id.clone()), i, f)).collect();
    let paragraph = |(i, p): (usize, &str)| {
        linked(SharedString::from(format!("paragraphe-{i}")), p.to_owned(), Some(t.accent_text))
    };
    card(t, 25.0).flex_1().min_w_0().h_full().flex().flex_col().child(
        div()
            // Un nouvel article repart du haut
            .id(SharedString::from(format!("article-{}", e.id)))
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .max_w(px(760.0))
                    .px(px(32.0))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .when(back, |el| {
                        el.child(round("retour", "chevron-left", "Retour à la liste", t).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.reading = None;
                                cx.notify();
                            },
                        )))
                    })
                    .child(text(28.0, BOLD).line_height(px(35.0)).child(e.title.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(16.0))
                            .text_size(px(15.0))
                            .font_weight(MEDIUM)
                            .text_color(t.secondary)
                            .when(!e.author.is_empty(), |el| el.child(mark("user", e.author.clone(), t)))
                            .child(mark("calendar", e.trailing.clone(), t)),
                    )
                    .child(
                        text(17.0, MEDIUM)
                            .mt(px(6.0))
                            .line_height(px(27.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .children(body.split("\n\n").filter(|p| !p.is_empty()).enumerate().map(paragraph)),
                    )
                    .when(failed, |el| {
                        el.child(div().flex().child(pill("relire", None, "Réessayer", true, t).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.articles.clear();
                                this.load_article(cx);
                            },
                        ))))
                    })
                    .children(attachments(files, "actualite", t, cx)),
            ),
    )
}

fn mark(name: &'static str, label: String, t: &Theme) -> Div {
    div().flex().items_center().gap(px(6.0)).child(icon(name, 18.0, t.text.mix(t.item, 0.4))).child(label)
}
