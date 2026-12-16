//! Messages : les conversations à gauche, celle qu'on lit à droite.

use crate::{
    dates,
    mail::{Compose, Load, Thread},
    screens::{
        attachments,
        news::{LIST, TWO_PANES},
    },
    shell::{Shell, danger, initial},
};
use gpui::{prelude::*, *};
use papillon_core::{
    color::{Rgb, SUBJECT_COLORS},
    model::{Entry, File, Message, Origin, Recipient, Section},
};
use papillon_ui::{
    BOLD, MEDIUM, SEMIBOLD, Theme, alpha, assets::icon, card, empty, hsla, linked, motion::enter, pill, pressable,
    round, text, text_field, title,
};

pub fn render(shell: &Shell, t: &Theme, (width, height): (f32, f32), cx: &mut Context<Shell>) -> Div {
    let entries = shell.state.entries(Section::Messages);
    let wide = width > TWO_PANES;
    let page = div().p(px(10.0)).flex().flex_col().gap(px(16.0)).child(
        div().flex().items_center().justify_between().h(px(44.0)).child(title(Section::Messages.label())).when(
            shell.compose.is_none(),
            |el| {
                el.child(
                    pill("ecrire", Some("pen"), "Nouveau message", true, t)
                        .on_click(cx.listener(|this, _, _, cx| this.start_compose(cx))),
                )
            },
        ),
    );
    let right = match (&shell.compose, &shell.thread) {
        (Some(compose), _) => Some(letter(shell, compose, t, cx)),
        (None, Some(thread)) => Some(conversation(shell, thread, !wide, t, cx)),
        _ => None,
    };
    let panes = div().h(px((height - 80.0).max(360.0))).flex().gap(px(16.0));
    if !wide && let Some(right) = right {
        return page.child(panes.child(right));
    }
    let current = shell.thread.as_ref().map(|t| t.entry.id.as_str());
    let rows: Vec<_> =
        entries.iter().enumerate().map(|(i, e)| row(e, i, current == Some(e.id.as_str()), t, cx)).collect();
    let list = div()
        .id("liste-messages")
        .h_full()
        .flex_none()
        .map(|el| if wide { el.w(px(LIST)) } else { el.w_full() })
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .when(rows.is_empty(), |el| {
            el.child(card(t, 20.0).child(empty("Aucun message", "Tes conversations s'afficheront ici.", t)))
        })
        .children(rows);
    page.child(panes.child(list).when(wide, |el| {
        el.child(right.unwrap_or_else(|| {
            pane(t).items_center().justify_center().child(empty(
                "Choisis une conversation",
                "Tu pourras la lire, y répondre ou la supprimer.",
                t,
            ))
        }))
    }))
}

fn pane(t: &Theme) -> Div {
    card(t, 25.0).flex_1().min_w_0().h_full().flex().flex_col()
}

/// Couleur toujours la même pour une même personne.
fn tint(name: &str) -> Rgb {
    let sum = name.bytes().fold(7usize, |sum, b| sum.wrapping_mul(31).wrapping_add(b as usize));
    SUBJECT_COLORS[sum % SUBJECT_COLORS.len()].adjust(-0.2)
}

/// Rond avec la première lettre du nom, sans la civilité.
fn face(name: &str, size: f32) -> Div {
    let bare = ["Mme ", "Mlle ", "Mr ", "M. "].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    let fill = tint(name);
    let ink = if fill.contrast(Rgb::WHITE) >= 3.0 { Rgb::WHITE } else { Rgb::BLACK };
    initial(bare, size, fill, ink)
}

fn row(e: &Entry, i: usize, on: bool, t: &Theme, cx: &mut Context<Shell>) -> AnyElement {
    let (entry, soft, unread) = (e.clone(), t.soft, e.unread > 0);
    let spoken = format!("{}, {}{}", e.title, e.body, if unread { ", non lu" } else { "" });
    let el = pressable(SharedString::from(format!("message-{i}")), spoken, t)
        .aria_selected(on)
        .w_full()
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(px(20.0))
        .border_1()
        .map(|el| {
            if on {
                el.bg(alpha(t.accent, if t.dark { 0.22 } else { 0.1 })).border_color(alpha(t.accent, 0.35))
            } else {
                el.bg(hsla(t.item)).border_color(t.line).hover(move |s| s.bg(soft))
            }
        })
        .child(face(&e.body, 42.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(15.0, if unread { BOLD } else { MEDIUM })
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(e.body.clone()),
                        )
                        .child(text(13.0, MEDIUM).flex_none().text_color(t.secondary).child(e.trailing.clone())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(17.0, if unread { BOLD } else { SEMIBOLD })
                                .line_height(px(23.0))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(e.title.clone()),
                        )
                        .when(unread, |el| {
                            el.child(div().size(px(10.0)).flex_none().rounded_full().bg(hsla(t.accent_text)))
                        }),
                ),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.open_thread(entry.clone(), cx)));
    enter(div().flex_none().child(el), format!("conversation-{i}"), i, t.reduce_motion)
}

