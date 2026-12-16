//! État de l'appli, indépendant de l'interface.

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, TimeDelta};
use papillon_core::{
    account::{Account, ServiceKind, ServiceLink},
    canteen::{self, Canteen},
    color::Rgb,
    day::{DAY_END, DAY_START, DayState, day_state},
    model::{Course, Entry, File, Homework, Origin, SchoolData, Section, Subject, hour_of, stable_id},
    settings::{AccountSettings, Settings},
};
use papillon_services::{load_account, sync::Cached};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Section(Section),
    Settings,
}

/// « Voir ma journée » : heures affichées par seconde.
const PLAY_SPEED: f32 = 0.75;

/// Panneau ouvert par-dessus la page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    Course(String),
    Task(String),
    Grade(String),
}

pub struct AppState {
    pub settings: Settings,
    pub accounts: Vec<Account>,
    pub data: SchoolData,
    pub error: Option<String>,
    pub page: Page,
    /// Jour montré par l'Accueil, et lundi de la semaine affichée.
    pub day: NaiveDate,
    pub week: NaiveDate,
    /// Lundi de la semaine montrée par la page Tâches.
    pub tasks_week: NaiveDate,
    pub detail: Option<Detail>,
    /// Conversations de démonstration mises à la corbeille.
    trashed: HashSet<String>,
    /// Devoirs postés plusieurs fois : l'identifiant de chacun, et celui du premier exemplaire.
    twins: HashMap<String, String>,
    /// Dernières données connues de chaque vrai service.
    pub caches: HashMap<String, Cached>,
    /// Menus de cantine lus sur des images.
    pub canteen: Canteen,
    /// Compte vide, tant qu'aucun n'est ajouté.
    nobody: Account,
    current: usize,
    available: Vec<Section>,
    now: NaiveDateTime,
    hour: f32,
    live: bool,
    playing: bool,
}

fn monday_of(d: NaiveDate) -> NaiveDate {
    d - Days::new(d.weekday().num_days_from_monday() as u64)
}

/// Aujourd'hui, ou lundi prochain pendant le week-end.
fn school_day(today: NaiveDate) -> NaiveDate {
    if today.weekday().num_days_from_monday() < 5 { today } else { monday_of(today) + Days::new(7) }
}

impl AppState {
    pub fn new(
        settings: Settings,
        accounts: Vec<Account>,
        caches: HashMap<String, Cached>,
        now: NaiveDateTime,
    ) -> Self {
        let current = accounts.iter().position(|a| a.id == settings.active_account).unwrap_or(0);
        let mut state = Self {
            settings,
            accounts,
            data: SchoolData::default(),
            error: None,
            page: Page::Section(Section::Home),
            day: now.date(),
            week: now.date(),
            tasks_week: now.date(),
            detail: None,
            trashed: HashSet::new(),
            twins: HashMap::new(),
            caches,
            canteen: Canteen::default(),
            nobody: Account {
                id: String::new(),
                first_name: String::new(),
                last_name: String::new(),
                class_name: String::new(),
                school: String::new(),
                services: Vec::new(),
            },
            current,
            available: Vec::new(),
            now,
            hour: 0.0,
            live: true,
            playing: false,
        };
        state.reload();
        state
    }

    fn reload(&mut self) {
        self.reload_data();
        self.back_to_now();
    }

    /// Relit les données sans changer le jour affiché.
    fn reload_data(&mut self) {
        match load_account(self.account(), self.today(), |id| self.caches.get(id)) {
            Ok((mut data, mut available)) => {
                data.homework.extend(self.account_settings().tasks);
                // Les tâches à soi restent possibles même si l'établissement n'a pas ouvert la rubrique
                if !available.contains(&Section::Tasks) {
                    available.push(Section::Tasks);
                    available.sort();
                }
                if let Some(messages) = data.entries.get_mut(&Section::Messages) {
                    messages.retain(|m| !self.trashed.contains(&m.id));
                }
                if self.account_settings().menu_page.is_some() && !available.contains(&Section::Menu) {
                    available.push(Section::Menu);
                    available.sort();
                }
                self.twins = twins(&data.homework);
                let read = self.account_settings().read;
                let news = data.entries.get_mut(&Section::News).into_iter().flatten();
                news.filter(|e| read.contains(&e.id)).for_each(|e| e.unread = 0);
                self.data = data;
                self.available = available;
                self.error = None;
            }
            Err(error) => {
                self.data = SchoolData::default();
                self.available = vec![Section::Home];
                self.error = Some(error.to_string());
            }
        }
        if let Page::Section(section) = self.page
            && !self.available.contains(&section)
        {
            self.page = Page::Section(Section::Home);
        }
    }

