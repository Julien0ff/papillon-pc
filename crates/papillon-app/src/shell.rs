//! Fenêtre principale : barre latérale, page affichée, détail d'un cours et animations continues.

use crate::{
    frame::Frame,
    live::{Connection, Removal},
    mail::{Compose, Load, Thread},
    screens::{self, grades::Order},
    state::{AppState, Detail, Page},
    update::Progress,
};
use chrono::NaiveDate;
use gpui::{prelude::*, *};
use papillon_core::{
    account::{Account, ServiceKind},
    color::Rgb,
    dates,
    model::{File, Section},
    settings::{Settings, Wallpaper},
};
use papillon_services::{
    sync::Sync,
    update::{Release, Updater},
};
use papillon_store::Store;
use papillon_ui::{
    BOLD, FieldEvent, MEDIUM, TextField, Theme, alpha, assets::icon, bind_text_keys, card, hsla, mesh, motion::SPRING,
    pill, pressable, round, text,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

actions!(papillon, [FocusNext, FocusPrevious, Close, Quit, OpenSettings]);

pub fn bind_keys(cx: &mut App) {
    bind_text_keys(cx);
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        KeyBinding::new("escape", Close, None),
        // GPUI n'accepte pas « secondary » ici : il faut nommer la touche de chaque système
        KeyBinding::new(if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" }, Quit, None),
        KeyBinding::new(if cfg!(target_os = "macos") { "cmd-," } else { "ctrl-," }, OpenSettings, None),
    ]);
}

/// Durée d'un battement d'ailes en vol, et au repos.
const FLAP: f32 = 0.9;
const BREATH: f32 = 1.8;
/// Inclinaison de la carte de cantine au repos, en radians.
const REST: (f32, f32) = (0.16, -0.3);

pub struct Shell {
    pub state: AppState,
    pub notice: Option<SharedString>,
    /// Point survolé sur la courbe de la moyenne.
    pub scrub: Option<usize>,
    pub order: Order,
    /// Devoirs cochés depuis l'arrivée sur la page : ils gardent leur place.
    pub just_checked: HashSet<String>,
    /// Dernier devoir terminé, et nombre de fois, pour rejouer sa petite fête.
    pub burst: (String, usize),
    pub thread: Option<Thread>,
    pub thread_scroll: ScrollHandle,
    pub compose: Option<Compose>,
    /// Actualité affichée.
    pub reading: Option<String>,
    /// Actualités dont le texte a été demandé à Pronote.
    pub articles: HashMap<String, Load<()>>,
    /// Menus trouvés sur le site de l'établissement, avec la page où ils ont été cherchés.
    pub menus: Option<(String, Load<Vec<File>>)>,
    /// Lecture des images du menu. `None` : rien à lire.
    pub menu_reading: Option<Load<()>>,
    /// Jour du menu choisi. `None` : aujourd'hui ou le prochain.
    pub menu_day: Option<NaiveDate>,
    /// Recherche de menu en cours : une plus ancienne s'arrête d'elle-même.
    pub(crate) menu_run: usize,
    pub menu_page: Entity<TextField>,
    pub groq_key: Entity<TextField>,
    /// Cadre que l'appli dessine autour de son contenu.
    pub frame: Frame,
    /// Montre la barre de titre même sans vraie fenêtre, pour les captures.
    pub show_bar: bool,
    /// Un appui sur la barre de titre attend de savoir s'il déplace la fenêtre.
    pub(crate) dragging: bool,
    /// Matière dont on choisit la couleur dans les réglages.
    pub edited_subject: Option<String>,
    /// Élément survolé, pour les mouvements au passage de la souris.
    pub hovered: Option<SharedString>,
    pub accounts_open: bool,
    /// Accès au réseau et au trousseau. Absent dans les essais et les captures.
    pub sync: Option<Arc<Sync>>,
    /// Recherche de nouvelles versions. Absente dans les essais et les captures.
    pub updater: Option<Arc<Updater>>,
    /// Version plus récente que celle-ci.
    pub release: Option<Release>,
    pub progress: Progress,
    /// Dossier des données de l'appli.
    pub folder: Option<PathBuf>,
    /// Où vont les pièces jointes ouvertes.
    pub downloads: Option<PathBuf>,
    pub connection: Option<Connection>,
    pub removal: Option<Removal>,
    /// Tâche en cours d'ajout : matière et nombre de jours.
    pub new_task: Option<(String, u64)>,
    pub address: Entity<TextField>,
    pub pin: Entity<TextField>,
    pub rename: Entity<TextField>,
    pub task_text: Entity<TextField>,
    pub reply: Entity<TextField>,
    pub search: Entity<TextField>,
    pub subject: Entity<TextField>,
    pub letter: Entity<TextField>,
    pub(crate) pushing: HashSet<String>,
    pub(crate) syncing: HashSet<String>,
    /// Derniers devoirs envoyés à chaque service.
    pub(crate) pushed: HashMap<String, Vec<(String, bool)>>,
    pub(crate) store: Option<Store>,
    saved: Settings,
    focus: FocusHandle,
    scroll: ScrollHandle,
    mesh: Option<(Vec<Rgb>, u32, Arc<RenderImage>)>,
    /// Heure affichée, qui rejoint celle de l'état avec un ressort.
    shown: SpringState,
    last_frame: Instant,
    /// Amplitude et avancée du battement d'ailes.
    flap: (f32, f32),
    flap_until: Instant,
    /// Inclinaison de la carte de cantine, et celle qu'elle rejoint.
    tilt: [SpringState; 2],
    tilt_target: (f32, f32),
    frames: Option<Vec<f32>>,
    _appearance: Subscription,
}

