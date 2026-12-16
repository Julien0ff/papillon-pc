//! Comptes réels : mise à jour en arrière-plan, ajout et retrait de services.

use crate::shell::Shell;
use gpui::{AppContext, Context, SharedString};
use papillon_core::account::{Account, ServiceKind, ServiceLink};
use papillon_services::{
    Auth, Challenge, Client, PronoteError, demo,
    ent::{Closer, EntWindow, Outcome, Request, Service},
    sync::{Cached, Connected, Person, Problem, Sync, new_id},
};
use std::{path::PathBuf, sync::Arc};

/// Au-delà, les données sont relues toutes seules.
const FRESH_MINUTES: i64 = 30;
pub const ACCOUNTS: &str = "accounts";

pub fn cache_key(service: &str) -> String {
    format!("cache/{service}")
}

pub enum Step {
    Choose,
    /// La fenêtre de l'ENT est ouverte. La détruire la ferme.
    Window(#[allow(dead_code)] Option<Closer>),
    Working(&'static str),
    /// Pronote demande un code PIN.
    Pin {
        check: Option<Box<Challenge>>,
        wrong: bool,
    },
}

/// Ajout d'un service, ou reconnexion.
pub struct Connection {
    pub kind: ServiceKind,
    /// Compte concerné. `None` : un nouveau compte sera créé.
    pub account: Option<String>,
    pub step: Step,
    pub error: Option<SharedString>,
    pub keep: bool,
    /// Identifiant provisoire : l'ancienne connexion reste intacte tant que la nouvelle n'est pas vérifiée.
    service: String,
    /// Compte auquel appartient le dossier de session de l'ENT.
    folder: String,
    portal: String,
}

/// Retrait en attente de confirmation.
#[derive(Clone, Debug, PartialEq)]
pub enum Removal {
    Account(String),
    Service(String),
}

/// Adresse saisie, complétée de `https://`. `None` si elle ne peut pas convenir.
pub fn clean_address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let full = match typed.split_once("://") {
        Some(("https", _)) => typed.to_owned(),
        Some(("http", rest)) => format!("https://{rest}"),
        Some(_) => return None,
        None => format!("https://{typed}"),
    };
    let host = full["https://".len()..].split(['/', '?', '#']).next()?;
    (host.contains('.') && !host.contains(['@', ' '])).then_some(full)
}

impl Connection {
    pub fn new(kind: ServiceKind, account: Option<String>) -> Self {
        Self {
            kind,
            folder: account.clone().unwrap_or_else(new_id),
            account,
            step: Step::Choose,
            error: None,
            keep: false,
            service: new_id(),
            portal: String::new(),
        }
    }

    pub fn id(&self) -> &str {
        &self.service
    }
}

impl Shell {
    // Mise à jour

    /// Met à jour le compte affiché. `force` : l'utilisateur l'a demandé.
    pub fn refresh(&mut self, force: bool, cx: &mut Context<Self>) {
        for link in self.state.account().services.clone() {
            if matches!(link.kind, ServiceKind::Pronote | ServiceKind::Alise) {
                self.refresh_service(link, force, cx);
            }
        }
    }

