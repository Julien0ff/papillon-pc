//! Menu de la cantine : celui de Pronote, ou le PDF ou l'image du site de l'établissement.

use crate::{live::clean_address, mail::Load, screens::attachments, shell::Shell, state::Page};
use chrono::Datelike;
use gpui::{prelude::*, *};
use papillon_core::{
    canteen::{Course, Day, Dish, Picture, first_shown},
    dates,
    model::{Origin, Section},
};
use papillon_services::{groq, menu};
use papillon_ui::{BOLD, MEDIUM, SEMIBOLD, Theme, card, empty, hsla, motion::enter, pill, text, title};

/// Où sont rangés les menus déjà lus.
pub const CANTEEN: &str = "canteen";
/// Images lues sur une page, au plus.
const PICTURES: usize = 3;

pub fn render(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let entries = shell.state.entries(Section::Menu);
    let page = div().p(px(10.0)).flex().flex_col().gap(px(12.0)).child(title(Section::Menu.label()).mb(px(4.0)));
    let site = shell.state.account_settings().menu_page;
    let page = page.children(week(shell, t, cx)).children(site.map(|address| website(shell, &address, t, cx)));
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

/// Un repas, ses plats rangés par famille.
fn meal(name: &str, dishes: &[Dish], t: &Theme) -> Option<Div> {
    let family = |course: Course| {
        let dishes: Vec<_> = dishes.iter().filter(|d| d.course == course).collect();
        let dish = |d: &&Dish| {
            let allergens = text(13.0, MEDIUM).line_height(px(18.0)).text_color(t.secondary);
            div()
                .child(text(17.0, SEMIBOLD).line_height(px(24.0)).child(d.name.clone()))
                .when(!d.allergens.is_empty(), |el| el.child(allergens.child(d.allergens.clone())))
        };
        (!dishes.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(text(14.0, BOLD).text_color(hsla(t.accent_text)).child(course.label()))
                .children(dishes.iter().map(dish))
        })
    };
    let heading = text(21.0, BOLD).line_height(px(28.0)).child(name.to_owned());
    let panel = card(t, 22.0).flex_1().min_w(px(300.0)).p(px(20.0)).flex().flex_col().gap(px(16.0));
    (!dishes.is_empty()).then(|| panel.child(heading).children(Course::ALL.into_iter().filter_map(family)))
}

/// Menu lu sur les images, un jour à la fois.
fn week(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Option<Div> {
    let (days, today) = (shell.state.canteen_days(), shell.state.today());
    let picked = days.iter().find(|d| Some(d.date) == shell.menu_day).copied();
    let day = picked.or_else(|| first_shown(&days, today))?;
    let tab = |d: &&Day| {
        let date = d.date;
        let label = match (date - today).num_days() {
            0 => "Aujourd'hui".to_owned(),
            1 => "Demain".to_owned(),
            _ => format!("{} {}", dates::day_name(date), date.day()),
        };
        pill(SharedString::from(format!("jour-menu-{date}")), None, label, date == day.date, t).on_click(cx.listener(
            move |this, _, _, cx| {
                this.menu_day = Some(date);
                cx.notify();
            },
        ))
    };
    let tabs: Vec<_> = days.iter().map(tab).collect();
    let meals = [meal("Déjeuner", &day.lunch, t), meal("Dîner", &day.dinner, t)];
    let meals = meals.into_iter().flatten().enumerate().map(|(i, panel)| {
        let key = format!("repas-{}-{i}", day.date);
        div().flex_1().min_w(px(300.0)).flex().child(enter(panel, key, i, t.reduce_motion))
    });
    let warning = "Lu automatiquement : il peut y avoir des erreurs. En cas d'allergie, vérifie sur l'image d'origine.";
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(div().flex().flex_wrap().gap(px(8.0)).children(tabs))
            .child(text(17.0, BOLD).px(px(4.0)).child(dates::long(day.date)))
            .child(div().flex().flex_wrap().items_stretch().gap(px(12.0)).children(meals))
            .child(text(15.0, MEDIUM).px(px(4.0)).text_color(t.secondary).child(warning)),
    )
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
            panel.child(text(17.0, MEDIUM).child("Aucun menu trouvé sur cette page. Tu peux l'ouvrir pour vérifier."))
        }
        Some(Load::Ready(files)) => {
            // Un lien porte sa propre adresse : l'origine ne sert pas
            let files = files.iter().take(SHOWN).cloned().enumerate();
            let files = files.map(|(i, f)| (Origin::News(String::new()), i, f)).collect();
            panel.children(attachments(files, "menu", t, cx))
        }
    };
    let pictures = shell.menus.as_ref().and_then(|(_, load)| load.ready()).is_some_and(|files| has_pictures(files));
    let panel = match &shell.menu_reading {
        Some(Load::Loading) => panel.child(note("Lecture du menu… Ça peut prendre une minute ou deux.".into())),
        Some(Load::Failed(error)) => panel.child(text(15.0, SEMIBOLD).child(error.clone())),
        _ if pictures && !shell.state.settings.read_menu => panel
            .child(note("Papillon peut lire cette image et afficher le menu ici, avec une clé Groq gratuite.".into()))
            .child(
                pill("activer-groq", Some("sparkles"), "Afficher le menu ici", true, t)
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx))),
            ),
        _ => panel,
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