    pub fn account(&self) -> &Account {
        self.accounts.get(self.current).unwrap_or(&self.nobody)
    }

    pub fn account_settings(&self) -> AccountSettings {
        self.settings.account(&self.account().id)
    }

    pub fn account_settings_mut(&mut self) -> &mut AccountSettings {
        let id = self.account().id.clone();
        self.settings.account_mut(&id)
    }

    pub fn switch_account(&mut self, id: &str) {
        let Some(index) = self.accounts.iter().position(|a| a.id == id) else { return };
        self.current = index;
        self.settings.active_account = id.to_owned();
        self.page = Page::Section(Section::Home);
        self.detail = None;
        self.reload();
    }

    // Comptes et services

    /// Ajoute un compte et l'affiche.
    pub fn add_account(&mut self, account: Account) {
        let id = account.id.clone();
        self.accounts.push(account);
        self.switch_account(&id);
    }

    /// Retire un compte et rend les services à oublier.
    pub fn remove_account(&mut self, id: &str) -> Vec<String> {
        let Some(index) = self.accounts.iter().position(|a| a.id == id) else { return Vec::new() };
        let removed = self.accounts.remove(index);
        self.settings.accounts.remove(id);
        let services: Vec<String> = removed.services.into_iter().map(|s| s.id).collect();
        services.iter().for_each(|s| _ = self.caches.remove(s));
        // Retirer un autre compte ne change rien à celui qu'on regarde
        if index != self.current {
            self.current -= usize::from(index < self.current);
            return services;
        }
        self.current = 0;
        self.settings.active_account = self.account().id.clone();
        self.page = Page::Section(Section::Home);
        self.detail = None;
        self.reload();
        services
    }

    /// Lie un service à un compte. Un compte n'a qu'un service de chaque sorte.
    pub fn link(&mut self, account: &str, link: ServiceLink) {
        if let Some(account) = self.accounts.iter_mut().find(|a| a.id == account) {
            account.services.retain(|s| s.kind != link.kind);
            account.services.push(link);
        }
        self.reload_data();
    }

    pub fn unlink(&mut self, service: &str) {
        self.accounts.iter_mut().for_each(|a| a.services.retain(|s| s.id != service));
        self.caches.remove(service);
        self.reload_data();
    }

    pub fn service(&self, kind: ServiceKind) -> Option<&ServiceLink> {
        self.account().services.iter().find(|s| s.kind == kind)
    }

    /// Compte de démonstration : rien à relier ni à mettre à jour.
    pub fn is_demo(&self) -> bool {
        self.service(ServiceKind::Demo).is_some()
    }

    /// Range les données fraîches d'un service.
    pub fn apply(&mut self, service: &str, cached: Cached) {
        if !cached.gate.refused && cached.gate.message.is_none() && !cached.failed.contains(&Section::Tasks) {
            let owner = self.accounts.iter().find(|a| a.services.iter().any(|s| s.id == service)).map(|a| a.id.clone());
            if let Some(settings) = owner.and_then(|id| self.settings.accounts.get_mut(&id)) {
                let prefix = format!("{service}/");
                // Le service sait désormais ce qu'on a coché ici, ou le devoir a disparu
                settings.done.retain(|id, done| {
                    let known = cached.data.homework.iter().find(|h| h.id == *id);
                    !id.starts_with(&prefix) || known.is_some_and(|h| h.done != *done)
                });
            }
        }
        self.caches.insert(service.to_owned(), cached);
        if self.account().services.iter().any(|s| s.id == service) {
            self.reload_data();
        }
    }

    /// Devoirs cochés ou décochés ici, que le service ne sait pas encore.
    pub fn pending(&self, service: &str) -> Vec<(String, bool)> {
        let Some(cached) = self.caches.get(service) else { return Vec::new() };
        let done = self.settings.accounts.values().flat_map(|a| &a.done);
        done.filter(|(id, done)| cached.data.homework.iter().any(|h| h.id == **id && h.done != **done))
            .map(|(id, done)| (id.clone(), *done))
            .collect()
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.playing = false;
        self.detail = None;
    }

    /// Rubriques proposées par les services du compte, masquées ou non.
    pub fn available_sections(&self) -> &[Section] {
        &self.available
    }

