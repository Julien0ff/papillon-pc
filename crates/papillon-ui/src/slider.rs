//! Curseur utilisable à la souris et au clavier.

use crate::{Theme, hsla};
use gpui::{prelude::*, *};
use papillon_core::color::Rgb;
use std::{ops::RangeInclusive, rc::Rc};

type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Slider {
    id: SharedString,
    label: SharedString,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    track: Hsla,
    fill: Rgb,
    ring: Rgb,
    on_change: OnChange,
}

/// Valeur la plus proche du pas, pour une position de 0 à 1 le long du curseur.
pub fn value_at(position: f32, range: &RangeInclusive<f32>, step: f32) -> f32 {
    let (min, max) = (*range.start(), *range.end());
    let raw = min + position.clamp(0.0, 1.0) * (max - min);
    (min + ((raw - min) / step).round() * step).clamp(min, max)
}

impl Slider {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        value: f32,
        range: RangeInclusive<f32>,
        step: f32,
        theme: &Theme,
        on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.clamp(*range.start(), *range.end()),
            range,
            step,
            track: theme.soft,
            fill: theme.fill,
            ring: theme.accent_text,
            on_change: Rc::new(on_change),
        }
    }

    /// Couleurs pour un curseur posé sur une image ou un paysage.
    pub fn on_picture(mut self) -> Self {
        self.track = crate::alpha(Rgb::WHITE, 0.35);
        self.fill = Rgb::WHITE;
        self.ring = Rgb(0xF2A93B);
        self
    }
}

struct Dragging(SharedString);

const KNOB: f32 = 22.0;

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let bounds = window.use_keyed_state(self.id.clone(), cx, |_, _| Bounds::<Pixels>::default());
        let (min, max) = (*self.range.start(), *self.range.end());
        let k = (self.value - min) / (max - min);
        let pick = {
            let (range, step, on_change) = (self.range.clone(), self.step, self.on_change.clone());
            Rc::new(move |x: Pixels, b: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                let usable = (b.size.width - px(KNOB)).max(px(1.0));
                on_change(value_at((x - b.origin.x - px(KNOB / 2.0)) / usable, &range, step), window, cx);
            })
        };
        let (down, drag, key) = (pick.clone(), pick, self.on_change.clone());
        let (value, step, range, id) = (self.value, self.step, self.range.clone(), self.id.clone());
        let (measured, ring) = (bounds.clone(), hsla(self.ring));
        div()
            .id(self.id.clone())
            .relative()
            .h(px(44.0))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .px(px(KNOB / 2.0))
            .rounded(px(22.0))
            .border_2()
            .border_color(transparent_black())
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(|s| s.border_color(ring))
            .role(Role::Slider)
            .aria_label(self.label.clone())
            .aria_numeric_value(value as f64)
            .aria_min_numeric_value(min as f64)
            .aria_max_numeric_value(max as f64)
            .child(canvas(move |b, _, cx| measured.update(cx, |m, _| *m = b), |_, _, _, _| ()).absolute().inset_0())
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(8.0))
                    .rounded_full()
                    .bg(self.track)
                    .child(div().h_full().w(relative(k)).rounded_full().bg(hsla(self.fill)))
                    .child(
                        div()
                            .absolute()
                            .left(relative(k))
                            .top(px(4.0 - KNOB / 2.0))
                            .ml(px(-KNOB / 2.0))
                            .size(px(KNOB))
                            .rounded_full()
                            .bg(white())
                            .border_1()
                            .border_color(black().opacity(0.15))
                            .shadow_md(),
                    ),
            )
            .on_mouse_down(MouseButton::Left, move |e, window, cx| down(e.position.x, *bounds.read(cx), window, cx))
            .on_drag(Dragging(id.clone()), |_, _, _, cx| cx.new(|_| Empty))
            .on_drag_move(move |e: &DragMoveEvent<Dragging>, window, cx| {
                if e.drag(cx).0 == id {
                    drag(e.event.position.x, e.bounds, window, cx);
                }
            })
            .on_key_down(move |e, window, cx| {
                let (min, max) = (*range.start(), *range.end());
                let next = match e.keystroke.key.as_str() {
                    "left" | "down" => value - step,
                    "right" | "up" => value + step,
                    "pagedown" => value - step * 10.0,
                    "pageup" => value + step * 10.0,
                    "home" => min,
                    "end" => max,
                    _ => return,
                };
                cx.stop_propagation();
                key(next.clamp(min, max), window, cx);
            })
    }
}