impl Shell {
    pub fn new(state: AppState, store: Option<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.spawn(async move |this, cx| {
            for turn in 1u64.. {
                cx.background_executor().timer(Duration::from_secs(7)).await;
                let alive = this.update(cx, |shell, cx| {
                    shell.state.set_now(chrono::Local::now().naive_local());
                    if turn % 2 == 0 {
                        shell.flap_until = Instant::now() + Duration::from_secs_f32(BREATH * 0.9);
                    }
                    shell.refresh(false, cx);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let now = Instant::now();
        let shown = SpringState { position: state.hour(), velocity: 0.0 };
        let frames = std::env::var_os("PAPILLON_FPS").map(|_| Vec::new());
        let mut state = state;
        if frames.is_some() {
            state.toggle_play();
        }
        let address = cx
            .new(|cx| TextField::new("Ou l'adresse d'un autre ENT, ou de ton Pronote", "https://", cx).max_chars(500));
        let pin = cx.new(|cx| TextField::new("Code PIN", "", cx).masked().max_chars(20));
        let rename = cx.new(|cx| TextField::new("Nom", "Nom donné par Pronote", cx).max_chars(60));
        let task_text = cx.new(|cx| TextField::new("À faire", "Réviser le chapitre 3", cx).max_chars(500));
        let reply = cx.new(|cx| TextField::new("Ta réponse", "Écris ta réponse", cx).rows(3).max_chars(10_000));
        let search = cx.new(|cx| TextField::new("Destinataires", "Chercher un nom ou une matière", cx).max_chars(60));
        let subject = cx.new(|cx| TextField::new("Objet", "Question sur le devoir", cx).max_chars(150));
        let letter = cx.new(|cx| TextField::new("Message", "Bonjour,", cx).rows(8).max_chars(10_000));
        let page = state.account_settings().menu_page.unwrap_or_default();
        let menu_page = cx.new(|cx| {
            let mut field =
                TextField::new("Adresse de la page du menu", "https://mon-lycee.fr/cantine", cx).max_chars(500);
            field.set_text(&page, cx);
            field
        });
        let groq_key = cx.new(|cx| TextField::new("Clé Groq", "", cx).masked().max_chars(200));
        for field in [&address, &pin, &rename, &task_text, &reply, &search, &subject, &letter, &menu_page, &groq_key] {
            cx.subscribe(field, Self::field_changed).detach();
        }
        let first = state.accounts.is_empty().then(|| Connection::new(ServiceKind::Pronote, None));
        Self {
            sync: None,
            updater: None,
            release: None,
            progress: Progress::default(),
            folder: None,
            downloads: None,
            connection: first,
            removal: None,
            new_task: None,
            address,
            pin,
            rename,
            task_text,
            reply,
            search,
            subject,
            letter,
            pushing: HashSet::new(),
            syncing: HashSet::new(),
            pushed: HashMap::new(),
            saved: state.settings.clone(),
            state,
            notice: None,
            scrub: None,
            order: Order::Average,
            just_checked: HashSet::new(),
            burst: Default::default(),
            thread: None,
            thread_scroll: ScrollHandle::new(),
            compose: None,
            reading: None,
            articles: HashMap::new(),
            menus: None,
            menu_reading: None,
            menu_day: None,
            menu_run: 0,
            menu_page,
            groq_key,
            frame: Frame::default(),
            show_bar: false,
            dragging: false,
            edited_subject: None,
            hovered: None,
            accounts_open: false,
            store,
            focus,
            scroll: ScrollHandle::new(),
            mesh: None,
            shown,
            last_frame: now,
            flap: (0.0, 0.0),
            flap_until: now,
            // Elle arrive de profil, puis se tourne vers nous
            tilt: [REST.0, REST.1 - 1.0].map(|position| SpringState { position, velocity: 0.0 }),
            tilt_target: REST,
            frames,
            _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        }
    }

    fn field_changed(&mut self, field: Entity<TextField>, event: &FieldEvent, cx: &mut Context<Self>) {
        let value = field.read(cx).text().to_owned();
        match event {
            FieldEvent::Submitted if field == self.address => self.open_ent(&value, cx),
            FieldEvent::Submitted if field == self.pin => self.send_pin(cx),
            FieldEvent::Submitted if field == self.task_text => self.save_task(cx),
            FieldEvent::Submitted if field == self.reply => self.send_reply(cx),
            FieldEvent::Submitted if field == self.letter => self.send_letter(cx),
            FieldEvent::Submitted if field == self.menu_page => self.save_menu_page(cx),
            FieldEvent::Submitted if field == self.groq_key => self.save_groq_key(cx),
            FieldEvent::Changed if field == self.search => cx.notify(),
            FieldEvent::Changed if field == self.rename => {
                if let Some(id) = self.edited_subject.clone() {
                    self.change(cx, |s| s.rename_subject(&id, &value));
                }
            }
            _ => {}
        }
    }

    /// Ouvre ou ferme la personnalisation d'une matière.
    pub fn edit_subject(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let style = id.as_ref().and_then(|id| self.state.account_settings().subjects.get(id).cloned());
        let name = style.and_then(|s| s.name).unwrap_or_default();
        self.rename.update(cx, |f, cx| f.set_text(&name, cx));
        self.edited_subject = id;
        cx.notify();
    }

    pub fn save_task(&mut self, cx: &mut Context<Self>) {
        let value = self.task_text.read(cx).text().to_owned();
        if value.trim().is_empty() {
            return;
        }
        let Some((subject, days)) = self.new_task.take() else { return };
        let due = self.state.today() + chrono::Days::new(days);
        self.change(cx, |s| s.add_task(&subject, &value, due));
        self.task_text.update(cx, |f, cx| f.set_text("", cx));
    }

    /// Modifie l'état, enregistre les réglages s'ils ont changé, et redessine.
    pub fn change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut AppState)) {
        f(&mut self.state);
        if self.state.settings != self.saved {
            self.saved = self.state.settings.clone();
            if let Some(Err(error)) = self.store.as_ref().map(|s| s.save_settings(&self.saved)) {
                self.notice = Some(format!("Réglage non enregistré. {error}").into());
            }
        }
        cx.notify();
    }

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.close_panels(cx);
        self.change(cx, |s| s.go(page));
        self.load_article(cx);
        self.load_menus(false, cx);
    }

    /// Referme tout ce qui ne concerne que la page ou le compte qu'on quitte.
    pub(crate) fn close_panels(&mut self, cx: &mut Context<Self>) {
        self.accounts_open = false;
        self.edited_subject = None;
        self.removal = None;
        self.new_task = None;
        self.scrub = None;
        self.just_checked.clear();
        self.burst.0.clear();
        self.thread = None;
        self.compose = None;
        self.reading = None;
        self.tilt = [REST.0, REST.1 - 1.0].map(|position| SpringState { position, velocity: 0.0 });
        self.tilt_target = REST;
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        cx.notify();
    }

    fn switch_account(&mut self, id: &str, cx: &mut Context<Self>) {
        self.close_panels(cx);
        self.change(cx, |s| s.switch_account(id));
        self.account_changed(cx);
        self.refresh(false, cx);
    }

    /// Remet à zéro ce qui dépend du compte affiché.
    pub(crate) fn account_changed(&mut self, cx: &mut Context<Self>) {
        self.articles.clear();
        self.forget_menus();
        let page = self.state.account_settings().menu_page.unwrap_or_default();
        self.menu_page.update(cx, |f, cx| f.set_text(&page, cx));
    }

    pub fn theme(&self, window: &Window) -> Theme {
        let dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        Theme::new(&self.state.settings, dark)
    }

    pub fn shown_hour(&self) -> f32 {
        self.shown.position
    }

    /// Largeur des ailes, et inclinaison du vol en radians.
    pub fn wings(&self) -> (f32, f32) {
        let (strength, phase) = self.flap;
        (1.0 - strength * (0.5 - 0.5 * phase.cos()), (self.shown.velocity * 0.05).clamp(-0.22, 0.22))
    }

    /// Le battement s'installe et s'éteint en douceur : large en vol, à peine visible au repos.
    fn beat(&mut self, dt: f32) {
        let flying = self.state.playing() || self.moving();
        let target = match (flying, self.last_frame < self.flap_until) {
            (true, _) => 0.42,
            (_, true) => 0.2,
            _ => 0.0,
        };
        let (strength, phase) = &mut self.flap;
        *strength += (target - *strength) * (1.0 - (-dt * 5.0).exp());
        *phase += dt / if flying { FLAP } else { BREATH } * std::f32::consts::TAU;
        if *strength < 0.004 && target == 0.0 {
            self.flap = (0.0, 0.0);
        }
    }

    pub fn tilt(&self) -> (f32, f32) {
        if self.state.settings.reduce_motion { REST } else { (self.tilt[0].position, self.tilt[1].position) }
    }

    /// La souris est à cet endroit de la carte, de -1 à 1. `None` : elle est partie.
    pub fn lean(&mut self, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        self.tilt_target = at.map_or(REST, |(x, y)| (-y * 0.26, x * 0.36));
        cx.notify();
    }

    fn tilting(&self) -> bool {
        let far = |s: &SpringState, to: f32| (s.position - to).abs() > 0.0005 || s.velocity.abs() > 0.001;
        far(&self.tilt[0], self.tilt_target.0) || far(&self.tilt[1], self.tilt_target.1)
    }

    fn moving(&self) -> bool {
        (self.shown.position - self.state.hour()).abs() > 0.002 || self.shown.velocity.abs() > 0.01
    }

    fn flying(&self) -> bool {
        self.state.playing() || self.moving() || self.last_frame < self.flap_until || self.flap.0 > 0.0
    }

    /// Écoute le survol d'un élément pour l'animer.
    pub fn hover_listener(
        &self,
        id: SharedString,
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |this, over: &bool, _, cx| {
            if *over {
                this.hovered = Some(id.clone());
            } else if this.hovered.as_ref() == Some(&id) {
                this.hovered = None;
            }
            cx.notify();
        })
    }

    pub fn is_hovered(&self, id: &str) -> bool {
        !self.state.settings.reduce_motion && self.hovered.as_deref() == Some(id)
    }

    pub fn mesh(&mut self, colors: &[Rgb], seed: u32) -> Arc<RenderImage> {
        match &self.mesh {
            Some((c, s, image)) if c == colors && *s == seed => image.clone(),
            _ => {
                let image = mesh::render(colors, seed, 480, 190);
                self.mesh = Some((colors.to_vec(), seed, image.clone()));
                image
            }
        }
    }

    /// Fait avancer tout ce qui bouge en continu.
    fn advance(&mut self, window: &mut Window) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        self.state.tick(dt.min(0.1));
        let target = self.state.hour();
        if self.state.settings.reduce_motion || self.state.playing() || !self.moving() {
            self.shown = SpringState { position: target, velocity: 0.0 };
        } else {
            self.shown = SPRING.step(self.shown, target, dt.min(0.05));
        }
        self.beat(dt.min(0.1));
        let home = self.state.page == Page::Section(Section::Home) || self.connection.is_some();
        let calm = self.state.settings.reduce_motion && !self.state.playing();
        if home && !calm && self.flying() {
            window.request_animation_frame();
        }
        if self.state.page == Page::Section(Section::Cards) && !self.state.settings.reduce_motion && self.tilting() {
            let soft = SpringConfig::new(120.0, 14.0, 1.0);
            self.tilt[0] = soft.step(self.tilt[0], self.tilt_target.0, dt.min(0.05));
            self.tilt[1] = soft.step(self.tilt[1], self.tilt_target.1, dt.min(0.05));
            window.request_animation_frame();
        }
        self.measure(dt);
    }

