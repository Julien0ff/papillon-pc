//! Tâches à faire, avec leur progression.

use crate::{
    dates,
    screens::{attachments, close_button, overlay, preview, sheet},
    shell::Shell,
    state::Detail,
};
use gpui::{prelude::*, *};
use papillon_core::{
    color::Rgb,
    model::{Homework, Subject},
};
use papillon_ui::{
    BOLD, MEDIUM, SEMIBOLD, Theme, alpha,
    assets::icon,
    card, empty, hsla, linked,
    motion::{SPRING, enter},
    pill, pressable, round, text, text_field, title,
};

pub fn render(shell: &Shell, t: &Theme, width: f32, cx: &mut Context<Shell>) -> impl IntoElement {
    let (state, monday) = (&shell.state, shell.state.tasks_week);
    let days = state.tasks_by_day();
    let total = days.iter().map(|(_, list)| list.len()).sum::<usize>();
    let left = days.iter().flat_map(|(_, list)| list).filter(|h| !state.is_done(h)).count();
    let done = if total == 0 { 1.0 } else { (total - left) as f32 / total as f32 };
    let bar = div().h_full().rounded_full().bg(hsla(t.fill));
    let sunday = monday + chrono::Days::new(6);
    let label = format!("du {} au {}", dates::day_month(monday), dates::day_month(sunday));
    let later = state.tasks().filter(|h| h.due > sunday && !state.is_done(h)).count();
    let columns = ((width - 20.0) / 300.0).floor().clamp(1.0, 4.0) as u16;
    let mut place = 0;
    let groups: Vec<_> = days
        .into_iter()
        .map(|(day, mut list)| {
            // Le reste à faire d'abord. Ce qu'on vient de cocher garde sa place.
            list.sort_by_key(|h| state.is_done(h) != shell.just_checked.contains(&h.id));
            let cards: Vec<_> = list
                .into_iter()
                .map(|h| {
                    place += 1;
                    enter(div().child(task(shell, h, t, cx)), format!("rang-{place}"), place, t.reduce_motion)
                })
                .collect();
            div()
                .mb(px(22.0))
                .child(day_title(day, state.today(), t))
                .child(div().grid().grid_cols(columns).gap(px(12.0)).children(cards))
        })
        .collect();
    div()
        .p(px(10.0))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(title("Tâches"))
                .child(
                    text(17.0, MEDIUM).flex_1().min_w_0().truncate().pt(px(8.0)).text_color(t.secondary).child(label),
                )
                .child(
                    round("taches-avant", "chevron-left", "Semaine précédente", t)
                        .on_click(cx.listener(|this, _, _, cx| this.change(cx, |s| s.shift_tasks_week(-1)))),
                )
                .child(pill("taches-actuelles", None, "Cette semaine", false, t).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.change(cx, |s| s.back_to_now());
                    },
                )))
                .child(
                    round("taches-apres", "chevron-right", "Semaine suivante", t)
                        .on_click(cx.listener(|this, _, _, cx| this.change(cx, |s| s.shift_tasks_week(1)))),
                )
                .when(shell.new_task.is_none() && !state.data.subjects.is_empty(), |el| {
                    el.child(pill("nouvelle-tache", Some("plus"), "Ajouter", true, t).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.new_task = this.state.data.subjects.first().map(|s| (s.id.clone(), 1));
                            window.focus(&this.task_text.focus_handle(cx), cx);
                            cx.notify();
                        },
                    )))
                }),
        )
        .when(total > 0, |el| {
            el.child(text(17.0, MEDIUM).text_color(t.secondary).mt(px(2.0)).mb(px(16.0)).child(remaining(left))).child(
                div().h(px(12.0)).mb(px(20.0)).rounded_full().bg(t.soft).overflow_hidden().child(if t.reduce_motion {
                    bar.w(relative(done)).into_any_element()
                } else {
                    let spring = SpringAnimation::new(SPRING).to(done).from(0.0f32);
                    bar.with_spring("progression", spring, |el, k| el.w(relative(k.clamp(0.0, 1.0)))).into_any_element()
                }),
            )
        })
        .when(total == 0, |el| el.mt(px(0.0)).gap(px(16.0)))
        .children(shell.new_task.clone().map(|(subject, days)| new_task(shell, &subject, days, t, cx)))
        .when(total == 0, |el| {
            let hint = match later {
                0 => "Profite de ton temps libre !".to_owned(),
                1 => "Une tâche t'attend dans les semaines qui suivent.".to_owned(),
                n => format!("{n} tâches t'attendent dans les semaines qui suivent."),
            };
            el.child(card(t, 20.0).child(empty("Aucune tâche cette semaine-là", hint, t)))
        })
        // Les cartes repartent de leur place d'entrée quand la semaine change
        .child(div().id(SharedString::from(format!("semaine-{monday}"))).children(groups))
}