    pub fn visible_sections(&self) -> Vec<Section> {
        let hidden = self.account_settings().hidden;
        self.available.iter().copied().filter(|s| *s == Section::Home || !hidden.contains(s)).collect()
    }

    pub fn toggle_section(&mut self, section: Section) {
        if section == Section::Home {
            return;
        }
        let hidden = &mut self.account_settings_mut().hidden;
        if !hidden.remove(&section) {
            hidden.insert(section);
            if self.page == Page::Section(section) {
                self.go(Page::Section(Section::Home));
            }
        }
    }

    // Temps

    pub fn today(&self) -> NaiveDate {
        self.now.date()
    }

    pub fn hour(&self) -> f32 {
        self.hour
    }

    /// Le papillon suit-il l'heure réelle ?
    pub fn live(&self) -> bool {
        self.live
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn set_now(&mut self, now: NaiveDateTime) {
        let new_day = now.date() != self.now.date();
        self.now = now;
        if new_day {
            self.reload();
        } else if self.live {
            self.hour = hour_of(now);
        }
    }

    pub fn back_to_now(&mut self) {
        let day = school_day(self.today());
        self.week = monday_of(day);
        self.tasks_week = self.week;
        self.select_day(day);
    }

    pub fn select_day(&mut self, day: NaiveDate) {
        self.day = day;
        self.playing = false;
        self.live = day == self.today();
        self.hour = if self.live { hour_of(self.now) } else { self.bounds().0 };
    }

    pub fn set_hour(&mut self, hour: f32) {
        let (start, end) = self.bounds();
        self.hour = hour.clamp(start, end);
        self.live = false;
        self.playing = false;
    }

    pub fn toggle_play(&mut self) {
        let playing = !self.playing;
        let (start, end) = self.bounds();
        if playing && self.hour >= end - 0.1 {
            self.set_hour(start);
        } else {
            self.set_hour(self.hour);
        }
        self.playing = playing;
    }

    /// Avance la lecture de `dt` secondes.
    pub fn tick(&mut self, dt: f32) {
        if self.playing {
            let end = self.bounds().1;
            self.hour = (self.hour + dt * PLAY_SPEED).min(end);
            self.playing = self.hour < end;
        }
    }

    pub fn shift_week(&mut self, weeks: i64) {
        self.week += TimeDelta::weeks(weeks);
        self.detail = None;
    }

    pub fn shift_tasks_week(&mut self, weeks: i64) {
        self.tasks_week += TimeDelta::weeks(weeks);
        self.detail = None;
    }

    pub fn week_days(&self) -> [NaiveDate; 5] {
        std::array::from_fn(|i| self.week + Days::new(i as u64))
    }

    /// Heures affichées par l'Accueil : celles des cours du jour, sur au moins cinq heures.
    pub fn bounds(&self) -> (f32, f32) {
        const SHORTEST: f32 = 5.0;
        let courses = self.courses_on(self.day);
        let (Some(first), Some(last)) = (
            courses.iter().map(|c| c.start_hour()).reduce(f32::min),
            courses.iter().map(|c| c.end_hour()).reduce(f32::max),
        ) else {
            return (DAY_START, DAY_END);
        };
        // Une matinée seule ne doit pas laisser la moitié de l'image vide
        let start = first.floor().min(24.0 - SHORTEST);
        (start, last.ceil().max(start + SHORTEST))
    }

    pub fn position(&self, hour: f32) -> f32 {
        let (start, end) = self.bounds();
        ((hour - start) / (end - start)).clamp(0.0, 1.0)
    }

    // Données

    pub fn courses_on(&self, day: NaiveDate) -> Vec<&Course> {
        let mut courses: Vec<&Course> = self.data.courses.iter().filter(|c| c.start.date() == day).collect();
        courses.sort_by_key(|c| c.start);
        courses
    }

    pub fn day_state(&self) -> DayState<'_> {
        day_state(&self.courses_on(self.day), self.hour)
    }

    /// Matière avec les choix de l'utilisateur appliqués.
    pub fn subject(&self, id: &str) -> Subject {
        let mut subject = self.data.subjects.iter().find(|s| s.id == id).cloned().unwrap_or_else(|| Subject {
            id: id.to_owned(),
            name: "Matière inconnue".into(),
            emoji: "📘".into(),
            color: Rgb(0x6D6D6D),
        });
        let account = self.settings.accounts.get(&self.account().id);
        if let Some(style) = account.and_then(|a| a.subjects.get(id)) {
            subject.name = style.name.clone().unwrap_or(subject.name);
            subject.emoji = style.emoji.clone().unwrap_or(subject.emoji);
            subject.color = style.color.unwrap_or(subject.color);
        }
        subject
    }

