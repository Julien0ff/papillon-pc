//! Absences, retards et punitions, avec ce qui reste à justifier bien en vue.

use crate::{
    dates,
    shell::{GREEN, RED, Shell},
};
use chrono::Timelike;
use gpui::{prelude::*, *};
use papillon_core::{
    color::Rgb,
    day::duration,
    model::{Absence, AbsenceKind},
};
use papillon_ui::{BOLD, MEDIUM, SEMIBOLD, Theme, alpha, assets::icon, card, empty, hsla, motion::enter, text, title};

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n > 1 { "s" } else { "" })
}

/// Résumé d'une ligne, pour l'Accueil.
pub fn summary(all: &[Absence]) -> String {
    let left = all.iter().filter(|a| !a.justified).count();
    match (left, all.len()) {
        (0, 0) => "Rien à signaler".into(),
        (0, _) => "Tout est justifié".into(),
        (n, _) => format!("{n} à justifier"),
    }
}

/// Temps manqué. Une absence sans durée connue ne compte pas.
fn missed<'a>(list: impl Iterator<Item = &'a Absence>) -> u32 {
    list.map(|a| a.minutes).sum()
}

pub fn render(shell: &Shell, t: &Theme, width: f32) -> impl IntoElement + use<> {
    let all = &shell.state.data.absences;
    let page = div().p(px(10.0)).flex().flex_col().gap(px(16.0)).child(title("Absences"));
    if all.is_empty() {
        return page.child(card(t, 20.0).child(empty("Rien à signaler", "Aucune absence ni retard.", t)));
    }
    let wide = width > 860.0;
    let of = |kind| all.iter().filter(move |a: &&Absence| a.kind == kind).collect::<Vec<_>>();
    let (absences, delays) = (of(AbsenceKind::Absence), of(AbsenceKind::Delay));
    let punishments = of(AbsenceKind::Punishment);
    let stats = [
        ("chair", duration(missed(absences.iter().copied())), "manquées en tout"),
        ("calendar", absences.len().to_string(), if absences.len() > 1 { "absences" } else { "absence" }),
        ("clock", delays.len().to_string(), if delays.len() > 1 { "retards" } else { "retard" }),
    ];
    let lists = [("Absences", absences), ("Retards", delays), ("Punitions", punishments)];
    let mut rank = 0;
    let lists = lists.into_iter().filter(|(_, list)| !list.is_empty()).map(|(name, list)| {
        let heading = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(4.0))
            .mb(px(10.0))
            .child(text(21.0, BOLD).line_height(px(28.0)).child(name))
            .child(text(17.0, MEDIUM).text_color(t.secondary).child(list.len().to_string()));
        let rows: Vec<_> = list
            .into_iter()
            .map(|a| {
                rank += 1;
                enter(row(shell, a, t), format!("absence-{rank}"), rank, t.reduce_motion)
            })
            .collect();
        div().flex_1().min_w_0().child(heading).child(div().flex().flex_col().gap(px(10.0)).children(rows))
    });
    let lists: Vec<_> = lists.collect();
    page.child(banner(all))
        .child(div().flex().gap(px(12.0)).children(stats.map(|(name, value, label)| {
            card(t, 22.0)
                .flex_1()
                .min_w_0()
                .px(px(18.0))
                .py(px(14.0))
                .flex()
                .items_center()
                .gap(px(14.0))
                .child(icon(name, 28.0, t.accent_text))
                .child(
                    div()
                        .min_w_0()
                        .child(text(24.0, BOLD).line_height(px(30.0)).truncate().child(value))
                        .child(text(15.0, MEDIUM).truncate().text_color(t.secondary).child(label)),
                )
        })))
        .child(
            div()
                .mt(px(6.0))
                .flex()
                .items_start()
                .gap(px(20.0))
                .when(!wide, |el| el.flex_col())
                .children(lists.into_iter().map(|el| el.when(!wide, |el| el.w_full()))),
        )
}

