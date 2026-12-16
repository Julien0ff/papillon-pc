//! Menu de la cantine : celui de Pronote, ou le PDF du site de l'établissement.

use crate::{live::clean_address, mail::Load, screens::attachments, shell::Shell, state::Page};
use gpui::{prelude::*, *};
use papillon_core::model::{Origin, Section};
use papillon_ui::{BOLD, MEDIUM, SEMIBOLD, Theme, card, empty, hsla, motion::enter, pill, text, title};

pub fn render(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let entries = shell.state.entries(Section::Menu);
    let page = div().p(px(10.0)).flex().flex_col().gap(px(12.0)).child(title(Section::Menu.label()).mb(px(4.0)));
    let site = shell.state.account_settings().menu_page;
    let page = page.children(site.map(|address| website(shell, &address, t, cx)));
    if entries.is_empty() {
        let linked = shell.state.account_settings().menu_page.is_some();
        return page.when(!linked, |el| {
            el.child(card(t, 20.0).child(empty("Rien à signaler", "Le menu n'est pas encore publié.", t)))
        });
    }
    page.children(entries.iter().enumerate().map(|(i, e)| {
        let row = card(t, 22.0)
            .px(px(20.0))
            .py(px(16.0))
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(text(15.0, SEMIBOLD).text_color(t.secondary).child(e.title.clone()))
                    .child(text(17.0, BOLD).line_height(px(25.0)).child(e.body.clone())),
            )
            .child(text(15.0, SEMIBOLD).flex_none().text_color(hsla(t.accent_text)).child(e.trailing.clone()));
        enter(row, format!("menu-{i}"), i, t.reduce_motion)
    }))
}

/// Menus trouvés sur le site de l'établissement.
fn website(shell: &Shell, address: &str, t: &Theme, cx: &mut Context<Shell>) -> Div {
    const SHOWN: usize = 6;
    let note = |label: String| text(15.0, MEDIUM).text_color(t.secondary).child(label);
    let panel = card(t, 22.0).p(px(20.0)).flex().flex_col().items_start().gap(px(14.0)).child(
        div()
            .child(text(21.0, BOLD).line_height(px(28.0)).child("Sur le site de ton établissement"))
            .child(note("Le menu s'ouvre dans ton navigateur.".into())),
    );
    let panel = match shell.menus.as_ref().map(|(_, load)| load) {
        None | Some(Load::Loading) => panel.child(note("Recherche du menu…".into())),
        Some(Load::Failed(error)) => panel.child(text(17.0, MEDIUM).child(error.clone())),
        Some(Load::Ready(files)) if files.is_empty() => {
            panel.child(text(17.0, MEDIUM).child("Aucun PDF trouvé sur cette page. Tu peux l'ouvrir pour vérifier."))
        }
        Some(Load::Ready(files)) => {
            // Un lien porte sa propre adresse : l'origine ne sert pas
            let files = files.iter().take(SHOWN).cloned().enumerate();
            let files = files.map(|(i, f)| (Origin::News(String::new()), i, f)).collect();
            panel.children(attachments(files, "menu", t, cx))
        }
    };
    let address = address.to_owned();
    panel.child(
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .child(pill("page-menu", None, "Ouvrir la page", false, t).on_click(move |_, _, cx| cx.open_url(&address)))
            .child(
                pill("chercher-menu", None, "Chercher de nouveau", false, t)
                    .on_click(cx.listener(|this, _, _, cx| this.load_menus(true, cx))),
            ),
    )
}

impl Shell {
    /// Enregistre l'adresse saisie dans les réglages. Vide : le menu du site est retiré.
    pub fn save_menu_page(&mut self, cx: &mut Context<Self>) {
        let typed = self.menu_page.read(cx).text().trim().to_owned();
        let address = clean_address(&typed);
        if address.is_none() && !typed.is_empty() {
            self.notice = Some("Cette adresse n'est pas valable. Elle ressemble à https://mon-lycee.fr/cantine".into());
            return cx.notify();
        }
        let found = address.is_some();
        self.menus = None;
        self.change(cx, |s| s.set_menu_page(address));
        if found {
            self.go(Page::Section(Section::Menu), cx);
        }
    }

    /// Cherche le menu sur le site, quand sa page est affichée.
    pub fn load_menus(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(page) = self.state.account_settings().menu_page else { return };
        let known = self.menus.as_ref().is_some_and(|(p, load)| *p == page && !matches!(load, Load::Failed(_)));
        let shown = self.state.page == Page::Section(Section::Menu);
        // Sans réseau dans les essais et les captures
        if !shown || known && !force || self.sync.is_none() {
            return;
        }
        self.menus = Some((page.clone(), Load::Loading));
        let address = page.clone();
        let task = cx.background_spawn(async move { papillon_services::menu::find(&address) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                if let Some((_, load)) = this.menus.as_mut().filter(|(p, _)| *p == page) {
                    *load = found.map_or_else(|error| Load::Failed(error.into()), Load::Ready);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}
