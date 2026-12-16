//! Courbe de la moyenne générale : la souris la parcourt, comme le doigt dans Papillon.

use crate::{dates, shell::Shell};
use gpui::{prelude::*, *};
use papillon_core::{
    grades::{general_average, history},
    settings::number,
};
use papillon_ui::{BOLD, MEDIUM, Theme, alpha, amount, hsla, motion::SPRING, text};
use std::{cell::Cell, rc::Rc};

/// Valeur, légende et courbe. `large` : version de la page Notes. `None` : pas encore de moyenne.
pub fn panel(shell: &Shell, large: bool, t: &Theme, cx: &mut Context<Shell>) -> Option<Div> {
    let all = &shell.state.data.grades;
    let current = general_average(all)?;
    let steps = history(all);
    let chosen = shell.scrub.and_then(|i| steps.get(i));
    let today = shell.state.today();
    let (value, legend, after) = match chosen {
        Some((g, average)) => {
            let after = format!("après « {} » en {}", g.title, shell.state.subject(&g.subject_id).name);
            (*average, dates::ago(g.date, today), after)
        }
        None => {
            let pronote = shell.state.data.average;
            let other = pronote.map_or("estimée par Papillon".into(), |a| format!("{} selon Pronote", number(a)));
            (current, "moyenne générale".into(), other)
        }
    };
    let (size, line) = if large { (64.0, 70.0) } else { (40.0, 46.0) };
    let label = div()
        .flex_none()
        .w(px(if large { 250.0 } else { 148.0 }))
        .child(
            amount(number(value), "/20".into(), (size, size * 0.35), line, Some(t.secondary))
                .text_color(hsla(t.accent_text)),
        )
        .child(text(if large { 17.0 } else { 15.0 }, BOLD).line_height(px(22.0)).truncate().child(legend))
        .child(
            // Deux lignes réservées : la carte ne change pas de taille pendant le survol
            text(13.0, MEDIUM)
                .line_height(px(18.0))
                .h(px(36.0))
                .text_color(t.secondary)
                .child(div().line_clamp(2).text_ellipsis().child(after)),
        );
    let points: Vec<f32> = steps.iter().map(|(_, a)| *a as f32).collect();
    Some(div().flex().items_center().gap(px(18.0)).child(label).child(curve(
        shell,
        points,
        if large { 170.0 } else { 104.0 },
        t,
        cx,
    )))
}

/// Place d'un point, de 0 à 1 depuis le coin haut gauche. `i` peut tomber entre deux notes.
fn place(points: &[f32], i: f32) -> (f32, f32) {
    let last = points.len().saturating_sub(1);
    if last == 0 {
        return (0.5, 0.5);
    }
    let (min, max) = points.iter().fold((f32::MAX, f32::MIN), |(a, z), p| (a.min(*p), z.max(*p)));
    let span = (max - min).max(0.5);
    let i = i.clamp(0.0, last as f32);
    let k = (i as usize).min(last - 1);
    // Interpolation douce entre deux notes, sans dépasser leurs valeurs
    let f = i - k as f32;
    let f = f * f * (3.0 - 2.0 * f);
    let y = points[k] + (points[k + 1] - points[k]) * f;
    (i / last as f32, 1.0 - (y - min) / span)
}