    /// `PAPILLON_FPS=1` joue la journée au lancement et affiche la fluidité mesurée.
    fn measure(&mut self, dt: f32) {
        let Some(frames) = &mut self.frames else { return };
        if self.state.playing() {
            frames.push(dt * 1000.0);
        } else if frames.len() > 30 {
            frames.remove(0);
            frames.sort_by(f32::total_cmp);
            let mean = frames.iter().sum::<f32>() / frames.len() as f32;
            println!(
                "{} images, {:.1} images/s, médiane {:.1} ms, 99 % sous {:.1} ms",
                frames.len(),
                1000.0 / mean,
                frames[frames.len() / 2],
                frames[frames.len() * 99 / 100]
            );
            frames.clear();
        }
    }

    fn close(&mut self, _: &Close, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts_open = false;
        self.notice = None;
        self.removal = None;
        self.new_task = None;
        self.compose = None;
        self.thread = None;
        self.reading = None;
        self.change(cx, |s| s.detail = None);
    }

    fn sidebar(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sections = self.state.visible_sections();
        let (main, more): (Vec<Section>, Vec<Section>) = sections.into_iter().partition(|s| *s <= Section::Grades);
        div()
            .w(px(220.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(14.0))
            .pt(px(22.0))
            .pb(px(14.0))
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .px(px(10.0))
                    .pb(px(18.0))
                    .child(svg().path("icons/papillon.svg").w(px(32.0)).h(px(31.0)).text_color(hsla(t.accent_text)))
                    .child(
                        svg().path("icons/mot-papillon.svg").w(px(113.0)).h(px(32.0)).text_color(hsla(t.accent_text)),
                    ),
            )
            .child(
                div()
                    .id("rubriques")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(main.into_iter().map(|s| self.nav_item(s, t, cx)))
                    .child(div().h(px(10.0)).flex_none())
                    .children(more.into_iter().map(|s| self.nav_item(s, t, cx))),
            )
            .children(self.update_button("maj", t, cx).map(|b| div().flex_none().px(px(6.0)).py(px(6.0)).child(b)))
            .children(self.freshness(t, cx))
            .child(self.account_button(t, cx))
    }