/// Rouge tant qu'il reste quelque chose à justifier, vert sinon.
fn banner(all: &[Absence]) -> Div {
    let left: Vec<&Absence> = all.iter().filter(|a| !a.justified).collect();
    let count = |kind| left.iter().filter(|a| a.kind == kind).count();
    let time = missed(left.iter().copied().filter(|a| a.kind == AbsenceKind::Absence));
    let (color, name, head, body) = if left.is_empty() {
        (GREEN.adjust(-0.3), "check", "Tout est justifié".to_owned(), "Tu n'as rien à faire.".to_owned())
    } else {
        let parts = [(count(AbsenceKind::Absence), "absence"), (count(AbsenceKind::Delay), "retard")];
        let parts: Vec<_> = parts.into_iter().filter(|(n, _)| *n > 0).map(|(n, one)| plural(n, one)).collect();
        let head = if time > 0 { format!("{} à justifier", duration(time)) } else { "À justifier".into() };
        (RED, "alert-triangle", head, format!("{} sans justificatif.", parts.join(" et ")))
    };
    div()
        .flex()
        .items_center()
        .gap(px(18.0))
        .px(px(24.0))
        .py(px(20.0))
        .rounded(px(25.0))
        .bg(linear_gradient(
            120.0,
            linear_color_stop(hsla(color.adjust(0.08)), 0.0),
            linear_color_stop(hsla(color.adjust(-0.22)), 1.0),
        ))
        .text_color(white())
        .child(icon(name, 40.0, Rgb::WHITE))
        .child(
            div()
                .child(text(28.0, BOLD).line_height(px(34.0)).child(head))
                .child(text(17.0, MEDIUM).line_height(px(23.0)).child(body)),
        )
}

fn row(shell: &Shell, a: &Absence, t: &Theme) -> Div {
    let day = a.start.date();
    let (color, state) = if a.justified { (GREEN, "Justifié") } else { (RED, "À justifier") };
    let state = if a.justified && a.kind == AbsenceKind::Absence { "Justifiée" } else { state };
    let reason = match (a.reason.as_str(), a.justified) {
        ("", false) => "Sans motif".to_owned(),
        ("", true) => "Motif non précisé".to_owned(),
        (reason, _) => reason.to_owned(),
    };
    let recent = (shell.state.today() - day).num_days() < 2;
    let hour = a.start.hour();
    let moment = match hour {
        0 => String::new(),
        _ => format!(", {}", a.start.format("%-H:%M")),
    };
    let ink = t.tinted(color);
    let punished = a.kind == AbsenceKind::Punishment;
    card(t, 20.0)
        .relative()
        .pl(px(26.0))
        .pr(px(16.0))
        .py(px(14.0))
        .flex()
        .items_center()
        .gap(px(14.0))
        .child(
            div()
                .absolute()
                .left(px(12.0))
                .top(px(14.0))
                .bottom(px(14.0))
                .w(px(4.0))
                .rounded_full()
                .bg(hsla(if punished { t.accent } else { color })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(text(17.0, BOLD).line_height(px(23.0)).line_clamp(2).text_ellipsis().child(reason))
                .child(text(15.0, MEDIUM).line_height(px(20.0)).text_color(t.secondary).child(format!(
                    "{}{moment}",
                    if recent { dates::ago(day, shell.state.today()) } else { dates::long(day).to_lowercase() }
                ))),
        )
        .when(!punished, |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_end()
                    .gap(px(4.0))
                    .when(a.minutes > 0, |el| el.child(text(17.0, BOLD).child(duration(a.minutes))))
                    .child(
                        text(13.0, SEMIBOLD)
                            .h(px(26.0))
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .rounded_full()
                            .bg(alpha(color, 0.13))
                            .text_color(hsla(ink))
                            .child(icon(if a.justified { "check" } else { "minus" }, 14.0, ink))
                            .child(state),
                    ),
            )
        })
}