fn day_title(day: chrono::NaiveDate, today: chrono::NaiveDate, t: &Theme) -> Div {
    let near = match (day - today).num_days() {
        0 => Some("Aujourd'hui"),
        1 => Some("Demain"),
        ..0 => Some("Passé"),
        _ => None,
    };
    div()
        .mb(px(10.0))
        .flex()
        .items_end()
        .gap(px(10.0))
        .child(text(21.0, BOLD).line_height(px(28.0)).child(dates::long(day)))
        .children(near.map(|n| text(15.0, SEMIBOLD).line_height(px(25.0)).text_color(hsla(t.accent_text)).child(n)))
}

fn new_task(shell: &Shell, subject: &str, days: u64, t: &Theme, cx: &mut Context<Shell>) -> AnyElement {
    let row = || div().flex().flex_wrap().items_center().gap(px(8.0));
    let dues = [(0, "Aujourd'hui"), (1, "Demain"), (2, "Dans 2 jours"), (3, "Dans 3 jours"), (7, "Dans une semaine")];
    let subjects: Vec<_> = shell.state.data.subjects.iter().map(|s| shell.state.subject(&s.id)).collect();
    let panel = card(t, 25.0)
        .p(px(20.0))
        .mb(px(18.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(text_field(&shell.task_text, t, cx))
        .child(row().children(subjects.into_iter().map(|s| {
            let (on, id) = (s.id == subject, s.id.clone());
            pill(SharedString::from(format!("pour-{id}")), None, format!("{} {}", s.emoji, s.name), on, t).on_click(
                cx.listener(move |this, _, _, cx| {
                    if let Some((subject, _)) = &mut this.new_task {
                        subject.clone_from(&id);
                    }
                    cx.notify();
                }),
            )
        })))
        .child(row().children(dues.into_iter().map(|(n, label)| {
            pill(SharedString::from(format!("dans-{n}")), None, label, n == days, t).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some((_, days)) = &mut this.new_task {
                        *days = n;
                    }
                    cx.notify();
                },
            ))
        })))
        .child(
            row()
                .child(
                    pill("enregistrer-tache", Some("check"), "Ajouter", true, t)
                        .on_click(cx.listener(|this, _, _, cx| this.save_task(cx))),
                )
                .child(pill("annuler-tache", None, "Annuler", false, t).on_click(cx.listener(|this, _, _, cx| {
                    this.new_task = None;
                    cx.notify();
                }))),
        );
    crate::screens::pop(panel, "nouvelle-tache", 12.0, t.reduce_motion)
}

pub fn remaining(left: usize) -> String {
    match left {
        0 => "tout est terminé".into(),
        1 => "1 restante".into(),
        n => format!("{n} restantes"),
    }
}