    /// « Mis à jour à 10:21 », avec un bouton pour recommencer.
    fn freshness(&self, t: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let link = self.state.service(ServiceKind::Pronote)?;
        let updated = self.state.caches.get(&link.id).and_then(|c| c.updated_at);
        let label = match updated {
            _ if self.syncing() => "Mise à jour…".to_owned(),
            Some(at) if at.date() == self.state.today() => format!("Mis à jour à {}", at.format("%H:%M")),
            Some(at) => format!("Mis à jour le {}", dates::day_month(at.date())),
            None => "Pas encore mis à jour".to_owned(),
        };
        let soft = t.soft;
        Some(
            pressable("actualiser", format!("{label}. Mettre à jour maintenant"), t)
                .flex_none()
                .px(px(14.0))
                .py(px(8.0))
                .mb(px(4.0))
                .rounded(px(16.0))
                .hover(move |s| s.bg(soft))
                .child(text(14.0, MEDIUM).line_height(px(18.0)).text_color(t.secondary).child(label))
                .on_click(cx.listener(|this, _, _, cx| this.refresh(true, cx))),
        )
    }

    /// Ce qui empêche les données d'être à jour, et quoi faire.
    fn trouble(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let link = self.state.service(ServiceKind::Pronote)?;
        let cached = self.state.caches.get(&link.id)?;
        if let Some(message) = &cached.gate.message {
            let account = self.state.account().id.clone();
            return Some(banner("alert-triangle", message, t).when(cached.gate.refused, |el| {
                el.child(pill("reconnecter", None, "Se reconnecter", true, t).on_click(
                    cx.listener(move |this, _, _, cx| this.connect(ServiceKind::Pronote, Some(account.clone()), cx)),
                ))
            }));
        }
        let failed: Vec<&str> = cached.failed.iter().map(|s| s.label()).collect();
        (!failed.is_empty()).then(|| {
            let message = format!("Pronote n'a pas donné ces rubriques cette fois : {}.", failed.join(", "));
            banner("alert-triangle", &message, t)
        })
    }

