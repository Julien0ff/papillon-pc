//! Petits composants communs à tous les écrans.

use crate::{Theme, alpha, assets::icon, hsla};
use gpui::{prelude::*, *};
use papillon_core::{color::Rgb, links};

pub const MEDIUM: FontWeight = FontWeight::MEDIUM;
pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;
pub const BOLD: FontWeight = FontWeight::BOLD;

pub fn text(size: f32, weight: FontWeight) -> Div {
    div().text_size(px(size)).font_weight(weight)
}

/// Valeur suivie de son unité, plus petite, posées sur la même ligne de base.
pub fn amount(value: String, unit: String, (big, small): (f32, f32), line: f32, unit_ink: Option<Hsla>) -> Div {
    // GPUI aligne le bas des boîtes : celle de l'unité est réduite d'autant que ses lettres sont moins hautes
    let unit_line = line - 0.66 * (big - small);
    div().flex().flex_none().items_end().child(text(big, BOLD).line_height(px(line)).child(value)).child(
        text(small, MEDIUM).line_height(px(unit_line)).when_some(unit_ink, |el, ink| el.text_color(ink)).child(unit),
    )
}

pub fn card(theme: &Theme, radius: f32) -> Div {
    div().bg(hsla(theme.item)).border_1().border_color(theme.line).rounded(px(radius))
}

/// Image qui remplit son cadre, coins arrondis. GPUI arrondit l'image entière et non la partie visible,
/// donc un contour de la couleur `behind` redessine les coins par-dessus.
pub fn cover(source: impl Into<ImageSource>, radius: f32, behind: Rgb) -> Div {
    const EDGE: f32 = 20.0;
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .child(img(source).size_full().object_fit(ObjectFit::Cover))
        .child(div().absolute().inset(px(-EDGE)).border(px(EDGE)).border_color(hsla(behind)).rounded(px(EDGE + radius)))
}

pub fn title(label: impl Into<SharedString>) -> Div {
    text(34.0, BOLD).line_height(px(41.0)).child(label.into())
}

/// Comportement commun à tout ce qui se clique : clavier, contour de focus et curseur.
pub fn pressable(id: impl Into<ElementId>, label: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    let ring = hsla(theme.accent_text);
    div()
        .id(id)
        .tab_index(0)
        .role(Role::Button)
        .aria_label(label)
        .cursor_pointer()
        .focus_visible(move |s| s.shadow(vec![ring_shadow(ring)]))
        .active(|s| s.opacity(0.7))
}

fn ring_shadow(color: Hsla) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.0), px(0.0)), blur_radius: px(0.0), spread_radius: px(3.0), inset: false }
}

/// Bouton en pilule. `selected` lui donne la couleur principale.
pub fn pill(
    id: impl Into<ElementId>,
    icon_name: Option<&'static str>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let label = label.into();
    let ink = if selected { theme.on_fill } else { theme.text };
    let hover = if selected { hsla(theme.fill.adjust(0.12)) } else { alpha(theme.text, 0.14) };
    pressable(id, label.clone(), theme)
        .aria_selected(selected)
        .h(px(44.0))
        .flex_none()
        .px(px(18.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .rounded(px(50.0))
        .bg(if selected { hsla(theme.fill) } else { theme.soft })
        .hover(move |s| s.bg(hover))
        .text_color(hsla(ink))
        .text_size(px(15.0))
        .font_weight(SEMIBOLD)
        .whitespace_nowrap()
        .when_some(icon_name, |el, name| el.child(icon(name, 20.0, ink)))
        .when(!label.is_empty(), |el| el.child(label))
}

/// Bouton rond avec une seule icône. `label` est lu par les lecteurs d'écran.
pub fn round(id: impl Into<ElementId>, icon_name: &'static str, label: &'static str, theme: &Theme) -> Stateful<Div> {
    let hover = alpha(theme.text, 0.14);
    pressable(id, label, theme)
        .size(px(44.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme.soft)
        .hover(move |s| s.bg(hover))
        .child(icon(icon_name, 22.0, theme.text))
}

pub fn switch(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool, theme: &Theme) -> Stateful<Div> {
    let id = id.into();
    let position = if on { 23.0 } else { 3.0 };
    let knob = div().absolute().top(px(3.0)).size(px(24.0)).rounded_full().bg(white()).shadow_sm();
    pressable(id, label, theme)
        .role(Role::Switch)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .relative()
        .flex_none()
        .w(px(50.0))
        .h(px(30.0))
        .rounded_full()
        .bg(if on { hsla(theme.fill) } else { alpha(theme.text, 0.2) })
        .child(if theme.reduce_motion {
            knob.left(px(position)).into_any_element()
        } else {
            knob.with_spring("bouton", SpringAnimation::new(crate::motion::SPRING).to(px(position)), |el, x| el.left(x))
                .into_any_element()
        })
}

/// Texte dont les adresses de sites s'ouvrent dans le navigateur. `ink` : leur couleur, ou celle du texte.
pub fn linked(id: impl Into<ElementId>, content: impl Into<SharedString>, ink: Option<Rgb>) -> AnyElement {
    let content = content.into();
    let found = links::find(&content);
    if found.is_empty() {
        return div().child(content).into_any_element();
    }
    let style = HighlightStyle {
        color: ink.map(hsla),
        underline: Some(UnderlineStyle { thickness: px(1.0), ..Default::default() }),
        ..Default::default()
    };
    let (ranges, urls): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let styled =
        StyledText::new(content).with_highlights(ranges.iter().map(|r| (r.clone(), style)).collect::<Vec<_>>());
    InteractiveText::new(id, styled)
        .on_click(ranges, move |i, _, cx| {
            cx.stop_propagation();
            cx.open_url(&urls[i]);
        })
        .into_any_element()
}

/// Message affiché quand une rubrique n'a rien à montrer.
pub fn empty(title: impl Into<SharedString>, body: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .p(px(40.0))
        .child(icon("papillon", 44.0, theme.accent))
        .child(text(19.0, BOLD).child(title.into()))
        .child(text(15.0, MEDIUM).text_color(theme.secondary).text_center().child(body.into()))
}
