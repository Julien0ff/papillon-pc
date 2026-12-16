//! Premier lancement, ajout d'un compte ou d'une cantine, et reconnexion.

use crate::{
    live::{Connection, Step},
    screens::pop,
    shell::Shell,
};
use gpui::{prelude::*, *};
use papillon_core::account::ServiceKind;
use papillon_services::ent::ENT_AURA;
use papillon_ui::{BOLD, MEDIUM, SEMIBOLD, Theme, card, landscape::landscape, pill, switch, text, text_field};

pub fn render(shell: &Shell, connection: &Connection, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let first = shell.state.accounts.is_empty();
    let (wing, tilt) = shell.wings();
    let panel =
        card(t, 25.0).w(px(500.0)).max_w(relative(0.94)).p(px(26.0)).flex().flex_col().gap(px(16.0)).shadow_xl().child(
            match &connection.step {
                Step::Choose => choose(shell, connection, first, t, cx),
                Step::Window(_) => waiting(connection, t, cx),
                Step::Working(label) => working(label, t),
                Step::Pin { wrong, .. } => pin(shell, *wrong, t, cx),
            },
        );
    div()
        .id("connexion")
        .relative()
        .size_full()
        .overflow_y_scroll()
        .child(landscape(shell.shown_hour(), shell.frame.corner(), t))
        .child(
            div()
                .relative()
                .min_h_full()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(22.0))
                .py(px(30.0))
                .child(
                    svg()
                        .path("icons/papillon.svg")
                        .w(px(92.0))
                        .h(px(89.0))
                        .text_color(white())
                        .with_transformation(Transformation::scale(size(wing, 1.0)).with_rotation(radians(tilt))),
                )
                .child(pop(panel, "connexion", 22.0, t.reduce_motion)),
        )
}

fn column() -> Div {
    div().flex().flex_col().gap(px(16.0))
}

fn heading(title: impl Into<SharedString>, body: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .child(text(28.0, BOLD).line_height(px(35.0)).child(title.into()))
        .child(text(16.0, MEDIUM).line_height(px(23.0)).mt(px(4.0)).text_color(t.secondary).child(body.into()))
}

fn choose(shell: &Shell, c: &Connection, first: bool, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let (title, body) = match (c.kind, &c.account, first) {
        (ServiceKind::Alise, ..) => (
            "Ajoute ta cantine",
            "Une fenêtre va s'ouvrir sur ton ENT. Connecte-toi, puis clique sur Alise : le solde arrive ici tout seul.",
        ),
        (_, Some(_), _) => {
            ("Reconnecte Pronote", "Passe par ton ENT, puis clique sur Pronote. Tes couleurs et tes tâches restent là.")
        }
        (_, None, true) => (
            "Bienvenue dans Papillon",
            "Une fenêtre va s'ouvrir sur ton ENT. Connecte-toi, puis clique sur Pronote : tes cours arrivent ici tout seuls.",
        ),
        (_, None, false) => (
            "Ajoute un compte",
            "Une fenêtre va s'ouvrir sur l'ENT. Connecte-toi avec ce compte, puis clique sur Pronote.",
        ),
    };
    let keep = c.keep;
    column()
        .child(heading(title, body, t))
        .when_some(c.error.clone(), |el, error| el.child(alert(error, t)))
        .child(
            pill("ent-aura", None, "ENT Auvergne-Rhône-Alpes", true, t)
                .h(px(52.0))
                .text_size(px(17.0))
                .on_click(cx.listener(|this, _, _, cx| this.open_ent(ENT_AURA, cx))),
        )
        .child(
            div().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w_0().child(text_field(&shell.address, t, cx)))
                    .child(pill("ent-autre", None, "Ouvrir", false, t).mt(px(27.0)).on_click(cx.listener(
                        |this, _, _, cx| {
                            let address = this.address.read(cx).text().to_owned();
                            this.open_ent(&address, cx);
                        },
                    ))),
            ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.0))
                .child(
                    div().flex_1().min_w_0().child(text(16.0, SEMIBOLD).child("Rester connecté à l'ENT")).child(
                        text(14.0, MEDIUM)
                            .line_height(px(19.0))
                            .text_color(t.secondary)
                            .child("Pratique sur ton ordinateur à toi. À éviter sur un ordinateur partagé."),
                    ),
                )
                .child(switch("rester-connecte", "Rester connecté à l'ENT", keep, t).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(c) = &mut this.connection {
                            c.keep = !c.keep;
                        }
                        cx.notify();
                    },
                ))),
        )
        .child(
            text(14.0, MEDIUM)
                .line_height(px(19.0))
                .text_color(t.secondary)
                .child("Papillon ne voit jamais ton mot de passe : tu le tapes sur le site de ton ENT."),
        )
        .child(div().flex().child(if first {
            pill("demo", None, "Voir avec un compte d'exemple", false, t)
                .on_click(cx.listener(|this, _, _, cx| this.use_demo(cx)))
        } else {
            back("Retour", t, cx)
        }))
}

fn back(label: &'static str, t: &Theme, cx: &mut Context<Shell>) -> Stateful<Div> {
    pill("retour", None, label, false, t).on_click(cx.listener(|this, _, _, cx| this.cancel_connection(cx)))
}

fn waiting(c: &Connection, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let name = if c.kind == ServiceKind::Alise { "Alise" } else { "Pronote" };
    column()
        .child(heading(
            "Continue dans l'autre fenêtre",
            format!("Connecte-toi à ton ENT, puis ouvre {name}. La fenêtre se fermera toute seule."),
            t,
        ))
        .child(div().flex().child(back("Annuler", t, cx)))
}

fn working(label: &'static str, t: &Theme) -> Div {
    column().child(heading("Encore quelques secondes", label, t))
}

fn pin(shell: &Shell, wrong: bool, t: &Theme, cx: &mut Context<Shell>) -> Div {
    column()
        .child(heading(
            "Ton code PIN Pronote",
            "Ton compte est protégé par un code. Pronote le demande une seule fois pour cet ordinateur.",
            t,
        ))
        .when(wrong, |el| el.child(alert("Ce code n'est pas le bon.".into(), t)))
        .child(text_field(&shell.pin, t, cx))
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    pill("valider-pin", None, "Valider", true, t)
                        .on_click(cx.listener(|this, _, _, cx| this.send_pin(cx))),
                )
                .child(back("Annuler", t, cx)),
        )
}

fn alert(message: SharedString, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .p(px(12.0))
        .rounded(px(16.0))
        .bg(t.soft)
        .child(papillon_ui::assets::icon("alert-triangle", 22.0, t.accent_text))
        .child(text(15.0, SEMIBOLD).line_height(px(20.0)).flex_1().min_w_0().child(message))
}
