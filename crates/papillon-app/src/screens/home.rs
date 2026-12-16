//! Accueil : le paysage de la journée, les accès rapides, les tâches et la moyenne.

use crate::{
    dates,
    screens::{absences, average, grades, tasks},
    shell::{Shell, section_icon},
    state::Page,
};
use gpui::{prelude::*, *};
use papillon_core::{
    color::Rgb,
    day::{DayState, clock, columns, duration},
    model::{Course, Section},
    settings::Wallpaper,
};
use papillon_ui::{
    BOLD, MEDIUM, SEMIBOLD, Theme, alpha, assets::icon, card, course_colors, cover, empty, hsla, landscape::landscape,
    motion::SPRING, pill, pressable, slider::Slider, text,
};

const HERO_HEIGHT: f32 = 470.0;
const SIDE: f32 = 24.0;

pub fn render(shell: &mut Shell, t: &Theme, width: f32, cx: &mut Context<Shell>) -> impl IntoElement {
    let hero = hero(shell, t, width, cx);
    let shell = &*shell;
    let visible = shell.state.visible_sections();
    let quick: Vec<Section> = [Section::Cards, Section::Menu, Section::Absences, Section::News, Section::Messages]
        .into_iter()
        .filter(|s| visible.contains(s))
        .take(4)
        .collect();
    let has = |s| visible.contains(&s);
    let tasks = has(Section::Tasks).then(|| tasks_card(shell, t, width, cx));
    let average = has(Section::Grades).then(|| average_card(shell, t, cx));
    let wide = width > 960.0;
    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(hero)
        .child(
            div()
                .grid()
                .grid_cols(if wide { quick.len().max(1) as u16 } else { 2 })
                .gap(px(10.0))
                .children(quick.into_iter().map(|s| quick_access(shell, s, t, cx))),
        )
        .child(
            div()
                .flex()
                .when(!wide, |el| el.flex_col())
                .gap(px(14.0))
                .children(
                    tasks.map(|el| {
                        div().when(wide, |el| el.flex_basis(relative(0.6)).flex_grow(1.0)).min_w_0().child(el)
                    }),
                )
                .children(
                    average.map(|el| {
                        div().when(wide, |el| el.flex_basis(relative(0.4)).flex_grow(1.0)).min_w_0().child(el)
                    }),
                ),
        )
}

/// Titre et phrase qui résument la journée.
fn headline(shell: &Shell) -> (String, String) {
    let s = &shell.state;
    let name = |c: &Course| s.subject(&c.subject_id).name;
    match s.day_state() {
        DayState::Empty if s.day == s.today() => ("Aucun cours aujourd'hui".into(), "Profite de ta journée !".into()),
        DayState::Empty => ("Aucun cours".into(), dates::long(s.day)),
        DayState::During { course, left_min } => {
            (name(course), format!("{} avec {}, encore {}", course.room, course.teacher, duration(left_min)))
        }
        DayState::Break { next, in_min, label } => {
            (label.into(), format!("{} dans {}, {}", name(next), duration(in_min), next.room))
        }
        DayState::Before { next } => {
            let account = s.account_settings();
            let hello =
                if account.hide_name { "Bonjour".into() } else { format!("Bonjour {}", s.account().first_name) };
            (hello, format!("{} à {}, {}", name(next), clock(next.start_hour()), next.room))
        }
        DayState::Finished => ("Journée terminée".into(), "Plus aucun cours ce jour-là".into()),
    }
}