/// Carte d'une tâche, commune à l'Accueil et à la page Tâches. Un clic ouvre le texte entier.
pub fn task(shell: &Shell, h: &Homework, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement + Styled + use<> {
    let subject = shell.state.subject(&h.subject_id);
    let done = shell.state.is_done(h);
    let (id, line, files) = (h.id.clone(), alpha(subject.color, 0.5), shell.state.files(h).len());
    pressable(SharedString::from(format!("tache-{id}")), format!("{} : {}", subject.name, h.text), t)
        .w_full()
        .h_full()
        .min_h(px(176.0))
        .px(px(16.0))
        .py(px(14.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .rounded(px(22.0))
        .border_1()
        .border_color(t.line)
        .hover(move |s| s.border_color(line))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(hsla(t.item.mix(subject.color, 0.1)), 0.0),
            linear_color_stop(hsla(t.item), 0.6),
        ))
        .child(heading(shell, h, &subject, t))
        .child(
            text(17.0, MEDIUM).flex_1().child(
                div()
                    .line_height(px(22.0))
                    .line_clamp(3)
                    .text_ellipsis()
                    .when(done, |el| el.text_color(t.secondary).line_through())
                    .child(preview(&h.text)),
            ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .when(files > 0, |el| {
                    el.child(
                        text(14.0, MEDIUM)
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_color(t.secondary)
                            .child(icon("paper", 18.0, t.text.mix(t.item, 0.4)))
                            .child(files.to_string()),
                    )
                })
                .when(h.custom, |el| {
                    let id = h.id.clone();
                    el.child(
                        round(SharedString::from(format!("effacer-{id}")), "trash", "Effacer cette tâche", t).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.change(cx, |s| s.remove_task(&id));
                            }),
                        ),
                    )
                })
                .child(check(shell, h, &subject, t, cx)),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.detail = Some(Detail::Task(id.clone())))))
}

fn heading(shell: &Shell, h: &Homework, subject: &Subject, t: &Theme) -> Div {
    // Un devoir posté dans deux matières porte les deux noms
    let mut names = vec![subject.name.clone()];
    for copy in shell.state.copies(h) {
        let name = shell.state.subject(&copy.subject_id).name;
        if !names.contains(&name) {
            names.push(name);
        }
    }
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(div().text_size(px(22.0)).child(subject.emoji.clone()))
        .child(
            text(15.0, SEMIBOLD)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(hsla(t.tinted(subject.color)))
                .child(names.join(", ")),
        )
        .child(text(14.0, MEDIUM).flex_none().text_color(t.secondary).child(dates::due(h.due, shell.state.today())))
}

/// La coche de Papillon : elle se remplit, s'élargit avec « Terminé » et lance quelques étincelles.
fn check(
    shell: &Shell,
    h: &Homework,
    subject: &Subject,
    t: &Theme,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    const CLOSED: f32 = 44.0;
    const OPEN: f32 = 116.0;
    let done = shell.state.is_done(h);
    let id = h.id.clone();
    let action = if done { "Marquer comme à faire" } else { "Marquer comme terminé" };
    let (full, rest, faded) = (subject.color.adjust(-0.25), t.item, t.text.mix(t.item, 0.4));
    let full = if full.contrast(Rgb::WHITE) < 4.5 { full.adjust(-0.3) } else { full };
    let (line, hover) = (t.text.mix(t.item, 0.82), alpha(subject.color, 0.2));
    let button = pressable(SharedString::from(format!("coche-{id}")), format!("{action} : {}", h.text), t)
        .role(Role::CheckBox)
        .aria_toggled(if done { Toggled::True } else { Toggled::False })
        .relative()
        .h(px(44.0))
        .flex_none()
        .rounded_full()
        .border_1()
        .text_size(px(15.0))
        .font_weight(SEMIBOLD)
        .when(!done, |el| el.hover(move |s| s.bg(hover)))
        .on_click(cx.listener(move |this, _, _, cx| {
            // La carte autour ouvre le détail : elle ne doit pas recevoir ce clic
            cx.stop_propagation();
            this.toggle_homework(&id, cx);
        }));
    let dress = move |el: Stateful<Div>, k: f32| {
        let shade = k.clamp(0.0, 1.0);
        let pop = 1.0 + 0.4 * (shade * std::f32::consts::PI).sin();
        el.w(px(CLOSED + (OPEN - CLOSED) * k))
            .when(shade > 0.02, |el| el.bg(hsla(rest.mix(full, shade))))
            .border_color(hsla(line.mix(full, shade)))
            .child(
                icon("check", 22.0, faded.mix(Rgb::WHITE, shade))
                    .absolute()
                    .left(px(10.0 + 2.0 * k))
                    .top(px(10.0))
                    .with_transformation(Transformation::scale(size(pop, pop))),
            )
            .when(shade > 0.4, |el| {
                el.child(
                    div()
                        .absolute()
                        .left(px(40.0))
                        .top(px(10.0))
                        .text_color(white().opacity((shade - 0.4) / 0.6))
                        .child("Terminé"),
                )
            })
    };
    let target = if done { 1.0f32 } else { 0.0 };
    if t.reduce_motion {
        return div().child(dress(button, target)).into_any_element();
    }
    let sparks = (done && shell.burst.0 == h.id).then(|| sparks(subject.color, shell.burst.1));
    let spring = SpringAnimation::new(SPRING).to(target);
    let key = SharedString::from(format!("etat-{}", h.id));
    div().relative().children(sparks).child(button.with_spring(key, spring, dress)).into_any_element()
}

