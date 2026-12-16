//! Cadre de la fenêtre : barre de titre, boutons, ombre et bords qu'on tire.

use crate::shell::Shell;
use gpui::{prelude::*, *};
use papillon_ui::{BOLD, Theme, assets::icon, hsla, text};

pub const BAR: f32 = 38.0;
const CORNER: f32 = 14.0;
/// Bande transparente autour de la fenêtre, pour son ombre et pour la redimensionner.
const MARGIN: f32 = 10.0;

/// Ce que l'appli doit dessiner elle-même. Rien, si le système fournit déjà sa barre de titre.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub bar: bool,
    corner: f32,
    /// Haut, droite, bas, gauche.
    margin: [f32; 4],
}

impl Frame {
    pub fn of(window: &mut Window, forced: bool) -> Self {
        match window.window_decorations() {
            Decorations::Client { tiling } if !cfg!(any(windows, target_os = "macos")) => {
                let full = window.is_maximized() || window.is_fullscreen();
                let side = |tiled: bool| if tiled || full { 0.0 } else { MARGIN };
                let margin = [side(tiling.top), side(tiling.right), side(tiling.bottom), side(tiling.left)];
                window.set_client_inset(px(margin.into_iter().fold(0.0, f32::max)));
                let free = margin.iter().all(|m| *m > 0.0);
                Self { bar: !window.is_fullscreen(), corner: if free { CORNER } else { 0.0 }, margin }
            }
            _ => Self { bar: forced || cfg!(any(windows, target_os = "macos")), ..Self::default() },
        }
    }

    /// Place prise par le cadre, en largeur et en hauteur.
    pub fn taken(&self) -> (f32, f32) {
        let [top, right, bottom, left] = self.margin;
        (left + right, top + bottom + if self.bar { BAR } else { 0.0 })
    }

    pub fn corner(&self) -> f32 {
        self.corner
    }
}

impl Shell {
    /// Entoure le contenu de la fenêtre.
    pub fn framed(&self, content: Stateful<Div>, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Div {
        let frame = self.frame;
        let [top, right, bottom, left] = frame.margin;
        let inner = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(hsla(t.over))
            .when(frame.corner > 0.0, |el| el.rounded(px(frame.corner)).border_1().border_color(t.line))
            .when(top + right + bottom + left > 0.0, |el| el.shadow_md())
            .when(frame.bar, |el| el.child(self.bar(t, window, cx)))
            .child(content.flex_1().min_h_0().w_full());
        let outer = div()
            .relative()
            .size_full()
            .pt(px(top))
            .pr(px(right))
            .pb(px(bottom))
            .pl(px(left))
            .text_color(hsla(t.text))
            .font_family(t.font)
            .child(inner);
        outer.children(edges(frame.margin))
    }

    fn bar(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ink = if window.is_window_active() { t.text.mix(t.over, 0.25) } else { t.text.mix(t.over, 0.6) };
        let name = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(svg().path("icons/papillon.svg").w(px(18.0)).h(px(17.5)).text_color(hsla(t.accent_text)))
            .child(text(13.0, BOLD).text_color(hsla(ink)).child("Papillon PC"));
        let bar = div()
            .id("barre-de-titre")
            .flex_none()
            .h(px(BAR))
            .w_full()
            .flex()
            .items_center()
            .window_control_area(WindowControlArea::Drag);
        if cfg!(target_os = "macos") {
            // Les trois boutons de macOS sont déjà à gauche
            return bar.justify_center().child(name).on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 { window.titlebar_double_click() } else { window.start_window_move() }
            });
        }
        let (grow, grow_label) =
            if window.is_maximized() { ("window-restore", "Rétablir") } else { ("window-max", "Agrandir") };
        let bar = bar
            .child(name.flex_1().pl(px(16.0)))
            .child(control("window-min", "Réduire", WindowControlArea::Min, ink, t))
            .child(control(grow, grow_label, WindowControlArea::Max, ink, t))
            .child(control("window-close", "Fermer", WindowControlArea::Close, ink, t).mr(px(8.0)));
        if cfg!(windows) {
            // Windows gère lui-même le déplacement et les boutons de ces zones
            return bar;
        }
        bar.on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.dragging = true))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.dragging = false))
            .on_mouse_down_out(cx.listener(|this, _, _, _| this.dragging = false))
            .on_mouse_move(cx.listener(|this, _, window, _| {
                // Dès que la souris bouge, pas avant : sinon le double clic se perdrait
                if std::mem::take(&mut this.dragging) {
                    window.start_window_move();
                }
            }))
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.zoom_window();
                }
            })
            .on_mouse_down(MouseButton::Right, |event, window, _| window.show_window_menu(event.position))
    }
}

fn control(
    name: &'static str,
    label: &'static str,
    area: WindowControlArea,
    ink: papillon_core::color::Rgb,
    t: &Theme,
) -> Stateful<Div> {
    let close = area == WindowControlArea::Close;
    let hover = if close { hsla(crate::shell::RED).opacity(0.85) } else { t.soft };
    div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .w(px(38.0))
        .h(px(28.0))
        .mr(px(2.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .hover(move |s| s.bg(hover))
        .occlude()
        .window_control_area(area)
        .child(icon(name, 20.0, ink))
        .when(!cfg!(windows), |el| {
            el.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(move |_, window, cx| {
                cx.stop_propagation();
                match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    _ => window.remove_window(),
                }
            })
        })
}

/// Bords et coins qu'on tire pour redimensionner, là où la fenêtre n'est pas collée à l'écran.
fn edges([top, right, bottom, left]: [f32; 4]) -> Vec<AnyElement> {
    const GRIP: f32 = 18.0;
    let grip = |edge: ResizeEdge, cursor: CursorStyle| {
        div().absolute().cursor(cursor).on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.start_window_resize(edge);
        })
    };
    let (t, r, b, l) = (top > 0.0, right > 0.0, bottom > 0.0, left > 0.0);
    let m = px(MARGIN);
    use CursorStyle::*;
    [
        (t, grip(ResizeEdge::Top, ResizeUpDown).top_0().left_0().right_0().h(m)),
        (b, grip(ResizeEdge::Bottom, ResizeUpDown).bottom_0().left_0().right_0().h(m)),
        (l, grip(ResizeEdge::Left, ResizeLeftRight).left_0().top_0().bottom_0().w(m)),
        (r, grip(ResizeEdge::Right, ResizeLeftRight).right_0().top_0().bottom_0().w(m)),
        (t && l, grip(ResizeEdge::TopLeft, ResizeUpLeftDownRight).top_0().left_0().size(px(GRIP))),
        (b && r, grip(ResizeEdge::BottomRight, ResizeUpLeftDownRight).bottom_0().right_0().size(px(GRIP))),
        (t && r, grip(ResizeEdge::TopRight, ResizeUpRightDownLeft).top_0().right_0().size(px(GRIP))),
        (b && l, grip(ResizeEdge::BottomLeft, ResizeUpRightDownLeft).bottom_0().left_0().size(px(GRIP))),
    ]
    .into_iter()
    .filter_map(|(free, el)| free.then(|| el.into_any_element()))
    .collect()
}