fn hero(shell: &mut Shell, t: &Theme, width: f32, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let wallpaper = shell.state.account_settings().wallpaper.effective();
    let hour = shell.shown_hour();
    let veil = |from: f32, to: f32| {
        div().absolute().inset_0().bg(linear_gradient(
            180.0,
            linear_color_stop(black().opacity(from), 0.0),
            linear_color_stop(black().opacity(to), 1.0),
        ))
    };
    let background = match wallpaper {
        Wallpaper::Landscape => landscape(hour, 25.0, t).into_any_element(),
        Wallpaper::Gradient { colors, seed } => div()
            .absolute()
            .inset_0()
            .child(cover(shell.mesh(&colors, seed), 25.0, t.over))
            .child(veil(0.4, 0.45).rounded(px(25.0)))
            .into_any_element(),
        Wallpaper::Image { path } => div()
            .absolute()
            .inset_0()
            .child(cover(path, 25.0, t.over))
            .child(veil(0.5, 0.55).rounded(px(25.0)))
            .into_any_element(),
    };
    let shell = &*shell;
    let s = &shell.state;
    let (head, sub) = headline(shell);
    let courses = s.courses_on(s.day);
    let places = columns(&courses);
    let k = s.position(hour);
    let (wing, tilt) = shell.wings();
    let arc = 22.0 * (k * 2.0 - 1.0).powi(2);
    let field = width - SIDE * 2.0;
    let (big, small) = if width < 900.0 { (38.0, 16.0) } else { (56.0, 19.0) };
    let (start, end) = s.bounds();

    div()
        .id("ma-journee")
        .relative()
        .h(px(HERO_HEIGHT))
        .rounded(px(25.0))
        .overflow_hidden()
        .text_color(white())
        .child(background)
        .child(
            div()
                .absolute()
                .top(px(22.0))
                .left(px(SIDE))
                .right(px(SIDE))
                .flex()
                .justify_between()
                .items_start()
                .gap(px(14.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(big, BOLD).line_height(px(60.0)).truncate().child(head))
                        .child(text(small, SEMIBOLD).line_height(px(26.0)).mt(px(4.0)).truncate().child(sub)),
                )
                .child(div().flex().flex_none().gap(px(6.0)).children(s.week_days().map(|d| {
                    let on = d == s.day;
                    let bg = if on { white() } else { alpha(Rgb::WHITE, 0.16) };
                    let color = if on { Rgb(0x16324F) } else { Rgb::WHITE };
                    pressable(SharedString::from(format!("jour-{d}")), dates::long(d), t)
                        .aria_selected(on)
                        .w(px(52.0))
                        .h(px(58.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .rounded(px(20.0))
                        .bg(bg)
                        .text_color(hsla(color))
                        .when(!on, |el| el.hover(|el| el.bg(alpha(Rgb::WHITE, 0.3))))
                        .child(text(14.0, MEDIUM).line_height(px(17.0)).child(dates::short_day(d)))
                        .child(text(19.0, BOLD).line_height(px(23.0)).child(d.format("%-d").to_string()))
                        .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.select_day(d))))
                }))),
        )
        .children(gaps(&courses).into_iter().map(|(from, to)| {
            let left = (from - start) / (end - start);
            gap(from, to, SIDE + field * left, field * (to - from) / (end - start) - 5.0)
        }))
        .children(courses.iter().zip(places).map(|(c, (column, count))| {
            let left = (c.start_hour() - start) / (end - start);
            let w = (c.end_hour() - c.start_hour()) / (end - start) / count as f32;
            block(shell, c, left + w * column as f32, w, field, t, cx)
        }))
        .child(
            svg()
                .path("icons/papillon.svg")
                .absolute()
                .left(px(SIDE + field * k - 23.0))
                .top(px(146.0 + arc))
                .w(px(46.0))
                .h(px(44.6))
                .text_color(white())
                .with_transformation(Transformation::scale(size(wing, 1.0)).with_rotation(radians(tilt))),
        )
        .child(
            div()
                .absolute()
                .bottom(px(12.0))
                .left(px(SIDE))
                .right(px(SIDE))
                .flex()
                .items_center()
                .gap(px(14.0))
                .text_color(white())
                .child(play_button(shell, t, cx))
                .child(text(19.0, BOLD).w(px(54.0)).flex_none().child(clock(s.hour())))
                .child(
                    Slider::new(
                        "heure",
                        "Heure de la journée",
                        s.hour(),
                        start..=end,
                        0.05,
                        t,
                        cx.processor(|this: &mut Shell, h: f32, _, cx| this.change(cx, |s| s.set_hour(h))),
                    )
                    .on_picture(),
                )
                .when(!s.live(), |el| {
                    el.child(white_pill("maintenant", "clock", "Maintenant", t).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.change(cx, |s| s.back_to_now());
                        },
                    )))
                }),
        )
}

/// Trous d'au moins trois quarts d'heure entre deux cours qui ont lieu.
fn gaps(courses: &[&Course]) -> Vec<(f32, f32)> {
    let mut found = Vec::new();
    let mut busy_until = None;
    for c in courses.iter().filter(|c| !c.canceled()) {
        if let Some(end) = busy_until.filter(|end| c.start_hour() - end >= 0.75) {
            found.push((end, c.start_hour()));
        }
        busy_until = Some(busy_until.unwrap_or(0.0f32).max(c.end_hour()));
    }
    // Un cours annulé garde sa place à l'écran
    found.retain(|(from, to)| !courses.iter().any(|c| c.canceled() && c.start_hour() < *to && *from < c.end_hour()));
    found
}