    fn nav_item(&self, section: Section, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = self.state.page == Page::Section(section);
        let (name, color) = section_icon(section);
        let soft = t.soft;
        pressable(SharedString::from(section.label()), section.label(), t)
            .role(Role::Tab)
            .aria_selected(on)
            .flex_none()
            .h(px(44.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(20.0))
            .text_size(px(17.0))
            .font_weight(BOLD)
            .map(|el| {
                if on {
                    el.bg(alpha(t.accent, if t.dark { 0.27 } else { 0.13 })).text_color(hsla(t.accent_text))
                } else {
                    el.hover(move |s| s.bg(soft))
                }
            })
            .child(icon(name, 24.0, color))
            .child(div().flex_1().child(section.label()))
            .when(self.state.unread(section) > 0, |el| {
                el.child(
                    text(13.0, BOLD)
                        .min_w(px(22.0))
                        .h(px(22.0))
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(hsla(t.fill))
                        .text_color(hsla(t.on_fill))
                        .child(self.state.unread(section).to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.go(Page::Section(section), cx)))
    }

    fn account_button(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let account = self.state.account();
        let soft = t.soft;
        div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                pressable("compte", format!("Changer de compte. Compte actif : {}", account.first_name), t)
                    .aria_expanded(self.accounts_open)
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .p(px(6.0))
                    .rounded(px(24.0))
                    .hover(move |s| s.bg(soft))
                    .child(self.avatar(account, 40.0, t))
                    .child(name_and_class(&account.first_name, &account.class_name, t))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.accounts_open = !this.accounts_open;
                        cx.notify();
                    })),
            )
            .child(
                round("reglages", "gears", "Réglages", t)
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx))),
            )
            .when(self.accounts_open, |el| el.child(deferred(self.account_menu(t, cx)).with_priority(1)))
    }

    fn account_menu(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.state.account().id.clone();
        let soft = t.soft;
        let menu = card(t, 25.0)
            .absolute()
            .left_0()
            .bottom(px(60.0))
            .w(px(330.0))
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .shadow_xl()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.accounts_open = false;
                this.removal = None;
                cx.notify();
            }))
            .children(self.state.accounts.iter().map(|a| {
                let id = a.id.clone();
                let removal = Removal::Account(id.clone());
                let sure = self.removal.as_ref() == Some(&removal);
                let canteen = a.services.iter().any(|s| s.kind.is_canteen());
                let detail = format!("{}, {}", a.class_name, if canteen { "cantine liée" } else { "sans cantine" });
                let person = pressable(
                    SharedString::from(format!("compte-{id}")),
                    format!("Passer au compte de {}", a.first_name),
                    t,
                )
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.0))
                .p(px(8.0))
                .rounded(px(18.0))
                .hover(move |s| s.bg(soft))
                .child(self.avatar(a, 40.0, t))
                .child(name_and_class(&a.first_name, &detail, t))
                .when(a.id == active && !sure, |el| el.child(icon("check", 22.0, t.accent_text)))
                .on_click(cx.listener(move |this, _, _, cx| this.switch_account(&id, cx)));
                let label = format!("Supprimer le compte de {}", a.first_name);
                let bin = SharedString::from(format!("jeter-{}", a.id));
                div().flex().items_center().gap(px(2.0)).child(person).child(if sure {
                    danger(bin, "Supprimer ?", format!("Confirmer : {label}"), t)
                        .on_click(cx.listener(move |this, _, _, cx| this.remove(removal.clone(), cx)))
                } else {
                    pressable(bin, label, t)
                        .size(px(38.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .hover(move |s| s.bg(soft))
                        .child(icon("trash", 20.0, t.text.mix(t.item, 0.4)))
                        .on_click(cx.listener(move |this, _, _, cx| this.remove(removal.clone(), cx)))
                })
            }))
            .child(
                pressable("ajouter-compte", "Ajouter un compte", t)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .p(px(8.0))
                    .rounded(px(18.0))
                    .hover(move |s| s.bg(soft))
                    .child(
                        div()
                            .size(px(40.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(soft)
                            .child(icon("plus", 22.0, t.text)),
                    )
                    .child(text(17.0, BOLD).child("Ajouter un compte"))
                    .on_click(cx.listener(|this, _, _, cx| this.connect(ServiceKind::Pronote, None, cx))),
            );
        screens::pop(menu, "menu-comptes", 12.0, t.reduce_motion)
    }
}