    fn marked(&self, homework: &Homework) -> bool {
        let account = self.settings.accounts.get(&self.account().id);
        account.and_then(|a| a.done.get(&homework.id)).copied().unwrap_or(homework.done)
    }

    /// Fait, dans tous ses exemplaires.
    pub fn is_done(&self, homework: &Homework) -> bool {
        self.copies(homework).iter().all(|h| self.marked(h))
    }

    /// Coche ou décoche un devoir, avec les doublons que le professeur en a postés.
    pub fn toggle_homework(&mut self, id: &str) {
        let Some(homework) = self.data.homework.iter().find(|h| h.id == id) else { return };
        let done = !self.is_done(homework);
        let changed = self.copies(homework).into_iter().filter(|h| self.marked(h) != done);
        let changed: Vec<String> = changed.map(|h| h.id.clone()).collect();
        self.account_settings_mut().done.extend(changed.into_iter().map(|id| (id, done)));
    }

    /// Devoirs, chacun une seule fois.
    pub fn tasks(&self) -> impl Iterator<Item = &Homework> {
        self.data.homework.iter().filter(|h| !self.twins.contains_key(&h.id))
    }

    /// Tous les exemplaires d'un devoir, lui compris.
    pub fn copies<'a>(&'a self, homework: &'a Homework) -> Vec<&'a Homework> {
        let first = self.twins.get(&homework.id).unwrap_or(&homework.id);
        let all = self.data.homework.iter();
        let found: Vec<_> = all.filter(|h| h.id == *first || self.twins.get(&h.id) == Some(first)).collect();
        if found.is_empty() { vec![homework] } else { found }
    }

    /// Pièces jointes d'un devoir et de ses doublons, avec l'endroit où les retrouver.
    pub fn files(&self, homework: &Homework) -> Vec<(Origin, usize, File)> {
        let mut found: Vec<(Origin, usize, File)> = Vec::new();
        for copy in self.copies(homework) {
            for (i, file) in copy.files.iter().enumerate() {
                if !found.iter().any(|(_, _, f)| f == file) {
                    found.push((Origin::Homework(copy.id.clone()), i, file.clone()));
                }
            }
        }
        found
    }

    /// Devoirs de la semaine choisie, jour par jour : aujourd'hui et la suite d'abord, puis les jours passés.
    pub fn tasks_by_day(&self) -> Vec<(NaiveDate, Vec<&Homework>)> {
        let mut days: Vec<(NaiveDate, Vec<&Homework>)> =
            (0..7).map(|i| (self.tasks_week + Days::new(i), Vec::new())).collect();
        for h in self.tasks() {
            if let Some((_, list)) = days.iter_mut().find(|(day, _)| *day == h.due) {
                list.push(h);
            }
        }
        days.retain(|(_, list)| !list.is_empty());
        days.sort_by_key(|(day, _)| (*day < self.today(), *day));
        days
    }

    /// Range le texte d'une actualité, demandé à son ouverture.
    pub fn set_article(&mut self, service: &str, id: &str, body: String, files: Vec<File>) {
        let news = self.caches.get_mut(service).and_then(|c| c.data.entries.get_mut(&Section::News));
        if let Some(entry) = news.into_iter().flatten().find(|e| e.id == id) {
            (entry.body, entry.files) = (body, files);
        }
        self.reload_data();
    }

    /// Jours du menu lus sur le site de l'établissement, à partir de cette semaine.
    pub fn canteen_days(&self) -> Vec<&canteen::Day> {
        let page = self.account_settings().menu_page;
        page.map(|page| self.canteen.days(&page, self.today())).unwrap_or_default()
    }

    /// Page du site où se trouve le menu. Vide : aucune.
    pub fn set_menu_page(&mut self, address: Option<String>) {
        self.account_settings_mut().menu_page = address;
        self.reload_data();
    }

    /// Retient ce que le service a vraiment gardé après un envoi. Faux si un des choix n'a pas été pris.
    pub fn confirm_homework(&mut self, service: &str, sent: &[(String, bool)], kept: &[(String, bool)]) -> bool {
        let Some(cached) = self.caches.get_mut(service) else { return true };
        for h in &mut cached.data.homework {
            if let Some((_, done)) = kept.iter().find(|(id, _)| *id == h.id) {
                h.done = *done;
            }
        }
        for settings in self.settings.accounts.values_mut() {
            settings.done.retain(|id, done| !kept.iter().any(|(k, d)| k == id && d == done));
        }
        self.reload_data();
        sent.iter().all(|(id, done)| kept.iter().all(|(k, d)| k != id || d == done))
    }