/// Temps libre entre deux cours, posé sur le paysage.
fn gap(from: f32, to: f32, left: f32, width: f32) -> Div {
    let name = if from < 13.0 && to > 12.0 { "Pause de midi" } else { "Temps libre" };
    let length = duration(((to - from) * 60.0).round() as u32);
    div()
        .absolute()
        .bottom(px(72.0))
        .left(px(left))
        .w(px(width))
        .h(px(58.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .rounded(px(20.0))
        .border_1()
        .border_dashed()
        .border_color(white().opacity(0.55))
        .bg(black().opacity(0.28))
        .when(width > 120.0, |el| el.child(text(14.0, BOLD).line_height(px(18.0)).child(name)))
        .child(text(14.0, SEMIBOLD).line_height(px(18.0)).child(length))
}

fn white_pill(id: &'static str, name: &'static str, label: &'static str, t: &Theme) -> Stateful<Div> {
    pressable(id, label, t)
        .h(px(46.0))
        .flex_none()
        .px(px(18.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(50.0))
        .text_size(px(15.0))
        .font_weight(BOLD)
        .whitespace_nowrap()
        .bg(white())
        .hover(|s| s.bg(white().opacity(0.85)))
        .text_color(black())
        .child(icon(name, 20.0, Rgb::BLACK))
        .child(label)
}

fn play_button(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement {
    let (name, label) = if shell.state.playing() { ("pause", "Pause") } else { ("play", "Voir ma journée") };
    white_pill("lecture", name, label, t).on_click(cx.listener(|this, _, _, cx| this.change(cx, |s| s.toggle_play())))
}

fn block(
    shell: &Shell,
    c: &Course,
    left: f32,
    w: f32,
    field: f32,
    t: &Theme,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let hour = shell.state.hour();
    let subject = shell.state.subject(&c.subject_id);
    let colors = course_colors(subject.color, t.dark, c.canceled());
    let current = !c.canceled() && c.start_hour() <= hour && hour < c.end_hour();
    let height = if current {
        172.0
    } else if c.end_hour() <= hour {
        96.0
    } else {
        122.0
    };
    let key = SharedString::from(format!("bloc-{}", c.id));
    let lift = if shell.is_hovered(&key) { 8.0 } else { 0.0 };
    let place = if c.canceled() { "Annulé".to_owned() } else { c.room.clone() };
    let from = c.start_hour();
    let narrow = field * w < 84.0;
    let el = pressable(key.clone(), format!("{}, {} à {}", subject.name, clock(from), place), t)
        .absolute()
        .left(px(SIDE + field * left))
        .w(px(field * w - 5.0))
        .overflow_hidden()
        .px(px(if narrow { 8.0 } else { 12.0 }))
        .py(px(11.0))
        .when(narrow, |el| el.items_center())
        .flex()
        .flex_col()
        .gap(px(2.0))
        .rounded(px(25.0))
        .border_1()
        .border_color(colors.border)
        .bg(linear_gradient(
            180.0,
            linear_color_stop(hsla(colors.top), 0.0),
            linear_color_stop(hsla(colors.bottom), 1.0),
        ))
        .text_color(hsla(colors.ink))
        .child(div().w(px(30.0)).h(px(6.0)).mb(px(5.0)).flex_none().rounded_full().bg(hsla(colors.ink)))
        .child(
            text(14.0, BOLD)
                .line_height(px(18.0))
                .truncate()
                .when(c.canceled(), |el| el.line_through())
                .child(if narrow { subject.emoji } else { subject.name }),
        )
        .child(text(14.0, SEMIBOLD).line_height(px(18.0)).truncate().child(place))
        .child(text(14.0, MEDIUM).line_height(px(18.0)).child(clock(from)))
        .on_hover(shell.hover_listener(key.clone(), cx))
        .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.set_hour(from + 0.02))));
    if t.reduce_motion {
        return el.bottom(px(72.0)).h(px(height)).into_any_element();
    }
    // Au survol, la carte grandit un peu au lieu de se déplacer
    let grow = SpringAnimation::new(SPRING).to(px(height + lift)).from(px(0.0));
    el.bottom(px(72.0))
        .with_spring(SharedString::from(format!("{key}-h")), grow, |el, h| el.h(h.max(px(0.0))))
        .into_any_element()
}

fn quick_access(shell: &Shell, section: Section, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let (name, color) = section_icon(section);
    let entry = shell.state.entries(section).first();
    let unread = shell.state.unread(section);
    let today = shell.state.today();
    let days = if section == Section::Menu { shell.state.canteen_days() } else { Vec::new() };
    let meal = days.iter().find(|d| d.date >= today).map(|d| match (d.date - today).num_days() {
        0 => d.summary(),
        _ => format!("{} : {}", dates::day_name(d.date), d.summary()),
    });
    let detail = match (section, entry) {
        (Section::Menu, None) if meal.is_some() => meal.unwrap_or_default(),
        (Section::Absences, _) => absences::summary(&shell.state.data.absences),
        (_, None) => "Rien à signaler".to_owned(),
        (Section::Messages, Some(_)) if unread > 0 => {
            format!("{unread} non lu{}", if unread > 1 { "s" } else { "" })
        }
        (Section::Cards, Some(e)) => format!("{} restants", e.trailing),
        (Section::Menu, Some(e)) => e.body.clone(),
        (_, Some(e)) => e.title.clone(),
    };
    let key = SharedString::from(format!("acces-{section:?}"));
    let lift = if shell.is_hovered(&key) { -4.0 } else { 0.0 };
    let el = pressable(key.clone(), format!("{} : {detail}", section.label()), t)
        .relative()
        .bg(hsla(t.item))
        .border_1()
        .border_color(t.line)
        .rounded(px(22.0))
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(icon(name, 32.0, color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(text(17.0, BOLD).line_height(px(22.0)).child(section.label()))
                .child(text(15.0, MEDIUM).line_height(px(20.0)).truncate().text_color(t.secondary).child(detail)),
        )
        .on_hover(shell.hover_listener(key, cx))
        .on_click(cx.listener(move |this, _, _, cx| this.go(Page::Section(section), cx)));
    let spring = SpringAnimation::new(SPRING).to(px(lift));
    div().child(el.with_spring("survol", spring, |el, y| el.top(y)))
}

fn header(label: String, page: Section, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let (name, color) = section_icon(page);
    let ink = t.text.mix(t.item, 0.35);
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(icon(name, 24.0, color))
        .child(text(17.0, BOLD).flex_1().min_w_0().truncate().text_color(hsla(ink)).child(label))
        .child(
            pill(SharedString::from(format!("plus-{page:?}")), None, "Afficher plus", false, t)
                .text_size(px(14.0))
                .on_click(cx.listener(move |this, _, _, cx| this.go(Page::Section(page), cx))),
        )
}

fn tasks_card(shell: &Shell, t: &Theme, width: f32, cx: &mut Context<Shell>) -> Div {
    let left = shell.state.remaining();
    let today = shell.state.today();
    let mut list: Vec<_> = shell.state.tasks().collect();
    // Les tâches restantes d'abord, puis par échéance, et celles en retard à la fin. Celles qu'on vient de cocher gardent leur place.
    list.sort_by_key(|h| (shell.state.is_done(h) != shell.just_checked.contains(&h.id), h.due < today, h.due));
    list.truncate(if width > 1100.0 || width <= 960.0 { 3 } else { 2 });
    let label = format!("Tâches, {}", tasks::remaining(left));
    let panel =
        card(t, 25.0).h_full().p(px(14.0)).flex().flex_col().gap(px(12.0)).child(header(label, Section::Tasks, t, cx));
    if list.is_empty() {
        return panel.child(empty("Aucune tâche", "Profite de ton temps libre !", t));
    }
    let count = list.len() as u16;
    panel.child(
        div()
            .flex_1()
            .grid()
            .grid_cols(count)
            .gap(px(10.0))
            .children(list.into_iter().map(|h| tasks::task(shell, h, t, cx))),
    )
}

fn average_card(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let all = &shell.state.data.grades;
    let panel = card(t, 25.0).h_full().p(px(14.0)).flex().flex_col().gap(px(10.0)).child(header(
        "Moyenne".into(),
        Section::Grades,
        t,
        cx,
    ));
    let Some(average) = average::panel(shell, false, t, cx) else {
        return panel.child(empty("Pas encore de moyenne", "Elle s'affichera dès ta première note.", t));
    };
    let cards = grades::latest(all, 2).into_iter().map(|g| grades::grade_card(shell, g, t, cx));
    let cards: Vec<_> = cards.map(|el| div().flex_1().min_w_0().child(el)).collect();
    panel.child(average).child(div().flex().gap(px(8.0)).children(cards))
}