fn curve(shell: &Shell, points: Vec<f32>, height: f32, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement {
    const INSET: f32 = 10.0;
    let last = points.len().saturating_sub(1);
    let color = t.accent_text;
    let area = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let (measured, dotted, drawn) = (area.clone(), points.clone(), points.clone());
    let drawing = move |k: f32| {
        let (points, measured) = (drawn.clone(), measured.clone());
        canvas(move |b, _, _| measured.set(b), move |b, _, window, _| paint(&points, k, color, b, window)).size_full()
    };
    let canvas = if t.reduce_motion {
        drawing(1.0).into_any_element()
    } else {
        let animation = Animation::new(std::time::Duration::from_millis(1100)).with_easing(ease_in_out);
        div().size_full().with_animation("trace", animation, move |el, k| el.child(drawing(k))).into_any_element()
    };
    let scrubbing = shell.scrub.is_some();
    let target = shell.scrub.unwrap_or(last).min(last) as f32;
    let (ring, guide) = (hsla(t.item), alpha(t.accent_text, 0.35));
    let marker = move |el: Div, i: f32| {
        let (x, y) = place(&dotted, i);
        let size = if scrubbing { 18.0 } else { 14.0 };
        el.when(scrubbing, |el| {
            el.child(div().absolute().left(relative(x)).top_0().h_full().ml(px(-1.0)).w(px(2.0)).bg(guide))
        })
        .child(
            div()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .ml(px(-size / 2.0))
                .mt(px(-size / 2.0))
                .size(px(size))
                .rounded_full()
                .bg(hsla(color))
                .border_3()
                .border_color(ring)
                .shadow_md(),
        )
    };
    let layer = div().absolute().inset_0();
    let marker = if t.reduce_motion {
        marker(layer, target).into_any_element()
    } else {
        // Le point glisse le long de la courbe jusqu'à la note survolée
        layer.with_spring("point", SpringAnimation::new(SPRING).to(target), marker).into_any_element()
    };
    div()
        .id("courbe")
        .flex_1()
        .min_w_0()
        .h(px(height))
        .p(px(INSET))
        .cursor(CursorStyle::PointingHand)
        .child(div().relative().size_full().child(canvas).child(marker))
        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
            let b = area.get();
            let k = (e.position.x - b.left()) / b.size.width.max(px(1.0));
            let i = (k.clamp(0.0, 1.0) * last as f32).round() as usize;
            if this.scrub != Some(i) {
                this.scrub = Some(i);
                cx.notify();
            }
        }))
        .on_hover(cx.listener(|this, over: &bool, _, cx| {
            if !over {
                this.scrub = None;
                cx.notify();
            }
        }))
}

fn paint(points: &[f32], drawn: f32, color: papillon_core::color::Rgb, b: Bounds<Pixels>, window: &mut Window) {
    if points.len() < 2 || drawn <= 0.0 {
        return;
    }
    const STEPS: usize = 120;
    let last = (points.len() - 1) as f32;
    let at = |k: f32| {
        let (x, y) = place(points, k * last);
        point(b.left() + b.size.width * x, b.top() + b.size.height * y)
    };
    let along: Vec<_> = (0..=STEPS).map(|i| at(i as f32 / STEPS as f32 * drawn)).collect();
    let mut area = PathBuilder::fill();
    let floor = b.bottom() + px(8.0);
    area.move_to(point(along[0].x, floor));
    along.iter().for_each(|p| area.line_to(*p));
    area.line_to(point(along[STEPS].x, floor));
    area.close();
    if let Ok(path) = area.build() {
        let shade = linear_gradient(
            180.0,
            linear_color_stop(alpha(color, 0.24 * drawn), 0.0),
            linear_color_stop(alpha(color, 0.0), 1.0),
        );
        window.paint_path(path, shade);
    }
    let mut line = PathBuilder::stroke(px(4.0));
    line.move_to(along[0]);
    along[1..].iter().for_each(|p| line.line_to(*p));
    if let Ok(path) = line.build() {
        window.paint_path(path, hsla(color));
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn la_courbe_passe_par_chaque_note() {
        let points = [10.0, 14.0, 12.0];
        assert_eq!(place(&points, 0.0), (0.0, 1.0));
        assert_eq!(place(&points, 1.0), (0.5, 0.0));
        assert_eq!(place(&points, 2.0), (1.0, 0.5));
        assert_eq!(place(&points, 9.0), (1.0, 0.5));
        assert_eq!(place(&[12.0], 0.0), (0.5, 0.5));
        assert_eq!(place(&[], 0.0), (0.5, 0.5));
    }
}