    /// Note qu'un message ou une actualité a été lu.
    pub fn mark_read(&mut self, section: Section, id: &str) {
        for data in self.caches.values_mut().map(|c| &mut c.data).chain([&mut self.data]) {
            let entries = data.entries.get_mut(&section).into_iter().flatten();
            entries.filter(|e| e.id == id).for_each(|e| e.unread = 0);
        }
        // Pronote n'est pas prévenu pour une actualité : il faut s'en souvenir ici
        if section == Section::News {
            self.account_settings_mut().read.insert(id.to_owned());
        }
    }

    /// Remplace les conversations d'un service.
    pub fn set_messages(&mut self, service: &str, messages: Vec<Entry>) {
        if let Some(cached) = self.caches.get_mut(service) {
            cached.data.entries.insert(Section::Messages, messages);
        }
        self.reload_data();
    }

    /// Ne montre plus une conversation du compte de démonstration.
    pub fn hide_message(&mut self, id: &str) {
        self.trashed.insert(id.to_owned());
        self.reload_data();
    }

    pub fn unread(&self, section: Section) -> usize {
        self.entries(section).iter().filter(|e| e.unread > 0).count()
    }

    pub fn entries(&self, section: Section) -> &[Entry] {
        self.data.entries.get(&section).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn add_task(&mut self, subject_id: &str, text: &str, due: NaiveDate) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let now = self.now.and_utc().timestamp_micros().to_string();
        let count = self.account_settings().tasks.len().to_string();
        let task = Homework {
            id: stable_id("perso", "tache", &[&now, &count, text]),
            subject_id: subject_id.to_owned(),
            text: text.to_owned(),
            due,
            done: false,
            custom: true,
            files: Vec::new(),
        };
        self.account_settings_mut().tasks.push(task);
        self.tasks_week = monday_of(due);
        self.reload_data();
    }

    pub fn remove_task(&mut self, id: &str) {
        let settings = self.account_settings_mut();
        settings.tasks.retain(|t| t.id != id);
        settings.done.remove(id);
        self.reload_data();
    }

    /// Nom choisi pour une matière. Vide : celui du service.
    pub fn rename_subject(&mut self, id: &str, name: &str) {
        let name = name.trim();
        let name = (!name.is_empty()).then(|| name.to_owned());
        self.account_settings_mut().subjects.entry(id.to_owned()).or_default().name = name;
    }

    pub fn remaining(&self) -> usize {
        self.tasks().filter(|h| !self.is_done(h)).count()
    }
}

/// Le même devoir posté deux fois ? Les professeurs le font pour deux groupes, ou dans deux matières proches.
fn same_task(a: &Homework, b: &Homework) -> bool {
    /// Entre deux matières, « Réviser la leçon » peut être deux vrais devoirs. Un texte long identique, non.
    const LONG: usize = 40;
    if a.custom || b.custom || a.due != b.due {
        return false;
    }
    let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let text = letters(&a.text);
    let names = |h: &Homework| h.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    let same_files = names(a) == names(b);
    // « Voir la pièce jointe » ne dit rien : ce sont les fichiers qui comptent
    let vague = text.chars().count() < 25 && !(a.files.is_empty() && b.files.is_empty());
    text == letters(&b.text)
        && if a.subject_id == b.subject_id {
            !vague || same_files
        } else {
            text.chars().count() >= LONG || same_files && !a.files.is_empty()
        }
}

fn twins(homework: &[Homework]) -> HashMap<String, String> {
    let mut twins = HashMap::new();
    let mut firsts: Vec<&Homework> = Vec::new();
    for h in homework {
        match firsts.iter().find(|first| same_task(first, h)) {
            Some(first) => _ = twins.insert(h.id.clone(), first.id.clone()),
            None => firsts.push(h),
        }
    }
    twins
}

/// Plage horaire qui contient tous ces cours, au moins de 8 h à 17 h.
pub fn hours_of(courses: &[&Course]) -> (f32, f32) {
    courses
        .iter()
        .fold((DAY_START, DAY_END), |(start, end), c| (start.min(c.start_hour().floor()), end.max(c.end_hour().ceil())))
}
