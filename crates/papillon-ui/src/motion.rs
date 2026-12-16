//! Mouvements : le ressort de Papillon et l'entrée des listes.

use gpui::{Animation, AnimationExt, AnyElement, IntoElement, SharedString, SpringConfig, Styled, px};
use std::time::Duration;

pub const SPRING: SpringConfig = SpringConfig::new(300.0, 20.0, 1.0);

pub fn ease_out_expo(t: f32) -> f32 {
    if t >= 1.0 { 1.0 } else { 1.0 - 2f32.powf(-10.0 * t) }
}

/// Fait apparaître un élément de liste : 300 ms, décalé de 40 ms par rang.
pub fn enter<E>(element: E, id: impl Into<SharedString>, index: usize, reduce: bool) -> AnyElement
where
    E: IntoElement + Styled + 'static,
{
    if reduce {
        return element.into_any_element();
    }
    let delay = 40.0 * index.min(12) as f32;
    let total = delay + 300.0;
    let animation = Animation::new(Duration::from_millis(total as u64));
    element
        .with_animation(id.into(), animation, move |element, t| {
            let t = ease_out_expo(((t * total - delay) / 300.0).clamp(0.0, 1.0));
            element.relative().top(px(22.0 * (1.0 - t))).opacity(t)
        })
        .into_any_element()
}