fn note(label: impl Into<SharedString>, t: &Theme) -> Div {
    text(15.0, MEDIUM).text_color(t.secondary).child(label.into())
}

fn conversation(shell: &Shell, thread: &Thread, back: bool, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let header = div()
        .flex_none()
        .px(px(20.0))
        .py(px(14.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .border_b_1()
        .border_color(t.line)
        .when(back, |el| {
            el.child(round("retour", "chevron-left", "Retour à la liste", t).on_click(cx.listener(|this, _, _, cx| {
                this.thread = None;
                cx.notify();
            })))
        })
        .child(face(&thread.entry.body, 42.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(text(19.0, BOLD).line_height(px(25.0)).truncate().child(thread.entry.title.clone()))
                .child(note(thread.entry.body.clone(), t).truncate()),
        )
        .child(if thread.trashing {
            danger("jeter", "Mettre à la corbeille ?", "Confirmer : mettre à la corbeille", t)
                .on_click(cx.listener(|this, _, _, cx| this.trash_thread(cx)))
        } else {
            round("jeter", "trash", "Mettre cette conversation à la corbeille", t)
                .on_click(cx.listener(|this, _, _, cx| this.trash_thread(cx)))
        });
    let middle = div().flex_1().flex().items_center().justify_center().p(px(30.0));
    let pane = pane(t).child(header);
    let content = match &thread.content {
        Load::Loading => return pane.child(middle.child(note("Chargement de la conversation…", t))),
        Load::Failed(error) => {
            let entry = thread.entry.clone();
            return pane.child(
                middle.flex_col().gap(px(14.0)).child(text(17.0, MEDIUM).text_center().child(error.clone())).child(
                    pill("reessayer", None, "Réessayer", true, t)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_thread(entry.clone(), cx))),
                ),
            );
        }
        Load::Ready(content) => content,
    };
    let today = shell.state.today();
    // Pronote compte les fichiers sur toute la conversation
    let mut before = 0;
    let bubbles = content.messages.iter().enumerate().map(|(i, m)| {
        let follows = i > 0 && content.messages[i - 1].author == m.author;
        let origin = Origin::Message(Box::new(thread.entry.clone()));
        let place = |f: &File| {
            let i = before;
            before += usize::from(f.url.is_none());
            (origin.clone(), i, f.clone())
        };
        let files = m.files.iter().map(place).collect();
        enter(bubble(m, i, files, follows, today, t, cx), format!("bulle-{i}"), i, t.reduce_motion)
    });
    let bubbles: Vec<_> = bubbles.collect();
    pane.child(
        div()
            .id(SharedString::from(format!("fil-{}", thread.entry.id)))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&shell.thread_scroll)
            .child(div().px(px(20.0)).py(px(18.0)).flex().flex_col().gap(px(6.0)).children(bubbles)),
    )
    .child(div().flex_none().p(px(14.0)).border_t_1().border_color(t.line).map(|el| match &content.reply {
        None => el.child(note("Tu ne peux pas répondre à cette conversation.", t).text_center()),
        Some(button) => {
            let label = if thread.sending { "Envoi…".to_owned() } else { button.clone() };
            el.flex().flex_col().gap(px(10.0)).child(text_field(&shell.reply, t, cx)).child(
                div().flex().items_center().justify_between().gap(px(12.0)).child(note(shortcut(), t)).child(
                    pill("repondre", Some("arrow-up"), label, true, t)
                        .when(thread.sending, |el| el.opacity(0.6))
                        .on_click(cx.listener(|this, _, _, cx| this.send_reply(cx))),
                ),
            )
        }
    }))
}

fn shortcut() -> &'static str {
    if cfg!(target_os = "macos") { "Cmd + Entrée pour envoyer" } else { "Ctrl + Entrée pour envoyer" }
}