fn has_pictures(files: &[papillon_core::model::File]) -> bool {
    files.iter().any(|f| f.url.as_deref().is_some_and(menu::is_picture))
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
        self.forget_menus();
        self.change(cx, |s| s.set_menu_page(address));
        self.save_canteen();
        if found {
            self.go(Page::Section(Section::Menu), cx);
        }
    }

    /// Oublie ce qui a été trouvé, et arrête la lecture en cours.
    pub(crate) fn forget_menus(&mut self) {
        self.menu_run += 1;
        (self.menus, self.menu_reading, self.menu_day) = (None, None, None);
    }

    /// Garde les menus lus, sauf ceux des pages que plus aucun compte n'utilise.
    pub fn save_canteen(&mut self) {
        let accounts = self.state.settings.accounts.values();
        let pages: Vec<_> = accounts.filter_map(|a| a.menu_page.as_deref()).collect();
        self.state.canteen.keep_pages(&pages);
        if let Some(Err(error)) = self.store.as_ref().map(|s| s.save(CANTEEN, &self.state.canteen)) {
            self.notice = Some(format!("Menu non enregistré. {error}").into());
        }
    }

    /// Range la clé saisie dans le trousseau, puis lit le menu.
    pub fn save_groq_key(&mut self, cx: &mut Context<Self>) {
        let typed = self.groq_key.read(cx).text().to_owned();
        let Some(key) = groq::clean_key(&typed).map(str::to_owned) else {
            self.notice = Some("Cette clé n'est pas valable. Une clé Groq commence par « gsk_ ».".into());
            return cx.notify();
        };
        self.groq_key.update(cx, |f, cx| f.set_text("", cx));
        let Some(sync) = self.sync.clone() else { return };
        let task = cx.background_spawn(async move { sync.secrets.set(groq::SECRET, &key) });
        cx.spawn(async move |this, cx| {
            let saved = task.await;
            this.update(cx, |this, cx| {
                this.change(cx, |s| s.settings.read_menu = true);
                if saved.is_err() {
                    this.notice =
                        Some("Le trousseau de ton système est inaccessible : il faudra remettre ta clé.".into());
                }
                this.forget_menus();
                if this.state.account_settings().menu_page.is_some() {
                    this.go(Page::Section(Section::Menu), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Efface la clé. Les menus déjà lus restent.
    pub fn remove_groq_key(&mut self, cx: &mut Context<Self>) {
        self.forget_menus();
        self.change(cx, |s| s.settings.read_menu = false);
        let Some(sync) = self.sync.clone() else { return };
        let task = cx.background_spawn(async move { sync.secrets.delete(groq::SECRET) });
        cx.spawn(async move |this, cx| {
            if task.await.is_err() {
                this.update(cx, |this, cx| {
                    let text = "Le trousseau n'a pas pu oublier ta clé. Cherche « papillon-pc » dedans pour l'effacer.";
                    this.notice = Some(text.into());
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Cherche le menu sur le site quand sa page est affichée, ou dès l'ouverture s'il reste à lire celui du jour.
    pub fn load_menus(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(page) = self.state.account_settings().menu_page else { return };
        let known = self.menus.as_ref().is_some_and(|(p, load)| *p == page && !matches!(load, Load::Failed(_)));
        let shown = self.state.page == Page::Section(Section::Menu);
        let today = self.state.today();
        let missing = self.state.settings.read_menu && !self.state.canteen_days().iter().any(|d| d.date == today);
        // Sans réseau dans les essais et les captures
        if !(shown || missing && self.menus.is_none()) || known && !force || self.sync.is_none() {
            return;
        }
        self.menu_run += 1;
        let run = self.menu_run;
        self.menus = Some((page.clone(), Load::Loading));
        self.menu_reading = None;
        let address = page.clone();
        let task = cx.background_spawn(async move { menu::find(&address) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                if this.menu_run != run {
                    return;
                }
                let files = found.as_ref().ok().cloned().unwrap_or_default();
                this.menus = Some((page, found.map_or_else(|error| Load::Failed(error.into()), Load::Ready)));
                let pictures = files.into_iter().filter_map(|f| f.url).filter(|url| menu::is_picture(url));
                this.read_pictures(pictures.take(PICTURES).collect(), cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Lit l'une après l'autre les images qui ne l'ont pas encore été.
    fn read_pictures(&mut self, pictures: Vec<String>, cx: &mut Context<Self>) {
        let (Some(sync), Some((page, _))) = (self.sync.clone(), self.menus.as_ref()) else { return };
        if !self.state.settings.read_menu || pictures.is_empty() {
            return;
        }
        let (page, run, today) = (page.clone(), self.menu_run, self.state.today());
        self.menu_reading = Some(Load::Loading);
        cx.spawn(async move |this, cx| {
            let secrets = sync.clone();
            let key = cx.background_spawn(async move { secrets.secrets.get(groq::SECRET) }).await;
            let mut error = key.is_err().then(|| "Le trousseau de ton système est inaccessible.".to_owned());
            let key = key.ok().flatten();
            if key.is_none() && error.is_none() {
                error = Some("Ta clé Groq n'est plus là. Remets-la dans les réglages.".into());
            }
            let mut seen = Vec::new();
            for url in pictures {
                let Some(key) = key.clone() else { break };
                let download = cx.background_spawn(async move { menu::download(&url) });
                let picture = match download.await {
                    Ok(picture) => picture,
                    Err(problem) => {
                        error = Some(problem);
                        continue;
                    }
                };
                let hash = groq::fingerprint(&picture);
                seen.push(hash.clone());
                let Ok(current) =
                    this.update(cx, |this, _| (this.menu_run == run).then(|| this.state.canteen.knows(&page, &hash)))
                else {
                    return;
                };
                match current {
                    None => return,
                    Some(true) => continue,
                    Some(false) => {}
                }
                let read = cx.background_spawn(async move { groq::Reader::new(key).read(&picture, today) }).await;
                match read {
                    Ok(days) => {
                        let kept = this.update(cx, |this, cx| {
                            this.state.canteen.add(&page, Picture { hash, days });
                            this.save_canteen();
                            cx.notify();
                        });
                        if kept.is_err() {
                            return;
                        }
                    }
                    Err(problem) => {
                        error = Some(problem.to_string());
                        // Inutile d'insister avec les autres images
                        if matches!(problem, groq::ReadError::Key | groq::ReadError::Wait(_)) {
                            break;
                        }
                    }
                }
            }
            this.update(cx, |this, cx| {
                if this.menu_run != run {
                    return;
                }
                if error.is_none() {
                    this.state.canteen.keep_only(&page, &seen);
                    this.save_canteen();
                    if this.state.canteen_days().is_empty() {
                        error = Some("Aucun menu de cette semaine sur les images de la page.".into());
                    }
                }
                this.menu_reading = Some(error.map_or(Load::Ready(()), |e| Load::Failed(e.into())));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
