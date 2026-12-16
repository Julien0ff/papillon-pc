//! Notes : la moyenne et sa courbe, les dernières notes, puis toutes les notes de chaque matière.

use crate::{
    dates,
    screens::{average, close_button, overlay, sheet},
    shell::Shell,
    state::Detail,
};
use gpui::{prelude::*, *};
use papillon_core::{
    grades::{history, subject_average},
    model::{Grade, Subject},
    settings::number,
};
use papillon_ui::{
    BOLD, MEDIUM, SEMIBOLD, Theme, alpha, amount, card, empty, hsla, motion::enter, pill, pressable, text, title,
};

/// Ordre des matières.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Average,
    Name,
    Date,
}

const ORDERS: [(Order, &str); 3] =
    [(Order::Average, "Par moyenne"), (Order::Name, "De A à Z"), (Order::Date, "Les plus récentes")];

pub fn render(shell: &Shell, t: &Theme, width: f32, cx: &mut Context<Shell>) -> impl IntoElement {
    let page = div().p(px(10.0)).flex().flex_col().gap(px(16.0)).child(title("Notes"));
    let grades = &shell.state.data.grades;
    if grades.is_empty() {
        return page.child(card(t, 20.0).child(empty(
            "Pas encore de notes",
            "Elles arriveront ici dès leur publication.",
            t,
        )));
    }
    let heading = |label: &'static str| text(21.0, BOLD).line_height(px(28.0)).child(label);
    let count = ((width - 20.0) / 230.0).floor().clamp(2.0, 6.0) as usize;
    let panel = average::panel(shell, true, t, cx);
    page.children(panel.map(|p| card(t, 25.0).px(px(24.0)).py(px(16.0)).child(p)))
        .child(heading("Nouvelles notes"))
        .child(div().flex().gap(px(10.0)).children(latest(grades, count).into_iter().enumerate().map(|(i, g)| {
            let cell = div().flex_1().min_w_0().child(grade_card(shell, g, t, cx));
            enter(cell, format!("note-{i}"), i, t.reduce_motion)
        })))
        .child(
            div()
                .mt(px(6.0))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(heading("Matières").flex_1())
                .children(ORDERS.map(|(order, label)| {
                    pill(SharedString::from(format!("ordre-{order:?}")), None, label, shell.order == order, t)
                        .h(px(38.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.order = order;
                            cx.notify();
                        }))
                })),
        )
        .child(subjects(shell, t, width, cx))
}

pub fn latest(grades: &[Grade], count: usize) -> Vec<&Grade> {
    let mut sorted: Vec<&Grade> = grades.iter().collect();
    sorted.sort_by_key(|g| std::cmp::Reverse(g.date));
    sorted.truncate(count);
    sorted
}

fn written(shell: &Shell, g: &Grade) -> (String, String) {
    match g.value {
        Some(v) => shell.state.settings.grade_scale.format(v, g.out_of),
        None => ("Non noté".into(), String::new()),
    }
}

pub fn grade_card(shell: &Shell, g: &Grade, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let subject = shell.state.subject(&g.subject_id);
    let (value, suffix) = written(shell, g);
    let id = g.id.clone();
    let (color, spoken) = (subject.color, format!("{} en {} : {value}{suffix}", g.title, subject.name));
    pressable(SharedString::from(format!("carte-{id}")), spoken, t)
        .w_full()
        .rounded(px(24.0))
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .bg(linear_gradient(
            153.0,
            linear_color_stop(alpha(color, 0.22), 0.0),
            linear_color_stop(alpha(color, 0.06), 1.0),
        ))
        .hover(move |s| s.bg(alpha(color, 0.24)))
        .text_color(hsla(color.adjust(if t.dark { 0.55 } else { -0.55 })))
        .child(text(15.0, MEDIUM).truncate().child(format!("{} {}", subject.emoji, subject.name)))
        .child(text(17.0, BOLD).truncate().child(g.title.clone()))
        .child(
            div()
                .flex()
                .items_end()
                .child(amount(value, suffix, (24.0, 15.0), 30.0, None))
                .child(div().flex_1())
                .child(text(14.0, MEDIUM).truncate().child(dates::ago(g.date, shell.state.today()))),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.detail = Some(Detail::Grade(id.clone())))))
}

struct Row<'a> {
    subject: Subject,
    average: Option<f64>,
    grades: Vec<&'a Grade>,
}

fn subjects(shell: &Shell, t: &Theme, width: f32, cx: &mut Context<Shell>) -> Div {
    let mut rows: Vec<Row> = Vec::new();
    for g in latest(&shell.state.data.grades, usize::MAX) {
        match rows.iter_mut().find(|r| r.subject.id == g.subject_id) {
            Some(row) => row.grades.push(g),
            None => {
                rows.push(Row { subject: shell.state.subject(&g.subject_id), average: None, grades: vec![g] });
            }
        }
    }
    for row in &mut rows {
        row.average = subject_average(&row.grades.iter().map(|g| (*g).clone()).collect::<Vec<_>>());
    }
    // Les notes sont déjà de la plus récente à la plus ancienne
    match shell.order {
        Order::Average => rows.sort_by(|a, b| b.average.partial_cmp(&a.average).unwrap_or(std::cmp::Ordering::Equal)),
        Order::Name => rows.sort_by_key(|r| r.subject.name.to_lowercase()),
        Order::Date => {}
    }
    let count = ((width - 20.0) / 380.0).floor().clamp(1.0, 3.0) as usize;
    let mut columns: Vec<(usize, Vec<AnyElement>)> = (0..count).map(|_| (0, Vec::new())).collect();
    for (i, row) in rows.into_iter().enumerate() {
        // Chaque matière rejoint la colonne la plus courte
        let (height, column) = columns.iter_mut().min_by_key(|(h, _)| *h).expect("au moins une colonne");
        *height += 72 + 62 * row.grades.len();
        let key = format!("matiere-{}", row.subject.id);
        column.push(enter(subject_card(shell, row, t, cx), key, i, t.reduce_motion));
    }
    div().flex().items_start().gap(px(14.0)).children(
        columns.into_iter().map(|(_, c)| div().flex_1().min_w_0().flex().flex_col().gap(px(14.0)).children(c)),
    )
}