impl Shell {
    /// Photo du compte, ou sa première lettre.
    pub fn avatar(&self, account: &Account, size: f32, t: &Theme) -> AnyElement {
        let (name, fill, ink) = (account.first_name.clone(), t.fill, t.on_fill);
        let letter = move || initial(&name, size, fill, ink).into_any_element();
        match self.state.settings.accounts.get(&account.id).and_then(|s| s.photo.clone()) {
            Some(photo) => {
                img(photo).size(px(size)).flex_none().rounded_full().with_fallback(letter).into_any_element()
            }
            None => letter(),
        }
    }
}

/// Première lettre d'un nom dans un rond.
pub fn initial(name: &str, size: f32, fill: Rgb, ink: Rgb) -> Div {
    let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
    text(size * 0.45, BOLD)
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(hsla(fill))
        .text_color(hsla(ink))
        .child(letter)
}

/// Bouton rouge d'une action qui efface quelque chose.
pub fn danger(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    spoken: impl Into<SharedString>,
    t: &Theme,
) -> Stateful<Div> {
    pressable(id, spoken, t)
        .h(px(40.0))
        .flex_none()
        .px(px(14.0))
        .flex()
        .items_center()
        .rounded_full()
        .bg(hsla(RED))
        .hover(|s| s.bg(hsla(RED.adjust(-0.15))))
        .text_color(white())
        .text_size(px(14.0))
        .font_weight(BOLD)
        .child(label.into())
}

