//! Carte de cantine : une carte en relief qui suit la souris, et le solde en grand.

use crate::shell::Shell;
use gpui::{prelude::*, *};
use papillon_core::{account::ServiceKind, model::Section};
use papillon_ui::{
    BOLD, MEDIUM, Theme,
    assets::icon,
    card, empty, hsla,
    pass::{HEIGHT, Pass, WIDTH, pass_card},
    pill, text, title,
};
use std::{cell::Cell, rc::Rc};

pub fn render(shell: &Shell, t: &Theme, width: f32, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let page = div().p(px(10.0)).flex().flex_col().gap(px(16.0)).child(title(Section::Cards.label()));
    let link = shell.state.service(ServiceKind::Alise);
    let expired = link.and_then(|l| shell.state.caches.get(&l.id)).is_some_and(|c| c.gate.refused);
    let account = shell.state.account();
    let refresh = link.map(|_| {
        let id = account.id.clone();
        let label = if shell.syncing() { "Mise à jour…" } else { "Mettre le solde à jour" };
        pill("solde", None, label, true, t).on_click(cx.listener(move |this, _, _, cx| {
            // La session d'Alise ne dure pas : quand elle est finie, il faut repasser par l'ENT
            if expired { this.connect(ServiceKind::Alise, Some(id.clone()), cx) } else { this.refresh(true, cx) }
        }))
    });
    let Some(entry) = shell.state.entries(Section::Cards).first() else {
        let hint = "Aucune carte de cantine n'est liée à ce compte.";
        return page.child(card(t, 20.0).child(empty("Pas de solde", hint, t))).children(refresh);
    };
    let hidden = shell.state.account_settings().hide_name;
    let pass = Pass {
        heading: "Carte de cantine".into(),
        brand: "alise".into(),
        balance: entry.trailing.clone(),
        holder: if hidden { "Élève".into() } else { format!("{} {}", account.first_name, account.last_name) },
        detail: account.class_name.clone(),
    };
    let area = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let measured = area.clone();
    let visual = div()
        .id("carte")
        .relative()
        .flex_none()
        .w(px(WIDTH + 60.0))
        .h(px(HEIGHT + 90.0))
        .flex()
        .items_center()
        .justify_center()
        .child(canvas(move |b, _, _| measured.set(b), |_, _, _, _| ()).absolute().inset_0())
        .child(pass_card(pass, shell.tilt()))
        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
            let b = area.get();
            let part = |x: Pixels, from: Pixels, size: Pixels| ((x - from) / size.max(px(1.0))) * 2.0 - 1.0;
            let at = (
                part(e.position.x, b.left(), b.size.width).clamp(-1.0, 1.0),
                part(e.position.y, b.top(), b.size.height).clamp(-1.0, 1.0),
            );
            this.lean(Some(at), cx);
        }))
        .on_hover(cx.listener(|this, over: &bool, _, cx| {
            if !over {
                this.lean(None, cx);
            }
        }));
    let low = entry.trailing.starts_with('-');
    let ink = if low { t.tinted(crate::shell::RED) } else { t.text };
    let side = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(14.0))
        .child(
            div()
                .child(text(17.0, BOLD).text_color(t.secondary).child("Solde"))
                .child(text(72.0, BOLD).line_height(px(80.0)).text_color(hsla(ink)).child(entry.trailing.clone()))
                .child(text(17.0, MEDIUM).line_height(px(24.0)).text_color(t.secondary).child(entry.body.clone())),
        )
        .when(low, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("alert-triangle", 22.0, ink))
                    .child(text(17.0, MEDIUM).child("Ton solde est négatif : pense à recharger ta carte.")),
            )
        })
        .children(refresh)
        .when(expired, |el| {
            el.child(
                text(15.0, MEDIUM)
                    .text_color(t.secondary)
                    .child("Alise oublie vite ta connexion : il faudra repasser par l'ENT."),
            )
        });
    let wide = width > 900.0;
    page.child(
        card(t, 25.0)
            .px(px(30.0))
            .py(px(26.0))
            .flex()
            .items_center()
            .gap(px(44.0))
            .when(!wide, |el| el.flex_col().items_start())
            .child(visual)
            .child(side),
    )
}