fn subject_card(shell: &Shell, row: Row, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let color = row.subject.color;
    let ink = t.tinted(color);
    let today = shell.state.today();
    card(t, 24.0)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(12.0))
                .rounded_t(px(23.0))
                .bg(alpha(color, if t.dark { 0.2 } else { 0.11 }))
                .child(div().text_size(px(24.0)).child(row.subject.emoji))
                .child(
                    text(17.0, BOLD)
                        .line_height(px(24.0))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(hsla(ink))
                        .child(row.subject.name),
                )
                .when_some(row.average, |el, average| {
                    el.child(
                        amount(number(average), "/20".into(), (24.0, 14.0), 30.0, Some(t.secondary))
                            .text_color(hsla(ink)),
                    )
                }),
        )
        .children(row.grades.into_iter().enumerate().map(|(i, g)| {
            let (value, suffix) = written(shell, g);
            let (id, soft) = (g.id.clone(), t.soft);
            let mut detail = dates::ago(g.date, today);
            if g.coefficient != 1.0 {
                detail += &format!(", coef. {}", number(g.coefficient));
            }
            pressable(SharedString::from(format!("ligne-{id}")), format!("{} : {value}{suffix}", g.title), t)
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(10.0))
                .when(i > 0, |el| el.border_t_1().border_color(t.line))
                .hover(move |s| s.bg(soft))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(16.0, SEMIBOLD).line_height(px(21.0)).truncate().child(g.title.clone()))
                        .child(text(14.0, MEDIUM).line_height(px(19.0)).text_color(t.secondary).child(detail)),
                )
                .child(amount(value, suffix, (19.0, 14.0), 26.0, Some(t.secondary)))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.change(cx, |s| s.detail = Some(Detail::Grade(id.clone())))),
                )
        }))
        .child(div().h(px(6.0)))
}

pub fn detail(shell: &Shell, id: &str, t: &Theme, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let all = &shell.state.data.grades;
    let g = all.iter().find(|g| g.id == id)?;
    let subject = shell.state.subject(&g.subject_id);
    let ink = hsla(subject.color.adjust(if t.dark { 0.55 } else { -0.55 }));
    let (value, suffix) = written(shell, g);
    let steps = history(all);
    let place = steps.iter().position(|(step, _)| step.id == id);
    let before = place.and_then(|i| i.checked_sub(1)).map(|i| steps[i].1);
    let effect = place.zip(before).map(|(i, before)| {
        let after = steps[i].1;
        // L'écart est calculé sur les valeurs affichées, pour que le compte tombe juste
        let cents = |v: f64| (v * 100.0).round() / 100.0;
        let change = cents(after) - cents(before);
        let sign = if change > 0.0 { "+" } else { "" };
        if change.abs() < 0.005 { "Aucun".to_owned() } else { format!("{sign}{} point", number(change)) }
    });
    let mut facts = vec![("Coefficient", number(g.coefficient))];
    if let Some(class) = g.class_average {
        let (value, suffix) = shell.state.settings.grade_scale.format(class, g.out_of);
        facts.push(("Moyenne de la classe", value + &suffix));
    }
    facts.extend(effect.map(|e| ("Effet sur ta moyenne", e)));
    if g.bonus {
        facts.push(("Note bonus", "Ne compte que les points au-dessus de la moyenne".into()));
    }
    if g.optional {
        facts.push(("Note facultative", "Ne compte que si elle t'aide".into()));
    }
    let panel = sheet(t)
        .child(
            div()
                .p(px(24.0))
                .rounded(px(25.0))
                .bg(linear_gradient(
                    153.0,
                    linear_color_stop(alpha(subject.color, 0.28), 0.0),
                    linear_color_stop(alpha(subject.color, 0.08), 1.0),
                ))
                .text_color(ink)
                .child(text(17.0, SEMIBOLD).child(format!("{} {}", subject.emoji, subject.name)))
                .child(text(24.0, BOLD).line_height(px(30.0)).mt(px(6.0)).child(g.title.clone()))
                .child(text(15.0, MEDIUM).child(dates::long(g.date)))
                .child(amount(value, suffix, (60.0, 24.0), 66.0, None).mt(px(10.0))),
        )
        .child(div().px(px(12.0)).py(px(14.0)).flex().flex_col().gap(px(10.0)).children(facts.into_iter().map(
            |(name, value)| {
                div()
                    .flex()
                    .gap(px(16.0))
                    .child(text(17.0, MEDIUM).flex_1().text_color(t.secondary).child(name))
                    .child(text(17.0, BOLD).max_w(px(270.0)).text_right().child(value))
            },
        )))
        .child(close_button(t, cx).w_full());
    Some(overlay(shell, panel, t, cx))
}