/// Étincelles qui partent du bouton, une seule fois.
fn sparks(color: Rgb, turn: usize) -> impl IntoElement {
    let animation = Animation::new(std::time::Duration::from_millis(650)).with_easing(ease_out_quint());
    div().absolute().inset_0().with_animation(
        SharedString::from(format!("etincelles-{turn}")),
        animation,
        move |el, k| {
            el.child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        for i in 0..14 {
                            let angle = i as f32 / 14.0 * std::f32::consts::TAU + 0.3;
                            let far = 10.0 + k * if i % 2 == 0 { 34.0 } else { 22.0 };
                            let (dx, dy) = (angle.cos() * (far + f32::from(b.size.width) * 0.35), angle.sin() * far);
                            let r = 3.4 * (1.0 - k);
                            let center = b.center() + point(px(dx), px(dy));
                            let area = Bounds::new(center - point(px(r), px(r)), size(px(r * 2.0), px(r * 2.0)));
                            let tint = if i % 3 == 0 { color.adjust(0.45) } else { color };
                            window.paint_quad(fill(area, alpha(tint, 1.0 - k * 0.5)).corner_radii(px(r)));
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

/// Le devoir en entier.
pub fn detail(shell: &Shell, id: &str, t: &Theme, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let h = shell.state.data.homework.iter().find(|h| h.id == id)?;
    let subject = shell.state.subject(&h.subject_id);
    let copies = shell.state.copies(h).len();
    let due = format!("Pour {}", dates::long(h.due).to_lowercase());
    let panel = sheet(t)
        .child(
            div()
                .p(px(20.0))
                .rounded(px(25.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(hsla(t.item.mix(subject.color, 0.16)), 0.0),
                    linear_color_stop(hsla(t.item.mix(subject.color, 0.04)), 1.0),
                ))
                .child(heading(shell, h, &subject, t))
                .child(div().id("texte-devoir").mt(px(14.0)).max_h(px(380.0)).overflow_y_scroll().child(
                    text(17.0, MEDIUM).line_height(px(25.0)).child(linked(
                        "consigne",
                        h.text.clone(),
                        Some(t.accent_text),
                    )),
                ))
                .children(attachments(shell.state.files(h), "devoir", t, cx).map(|el| el.mt(px(14.0))))
                .child(text(15.0, MEDIUM).mt(px(12.0)).text_color(t.secondary).child(if copies > 1 {
                    format!("{due}, posté {copies} fois dans Pronote")
                } else {
                    due
                })),
        )
        .child(
            div()
                .pt(px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .child(close_button(t, cx))
                .child(check(shell, h, &subject, t, cx)),
        );
    Some(overlay(shell, panel, t, cx))
}