/// Rouge « danger » et vert « tout va bien » de Papillon.
pub const RED: Rgb = Rgb(0xC50000);
pub const GREEN: Rgb = Rgb(0x00A846);

pub fn name_and_class(name: &str, class: &str, t: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(text(17.0, BOLD).line_height(px(21.0)).truncate().child(name.to_owned()))
        .child(text(14.0, MEDIUM).line_height(px(18.0)).truncate().text_color(t.secondary).child(class.to_owned()))
}

/// Icône d'une rubrique, et sa couleur propre.
pub fn section_icon(section: Section) -> (&'static str, Rgb) {
    match section {
        Section::Home => ("home", Rgb(0x26B290)),
        Section::Courses => ("calendar", Rgb(0xF0592B)),
        Section::Tasks => ("tasks", Rgb(0x5B62F0)),
        Section::Grades => ("grades", Rgb(0x00A9C7)),
        Section::Messages => ("text-bubble", Rgb(0x962DD8)),
        Section::Cards => ("card", Rgb(0xC800AD)),
        Section::Menu => ("cutlery", Rgb(0x46C700)),
        Section::Absences => ("chair", Rgb(0xFFAE00)),
        Section::News => ("newspaper", Rgb(0x0080FF)),
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance(window);
        let t = self.theme(window);
        if cx.reduce_motion() != t.reduce_motion {
            let reduce = t.reduce_motion;
            cx.defer(move |cx| cx.set_reduce_motion(reduce));
        }
        let connecting = self.connection.take();
        let connection_screen =
            connecting.as_ref().map(|c| screens::connect::render(self, c, &t, cx).into_any_element());
        self.connection = connecting;
        if let Wallpaper::Gradient { colors, seed } = self.state.account_settings().wallpaper {
            self.mesh(&colors, seed);
        }
        self.frame = Frame::of(window, self.show_bar);
        let taken = self.frame.taken();
        let width = f32::from(window.viewport_size().width) - 234.0 - taken.0;
        let area = (width, f32::from(window.viewport_size().height) - 28.0 - taken.1);
        let page = match self.state.page {
            Page::Section(Section::Home) => screens::home::render(self, &t, width, cx).into_any_element(),
            Page::Section(Section::Courses) => screens::courses::render(self, &t, cx).into_any_element(),
            Page::Section(Section::Tasks) => screens::tasks::render(self, &t, width, cx).into_any_element(),
            Page::Section(Section::Grades) => screens::grades::render(self, &t, width, cx).into_any_element(),
            Page::Section(Section::Messages) => screens::messages::render(self, &t, area, cx).into_any_element(),
            Page::Section(Section::News) => screens::news::render(self, &t, area, cx).into_any_element(),
            Page::Section(Section::Absences) => screens::absences::render(self, &t, width).into_any_element(),
            Page::Section(Section::Cards) => screens::cards::render(self, &t, width, cx).into_any_element(),
            Page::Section(Section::Menu) => screens::menu::render(self, &t, cx).into_any_element(),
            Page::Settings => screens::settings::render(self, &t, cx).into_any_element(),
        };
        let account = self.state.account().id.clone();
        let detail = self.state.detail.clone();
        let content: Vec<AnyElement> = match connection_screen {
            Some(screen) => vec![screen],
            None => vec![
                self.sidebar(&t, cx).into_any_element(),
                // L'identifiant change avec le compte et la page : les animations d'entrée se rejouent
                div()
                    .id(SharedString::from(format!("page-{account}-{:?}", self.state.page)))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .pt(px(14.0))
                    .pr(px(14.0))
                    .pb(px(14.0))
                    .when_some(self.state.error.clone(), |el, e| el.child(banner("alert-triangle", &e, &t)))
                    .children(self.trouble(&t, cx))
                    .child(page)
                    .into_any_element(),
            ],
        };
        let root = div()
            .id("papillon")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.go(Page::Settings, cx)))
            .relative()
            .flex()
            .text_size(px(15.0))
            .line_height(px(21.0))
            .children(content)
            .when_some(self.notice.clone(), |el, notice| {
                el.child(
                    card(&t, 25.0)
                        .absolute()
                        .bottom(px(20.0))
                        .right(px(20.0))
                        .w(px(440.0))
                        .p(px(14.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .shadow_xl()
                        .child(div().flex_1().min_w_0().child(notice))
                        .child(pill("fermer-avis", None, "Compris", false, &t).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.notice = None;
                                cx.notify();
                            },
                        ))),
                )
            })
            .when_some(detail, |el, detail| {
                el.children(match detail {
                    Detail::Course(id) => screens::courses::detail(self, &id, &t, cx),
                    Detail::Task(id) => screens::tasks::detail(self, &id, &t, cx),
                    Detail::Grade(id) => screens::grades::detail(self, &id, &t, cx),
                })
            });
        self.framed(root, &t, window, cx)
    }
}

fn banner(name: &'static str, message: &str, t: &Theme) -> Div {
    card(t, 20.0)
        .p(px(14.0))
        .mb(px(14.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(icon(name, 24.0, t.accent_text))
        .child(div().flex_1().min_w_0().child(message.to_owned()))
}