/// Mes messages à droite, dans la couleur principale. Ceux des autres à gauche.
fn bubble(
    m: &Message,
    i: usize,
    files: Vec<(Origin, usize, File)>,
    follows: bool,
    today: chrono::NaiveDate,
    t: &Theme,
    cx: &mut Context<Shell>,
) -> Div {
    let mine = m.author.is_none();
    let when = m.date.map(|d| format!("{} à {}", dates::ago(d.date(), today), d.format("%H:%M")));
    let label = match (&m.author, when) {
        (Some(author), Some(when)) => format!("{author}, {when}"),
        (Some(author), None) => author.clone(),
        (None, when) => when.unwrap_or_default(),
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .when(mine, |el| el.items_end())
        .when(!mine, |el| el.items_start())
        .when(!follows, |el| el.mt(px(10.0)))
        .when(!label.is_empty() && (!follows || m.date.is_some()), |el| {
            el.child(text(13.0, MEDIUM).px(px(6.0)).mb(px(3.0)).text_color(t.secondary).child(label))
        })
        .child(
            div()
                .max_w(relative(0.8))
                .px(px(16.0))
                .py(px(11.0))
                .rounded(px(20.0))
                .map(|el| {
                    if mine {
                        el.bg(hsla(t.fill)).text_color(hsla(t.on_fill)).rounded_br(px(6.0))
                    } else {
                        el.bg(t.soft).rounded_bl(px(6.0))
                    }
                })
                .child(text(16.0, MEDIUM).line_height(px(23.0)).child(linked(
                    SharedString::from(format!("message-{i}")),
                    m.text.clone(),
                    (!mine).then_some(t.accent_text),
                )))
                .children(attachments(files, &format!("message-{i}"), t, cx).map(|el| el.mt(px(8.0)))),
        )
}

/// Écriture d'un nouveau message.
fn letter(shell: &Shell, compose: &Compose, t: &Theme, cx: &mut Context<Shell>) -> Div {
    const SHOWN: usize = 12;
    let search = shell.search.read(cx).text().trim().to_lowercase();
    let person = |p: &Recipient, on: bool, i: usize, cx: &mut Context<Shell>| {
        let label = if p.detail.is_empty() { p.name.clone() } else { format!("{}, {}", p.name, p.detail) };
        let person = p.clone();
        let key = SharedString::from(format!("personne-{on}-{i}"));
        pill(key, on.then_some("check"), label, on, t)
            .h(px(38.0))
            .max_w_full()
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_recipient(&person, cx)))
    };
    let people = match &compose.people {
        Load::Loading => note("Recherche des personnes à qui tu peux écrire…", t).into_any_element(),
        Load::Failed(error) => note(error.clone(), t).into_any_element(),
        Load::Ready(all) => {
            let fits = |p: &&Recipient| {
                let known = format!("{} {}", p.name, p.detail).to_lowercase();
                known.contains(&search) && !compose.to.contains(p)
            };
            let found: Vec<&Recipient> = all.iter().filter(fits).collect();
            let more = found.len().saturating_sub(SHOWN);
            let chosen: Vec<_> = compose.to.iter().enumerate().map(|(i, p)| person(p, true, i, cx)).collect();
            let others: Vec<_> = found.iter().take(SHOWN).enumerate().map(|(i, p)| person(p, false, i, cx)).collect();
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .children(chosen)
                .children(others)
                .when(more > 0, |el| el.child(note(format!("et {more} autres : cherche leur nom"), t)))
                .when(found.is_empty() && compose.to.is_empty(), |el| el.child(note("Personne ne correspond.", t)))
                .into_any_element()
        }
    };
    let cancel = cx.listener(|this: &mut Shell, _: &ClickEvent, _, cx| {
        this.compose = None;
        cx.notify();
    });
    pane(t).child(
        div().id("nouveau-message").size_full().overflow_y_scroll().child(
            div()
                .px(px(24.0))
                .py(px(20.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(icon("pen", 24.0, t.accent_text))
                        .child(text(21.0, BOLD).line_height(px(28.0)).child("Nouveau message")),
                )
                .child(text_field(&shell.search, t, cx))
                .child(people)
                .child(text_field(&shell.subject, t, cx))
                .child(text_field(&shell.letter, t, cx))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            pill(
                                "envoyer",
                                Some("arrow-up"),
                                if compose.sending { "Envoi…" } else { "Envoyer" },
                                true,
                                t,
                            )
                            .when(compose.sending, |el| el.opacity(0.6))
                            .on_click(cx.listener(|this, _, _, cx| this.send_letter(cx))),
                        )
                        .child(pill("abandonner", None, "Annuler", false, t).on_click(cancel))
                        .child(note(shortcut(), t)),
                ),
        ),
    )
}
