//! Emploi du temps de la semaine et détail d'un cours.

use crate::{
    dates,
    screens::{close_button, overlay, preview, sheet},
    shell::Shell,
    state::{Detail, hours_of},
};
use gpui::{prelude::*, *};
use papillon_core::{
    day::{clock, columns, duration},
    model::{Course, CourseStatus},
};
use papillon_ui::{
    BOLD, MEDIUM, SEMIBOLD, Theme, alpha, assets::icon, course_colors, hsla, motion::enter, pill, pressable, round,
    text, title,
};

const HOUR: f32 = 78.0;
/// Hauteur des jours au-dessus de la grille.
const HEAD: f32 = 48.0;

pub fn render(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement {
    let days = shell.state.week_days();
    let by_day: Vec<Vec<&Course>> = days.iter().map(|d| shell.state.courses_on(*d)).collect();
    let (start, end) = hours_of(&by_day.concat());
    let height = (end - start) * HOUR;
    let hours = (start as u32..=end as u32).map(|h| {
        text(14.0, MEDIUM)
            .absolute()
            .top(px((h as f32 - start) * HOUR - 9.0))
            .text_color(t.secondary)
            .child(format!("{h}:00"))
    });
    let week = shell.state.week;
    let now = (days.contains(&shell.state.today()) && shell.state.live()).then(|| shell.state.hour());
    div()
        .p(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .mb(px(16.0))
                .child(title("Cours"))
                .child(text(17.0, MEDIUM).flex_1().pt(px(8.0)).text_color(t.secondary).child(format!(
                    "du {} au {}",
                    dates::day_month(days[0]),
                    dates::day_month(days[4])
                )))
                .child(
                    round("semaine-avant", "chevron-left", "Semaine précédente", t)
                        .on_click(cx.listener(|this, _, _, cx| this.change(cx, |s| s.shift_week(-1)))),
                )
                .child(pill("semaine-actuelle", None, "Cette semaine", false, t).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.change(cx, |s| s.back_to_now());
                    },
                )))
                .child(
                    round("semaine-apres", "chevron-right", "Semaine suivante", t)
                        .on_click(cx.listener(|this, _, _, cx| this.change(cx, |s| s.shift_week(1)))),
                ),
        )
        .child(
            div()
                .relative()
                .flex()
                .gap(px(8.0))
                .child(grid(start, end, now, t))
                .child(div().relative().w(px(44.0)).h(px(height)).mt(px(HEAD)).flex_none().children(hours))
                .children(by_day.iter().enumerate().map(|(d, courses)| {
                    let today = days[d] == shell.state.today();
                    let places = columns(courses);
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            text(15.0, BOLD)
                                .h(px(38.0))
                                .mb(px(10.0))
                                .px(px(14.0))
                                .flex()
                                .items_center()
                                .rounded_full()
                                .bg(if today { hsla(t.fill) } else { t.soft })
                                .when(today, |el| el.text_color(hsla(t.on_fill)))
                                .child(div().truncate().child(format!(
                                    "{} {}",
                                    dates::day_name(days[d]),
                                    days[d].format("%-d")
                                ))),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("jour-{week}-{d}")))
                                .relative()
                                .h(px(height))
                                .when(courses.is_empty(), |el| {
                                    el.child(
                                        text(15.0, MEDIUM).p(px(14.0)).text_color(t.secondary).child("Aucun cours"),
                                    )
                                })
                                .children(courses.iter().zip(places).enumerate().map(|(i, (c, (column, count)))| {
                                    // L'animation d'entrée positionne l'élément : le cours est placé par un parent
                                    div()
                                        .absolute()
                                        .top(px((c.start_hour() - start) * HOUR))
                                        .left(relative(column as f32 / count as f32))
                                        .w(relative(1.0 / count as f32))
                                        .h(px((c.end_hour() - c.start_hour()) * HOUR - 6.0))
                                        .child(enter(
                                            block(shell, c, t, cx),
                                            format!("cours-{i}"),
                                            d + i,
                                            t.reduce_motion,
                                        ))
                                })),
                        )
                })),
        )
}

/// Lignes des heures derrière les cours, et celle de l'heure qu'il est.
fn grid(start: f32, end: f32, now: Option<f32>, t: &Theme) -> Div {
    let line = |hour: f32| div().absolute().left(px(48.0)).right_0().top(px(HEAD + (hour - start) * HOUR));
    div()
        .absolute()
        .inset_0()
        .children((start as u32..=end as u32).map(|h| line(h as f32).h(px(1.0)).bg(alpha(t.text, 0.1))))
        .children(now.filter(|h| (start..=end).contains(h)).map(|h| line(h).h(px(2.0)).bg(hsla(t.accent_text))))
}