    fn refresh_service(&mut self, link: ServiceLink, force: bool, cx: &mut Context<Self>) {
        let Some(sync) = self.sync.clone() else { return };
        let now = chrono::Local::now().naive_local();
        let cached = self.state.caches.get(&link.id).cloned().unwrap_or_default();
        let changes = self.state.pending(&link.id);
        let fresh = cached.updated_at.is_some_and(|t| (0..FRESH_MINUTES).contains(&(now - t).num_minutes()));
        // Un envoi déjà tenté n'est pas répété en boucle : il repartira avec la prochaine mise à jour
        let sent = changes.is_empty() || self.pushed.get(&link.id) == Some(&changes);
        let idle = !force && (fresh && sent || !cached.gate.allows(now));
        if idle || !self.syncing.insert(link.id.clone()) {
            return;
        }
        self.pushed.insert(link.id.clone(), changes.clone());
        cx.notify();
        let service = link.clone();
        let task = cx.background_spawn(async move { sync.refresh(&service, &cached, &changes, now, force) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.syncing.remove(&link.id);
                match result {
                    Some(cached) => this.receive(&link.id, cached, cx),
                    None if force => {
                        let gate = this.state.caches.get(&link.id).map(|c| c.gate.clone()).unwrap_or_default();
                        if let Some(time) = gate.wait_until() {
                            let time = time.format("%H:%M");
                            this.notice =
                                Some(format!("{} demande d'attendre jusqu'à {time}.", link.kind.label()).into());
                        }
                    }
                    None => {}
                }
                this.warn_keychain();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Coche ou décoche un devoir, et l'envoie tout de suite à Pronote.
    pub fn toggle_homework(&mut self, id: &str, cx: &mut Context<Self>) {
        self.change(cx, |s| s.toggle_homework(id));
        let done = self.state.data.homework.iter().any(|h| h.id == id && self.state.is_done(h));
        if done {
            self.burst = (id.to_owned(), self.burst.1 + 1);
        }
        self.just_checked.insert(id.to_owned());
        if let Some(link) = self.state.service(ServiceKind::Pronote) {
            self.push(link.id.clone(), cx);
        }
    }

    /// Envoie les devoirs cochés ou décochés. Ceux changés pendant l'envoi partent juste après.
    fn push(&mut self, service: String, cx: &mut Context<Self>) {
        let changes = self.state.pending(&service);
        if self.sync.is_none() || changes.is_empty() || !self.pushing.insert(service.clone()) {
            return;
        }
        self.pushed.insert(service.clone(), changes.clone());
        let (id, sent, today) = (service.clone(), changes.clone(), self.state.today());
        let action = move |client: &mut Client| client.set_done(&id, &changes, today);
        self.act(&service.clone(), cx, action, move |this, result, cx| {
            this.pushing.remove(&service);
            match result {
                Ok(kept) => {
                    let mut agreed = true;
                    this.change(cx, |s| agreed = s.confirm_homework(&service, &sent, &kept));
                    this.save_cache(&service);
                    if !agreed {
                        let text = "Pronote n'a pas gardé ton devoir terminé. Il reste coché dans Papillon.";
                        this.notice = Some(text.into());
                    }
                    if this.state.pending(&service) != this.pushed[&service] {
                        this.push(service, cx);
                    }
                }
                Err(problem) => {
                    let text = format!("Ton devoir n'est pas encore à jour dans Pronote. {problem}");
                    this.notice = Some(text.into());
                }
            }
        });
    }

    /// Fait une action dans Pronote sans bloquer l'interface, puis appelle `done`.
    pub(crate) fn act<T: Send + 'static>(
        &mut self,
        service: &str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Client) -> Result<T, PronoteError> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, Problem>, &mut Context<Self>) + 'static,
    ) {
        let Some(sync) = self.sync.clone() else { return };
        let gate = self.state.caches.get(service).map(|c| c.gate.clone()).unwrap_or_default();
        let (service, now) = (service.to_owned(), chrono::Local::now().naive_local());
        let id = service.clone();
        let task = cx.background_spawn(async move { sync.act(&id, &gate, now, action) });
        cx.spawn(async move |this, cx| {
            let acted = task.await;
            this.update(cx, |this, cx| {
                if let (Some(gate), Some(cached)) = (acted.gate, this.state.caches.get_mut(&service)) {
                    cached.gate = gate;
                    this.save_cache(&service);
                }
                done(this, acted.result, cx);
                this.warn_keychain();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn save_cache(&mut self, service: &str) {
        let (Some(store), Some(cached)) = (&self.store, self.state.caches.get(service)) else { return };
        if let Err(error) = store.save(&cache_key(service), cached) {
            self.notice = Some(format!("Données non enregistrées. {error}").into());
        }
    }

    /// Range et enregistre les données reçues, sauf si le service a été retiré entre-temps.
    fn receive(&mut self, service: &str, cached: Cached, cx: &mut Context<Self>) {
        if !self.state.accounts.iter().any(|a| a.services.iter().any(|s| s.id == service)) {
            return;
        }
        self.change(cx, |s| s.apply(service, cached));
        self.save_cache(service);
        self.load_article(cx);
    }

    fn warn_keychain(&mut self) {
        if self.sync.as_ref().is_some_and(|s| s.take_keychain_failure()) {
            self.notice = Some(papillon_store::SecretError.to_string().into());
        }
    }

    pub fn syncing(&self) -> bool {
        self.state.account().services.iter().any(|s| self.syncing.contains(&s.id))
    }

    fn save_accounts(&mut self) {
        let saved = self.store.as_ref().map(|s| s.save(ACCOUNTS, &self.state.accounts));
        if let Some(Err(error)) = saved {
            self.notice = Some(format!("Comptes non enregistrés. {error}").into());
        }
    }

    // Connexion

    /// Ouvre l'écran d'ajout d'un service, avec l'adresse utilisée la dernière fois.
    pub fn connect(&mut self, kind: ServiceKind, account: Option<String>, cx: &mut Context<Self>) {
        let mut connection = Connection::new(kind, account);
        let settings = connection.account.as_ref().map(|id| self.state.settings.account(id)).unwrap_or_default();
        connection.keep = settings.keep_ent;
        self.address.update(cx, |f, cx| f.set_text(settings.portal.as_deref().unwrap_or_default(), cx));
        self.accounts_open = false;
        self.connection = Some(connection);
        cx.notify();
    }

    /// Retour en arrière. Sans aucun compte, l'accueil reste affiché.
    pub fn cancel_connection(&mut self, cx: &mut Context<Self>) {
        let first = self.state.accounts.is_empty().then(|| Connection::new(ServiceKind::Pronote, None));
        if let Some(old) = std::mem::replace(&mut self.connection, first)
            && let Some(sync) = self.sync.clone()
        {
            self.forget_folder(&old);
            cx.background_spawn(async move { sync.forget(&old.service).ok() }).detach();
        }
        cx.notify();
    }

    /// Une connexion abandonnée ne laisse pas de session d'ENT derrière elle.
    fn forget_folder(&self, connection: &Connection) {
        if connection.account.is_none()
            && let Some(folder) = self.ent_folder(&connection.folder)
        {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    pub fn use_demo(&mut self, cx: &mut Context<Self>) {
        self.connection = None;
        self.change(cx, |s| demo::accounts().into_iter().rev().for_each(|a| s.add_account(a)));
        self.save_accounts();
    }

    fn ent_folder(&self, account: &str) -> Option<PathBuf> {
        self.folder.as_ref().map(|f| f.join("ent").join(account))
    }

    fn connection_failed(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.connection {
            c.step = Step::Choose;
            c.error = Some(message.into());
        }
        cx.notify();
    }

    /// Ouvre la fenêtre de l'ENT à cette adresse.
    pub fn open_ent(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some(start) = clean_address(address) else {
            return self
                .connection_failed("Cette adresse n'est pas valable. Elle ressemble à https://ent.exemple.fr", cx);
        };
        let keep_session = |c: &Connection| c.keep.then(|| self.ent_folder(&c.folder)).flatten();
        let Some((keep_session, kind)) = self.connection.as_ref().map(|c| (keep_session(c), c.kind)) else { return };
        let uuid = new_id();
        let service = match kind {
            ServiceKind::Alise => Service::Alise,
            _ => Service::Pronote { device_uuid: uuid.clone() },
        };
        let request = Request { service, start: start.clone(), keep_session };
        let opened = std::env::current_exe().and_then(|program| EntWindow::open(&program, &request));
        let (window, closer) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                return self.connection_failed(format!("La fenêtre de connexion n'a pas pu s'ouvrir. {error}"), cx);
            }
        };
        let Some(c) = &mut self.connection else { return };
        c.portal = start;
        c.step = Step::Window(Some(closer));
        c.error = None;
        let id = c.service.clone();
        // Un fil à part : la fenêtre peut rester ouverte plusieurs minutes
        let (send, receive) = async_channel::bounded(1);
        std::thread::spawn(move || send.send_blocking(window.wait()));
        cx.spawn(async move |this, cx| {
            let outcome = receive.recv().await.unwrap_or(Outcome::Cancelled);
            this.update(cx, |this, cx| this.window_closed(&id, uuid, outcome, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn is_current(&self, service: &str) -> bool {
        self.connection.as_ref().is_some_and(|c| c.service == service)
    }

    /// Suite de la connexion, quand la fenêtre a rendu son résultat.
    pub fn window_closed(&mut self, id: &str, uuid: String, outcome: Outcome, cx: &mut Context<Self>) {
        if !self.is_current(id) {
            return;
        }
        match outcome {
            Outcome::Cancelled => {
                if let Some(c) = &mut self.connection {
                    c.step = Step::Choose;
                }
                cx.notify();
            }
            Outcome::Failed(message) => self.connection_failed(message, cx),
            Outcome::Pronote { url, username, token } => {
                let auth = Auth { url, username, token, device_uuid: uuid, navigator_id: None };
                self.work("Pronote vérifie cet appareil…", cx, move |sync, id| {
                    sync.connect_pronote(&id, &auth).and_then(|c| settle(&sync, &id, c))
                });
            }
            Outcome::Alise { host, session } => {
                let now = chrono::Local::now().naive_local();
                self.work("Lecture du solde…", cx, move |sync, id| {
                    sync.connect_alise(&id, host, session, now).map(|c| Settled::Canteen(Box::new(c)))
                });
            }
        }
    }

    fn work(
        &mut self,
        label: &'static str,
        cx: &mut Context<Self>,
        job: impl FnOnce(Arc<Sync>, String) -> Result<Settled, Problem> + Send + 'static,
    ) {
        let (Some(sync), Some(c)) = (self.sync.clone(), &mut self.connection) else { return };
        c.step = Step::Working(label);
        c.error = None;
        let id = c.service.clone();
        let service = id.clone();
        let task = cx.background_spawn(async move { job(sync, service) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| this.settled(&id, result, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn settled(&mut self, id: &str, result: Result<Settled, Problem>, cx: &mut Context<Self>) {
        if !self.is_current(id) {
            // Abandonné pendant la vérification : rien ne doit rester
            if let Some(sync) = &self.sync {
                let _ = sync.forget(id);
            }
            return;
        }
        match result {
            Err(problem) => self.connection_failed(problem.message, cx),
            Ok(Settled::Pin { check, wrong }) => {
                self.pin.update(cx, |f, cx| f.set_text("", cx));
                if let Some(c) = &mut self.connection {
                    c.step = Step::Pin { check: Some(check), wrong };
                }
                cx.notify();
            }
            Ok(Settled::Student(person)) => self.student_connected(person, cx),
            Ok(Settled::Canteen(cached)) => self.canteen_connected(*cached, cx),
        }
        self.warn_keychain();
    }

    pub fn send_pin(&mut self, cx: &mut Context<Self>) {
        let pin = self.pin.read(cx).text().to_owned();
        let Some(Connection { step: Step::Pin { check, .. }, .. }) = &mut self.connection else { return };
        if pin.is_empty() {
            return;
        }
        let Some(check) = check.take() else { return };
        self.work("Pronote vérifie ton code…", cx, move |sync, id| answer(&sync, &id, *check, Some(&pin)));
    }

    fn student_connected(&mut self, person: Person, cx: &mut Context<Self>) {
        let same = |a: &Account| {
            (&a.first_name, &a.last_name, &a.school) == (&person.first_name, &person.last_name, &person.school)
        };
        let Some(connection) = self.connection.take() else { return };
        let target = match &connection.account {
            Some(id) => self.state.accounts.iter().find(|a| a.id == *id),
            None => self.state.accounts.iter().find(|a| same(a)),
        };
        if let Some(account) = target
            && connection.account.is_some()
            && !same(account)
        {
            let message = format!(
                "C'est le compte de {}, pas celui de {}. Ajoute-le plutôt comme un nouveau compte.",
                person.first_name, account.first_name
            );
            if let Some(sync) = &self.sync {
                let _ = sync.forget(&connection.service);
            }
            self.connection = Some(connection);
            return self.connection_failed(message, cx);
        }
        let account = target.map_or_else(
            || Account {
                id: connection.folder.clone(),
                first_name: person.first_name.clone(),
                last_name: person.last_name.clone(),
                class_name: String::new(),
                school: person.school.clone(),
                services: Vec::new(),
            },
            Clone::clone,
        );
        // Garder l'identifiant du service garde aussi les couleurs et les tâches cochées
        let known = account.services.iter().find(|s| s.kind == ServiceKind::Pronote).map(|s| s.id.clone());
        let service = known.unwrap_or_else(|| connection.service.clone());
        if let Some(sync) = &self.sync {
            sync.adopt(&connection.service, &service);
        }
        if let Some(cached) = self.state.caches.get_mut(&service) {
            cached.gate = Default::default();
            cached.updated_at = None;
        }
        let id = account.id.clone();
        if self.state.accounts.iter().all(|a| a.id != id) {
            self.change(cx, |s| s.add_account(account));
        } else {
            self.change(cx, |s| s.switch_account(&id));
        }
        self.account_changed(cx);
        self.remember(&id, &connection, cx);
        self.change(cx, |s| {
            if let Some(a) = s.accounts.iter_mut().find(|a| a.id == id) {
                a.class_name = person.class_name;
            }
            s.link(&id, ServiceLink { id: service, kind: ServiceKind::Pronote });
        });
        self.save_accounts();
        self.refresh(true, cx);
    }

    fn canteen_connected(&mut self, cached: Cached, cx: &mut Context<Self>) {
        let Some(connection) = self.connection.take() else { return };
        let Some(id) = connection.account.clone() else { return };
        let known = self.state.accounts.iter().find(|a| a.id == id);
        let known = known.and_then(|a| a.services.iter().find(|s| s.kind == ServiceKind::Alise)).map(|s| s.id.clone());
        let service = known.unwrap_or_else(|| connection.service.clone());
        if let Some(sync) = &self.sync {
            sync.adopt(&connection.service, &service);
        }
        self.remember(&id, &connection, cx);
        self.change(cx, |s| s.link(&id, ServiceLink { id: service.clone(), kind: ServiceKind::Alise }));
        self.save_accounts();
        self.receive(&service, cached, cx);
    }

    /// Retient l'adresse et le choix « rester connecté ».
    fn remember(&mut self, account: &str, connection: &Connection, cx: &mut Context<Self>) {
        if let Some(folder) = self.ent_folder(account) {
            if !connection.keep {
                let _ = std::fs::remove_dir_all(&folder);
            } else if account != connection.folder
                && let Some(new) = self.ent_folder(&connection.folder)
            {
                let _ = std::fs::remove_dir_all(&folder);
                let _ = std::fs::rename(new, &folder);
            }
        }
        let (portal, keep) = (connection.portal.clone(), connection.keep);
        self.change(cx, |s| {
            let settings = s.settings.account_mut(account);
            settings.portal = (!portal.is_empty()).then_some(portal);
            settings.keep_ent = keep;
        });
    }

    // Retrait

    /// Premier clic : demande confirmation. Deuxième : retire.
    pub fn remove(&mut self, removal: Removal, cx: &mut Context<Self>) {
        if self.removal.as_ref() != Some(&removal) {
            self.removal = Some(removal);
            return cx.notify();
        }
        self.removal = None;
        let services = match removal {
            Removal::Service(id) => {
                self.change(cx, |s| s.unlink(&id));
                vec![id]
            }
            Removal::Account(id) => {
                if let Some(folder) = self.ent_folder(&id) {
                    let _ = std::fs::remove_dir_all(folder);
                }
                if let Some(photo) = self.state.settings.account(&id).photo {
                    let _ = std::fs::remove_file(photo);
                }
                if self.state.account().id == id {
                    self.close_panels(cx);
                }
                let mut services = Vec::new();
                self.change(cx, |s| services = s.remove_account(&id));
                self.account_changed(cx);
                services
            }
        };
        for service in &services {
            if let Some(Err(error)) = self.store.as_ref().map(|s| s.delete(&cache_key(service))) {
                self.notice = Some(format!("Données non effacées. {error}").into());
            }
        }
        self.save_accounts();
        self.save_canteen();
        if self.state.accounts.is_empty() {
            self.connect(ServiceKind::Pronote, None, cx);
        }
        let Some(sync) = self.sync.clone() else { return };
        let task = cx.background_spawn(async move { services.iter().all(|s| sync.forget(s).is_ok()) });
        cx.spawn(async move |this, cx| {
            if !task.await {
                this.update(cx, |this, cx| {
                    let text = "Le trousseau de ton système n'a pas pu oublier ce compte. Cherche « papillon-pc » dedans pour l'effacer.";
                    this.notice = Some(text.into());
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}

enum Settled {
    Pin { check: Box<Challenge>, wrong: bool },
    Student(Person),
    Canteen(Box<Cached>),
}

const DEVICE: &str = "Papillon PC";

fn settle(sync: &Sync, id: &str, connected: Connected) -> Result<Settled, Problem> {
    match connected {
        Connected::Ready => sync.person(id).map(Settled::Student),
        // Sans code PIN, nommer l'appareil suffit
        Connected::Check(check) if !check.needs_pin => answer(sync, id, *check, None),
        Connected::Check(check) => Ok(Settled::Pin { check, wrong: false }),
    }
}

fn answer(sync: &Sync, id: &str, check: Challenge, pin: Option<&str>) -> Result<Settled, Problem> {
    match sync.answer(id, check, pin, DEVICE)? {
        Ok(Connected::Ready) => sync.person(id).map(Settled::Student),
        Ok(Connected::Check(check)) => Ok(Settled::Pin { check, wrong: false }),
        Err(check) => Ok(Settled::Pin { check, wrong: true }),
    }
}