fn block(shell: &Shell, c: &Course, t: &Theme, cx: &mut Context<Shell>) -> Stateful<Div> {
    let subject = shell.state.subject(&c.subject_id);
    let colors = course_colors(subject.color, t.dark, c.canceled());
    let tall = c.end_hour() - c.start_hour() >= 1.4;
    let id = c.id.clone();
    let place = if c.canceled() { "Annulé".to_owned() } else { c.room.clone() };
    let border = hsla(colors.ink);
    pressable(SharedString::from(id.clone()), format!("{}, {} à {}", subject.name, clock(c.start_hour()), place), t)
        .size_full()
        .overflow_hidden()
        .p(px(11.0))
        .flex()
        .gap(px(9.0))
        .rounded(px(25.0))
        .border_1()
        .border_color(colors.border)
        .hover(move |s| s.border_color(border))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(hsla(colors.top), 0.0),
            linear_color_stop(hsla(colors.bottom), 1.0),
        ))
        .text_color(hsla(colors.ink))
        .child(div().w(px(6.0)).h_full().flex_none().rounded_full().bg(hsla(colors.ink)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    text(17.0, BOLD)
                        .line_height(px(22.0))
                        .truncate()
                        .when(c.canceled(), |el| el.line_through())
                        .child(subject.name),
                )
                .child(text(15.0, SEMIBOLD).line_height(px(20.0)).truncate().child(place))
                .when(tall, |el| {
                    el.child(text(15.0, MEDIUM).line_height(px(20.0)).truncate().child(c.teacher.clone()))
                        .child(text(14.0, MEDIUM).line_height(px(20.0)).child(clock(c.start_hour())))
                }),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.detail = Some(Detail::Course(id.clone())))))
}

pub fn detail(shell: &Shell, id: &str, t: &Theme, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let c = shell.state.data.courses.iter().find(|c| c.id == id)?;
    let subject = shell.state.subject(&c.subject_id);
    let colors = course_colors(subject.color, t.dark, c.canceled());
    let homework: Vec<_> = shell
        .state
        .tasks()
        .filter(|h| shell.state.copies(h).iter().any(|h| h.subject_id == c.subject_id) && !shell.state.is_done(h))
        .map(|h| format!("{} ({})", preview(&h.text), dates::due(h.due, shell.state.today())))
        .collect();
    let status = match c.status {
        CourseStatus::Canceled => Some("Ce cours est annulé"),
        CourseStatus::Edited => Some("Ce cours a été modifié"),
        CourseStatus::Normal => None,
    };
    let row = |name, label: String| {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .text_size(px(17.0))
            .font_weight(MEDIUM)
            .child(icon(name, 24.0, t.text))
            .child(div().flex_1().min_w_0().line_clamp(3).text_ellipsis().child(label))
    };
    let minutes = (c.end - c.start).num_minutes().max(0) as u32;
    let tasks =
        if homework.is_empty() { vec!["Aucune tâche à faire pour cette matière".to_owned()] } else { homework };
    let panel = sheet(t)
        .child(
            div()
                .p(px(24.0))
                .rounded(px(25.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(hsla(colors.top), 0.0),
                    linear_color_stop(hsla(colors.bottom), 1.0),
                ))
                .text_color(hsla(colors.ink))
                .child(text(44.0, BOLD).line_height(px(52.0)).child(subject.emoji))
                .child(title(subject.name).mt(px(8.0)))
                .child(text(17.0, SEMIBOLD).line_height(px(24.0)).child(format!(
                    "{}, {} à {} ({})",
                    dates::long(c.start.date()),
                    clock(c.start_hour()),
                    clock(c.end_hour()),
                    duration(minutes)
                ))),
        )
        .child(
            div()
                .px(px(12.0))
                .py(px(18.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .when_some(status, |el, s| el.child(row("alert-triangle", s.to_owned())))
                .child(row("map-pin", c.room.clone()))
                .child(row("user", c.teacher.clone()))
                .children(tasks.into_iter().map(|label| row("tasks", label))),
        )
        .child(close_button(t, cx).w_full());
    Some(overlay(shell, panel, t, cx))
}
