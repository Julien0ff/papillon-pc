//! Mise à jour des services : une connexion à la fois, jamais d'acharnement après un refus.

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use papillon_alise::AliseError;
use papillon_core::{
    account::{ServiceKind, ServiceLink},
    dates,
    model::{Entry, SchoolData, Section},
};
use papillon_pronote::{Auth, Challenge, Client, Http, Login, PronoteError, login_token};
use papillon_store::Secrets;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

/// Dernières données connues d'un service.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cached {
    pub data: SchoolData,
    pub sections: Vec<Section>,
    pub updated_at: Option<NaiveDateTime>,
    pub gate: Gate,
    /// Rubriques qui n'ont pas pu être lues la dernière fois.
    pub failed: Vec<Section>,
}

/// Retient les échecs, même après un redémarrage, pour espacer les essais.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    failures: u32,
    not_before: Option<NaiveDateTime>,
    /// Le service ne nous reconnaît plus : seule une nouvelle connexion de l'utilisateur peut débloquer.
    pub refused: bool,
    pub message: Option<String>,
}

impl Gate {
    pub fn allows(&self, now: NaiveDateTime) -> bool {
        !self.refused && self.not_before.is_none_or(|t| now >= t)
    }

    pub fn wait_until(&self) -> Option<NaiveDateTime> {
        self.not_before
    }

    /// Attente de 30 s, doublée à chaque échec, de 15 min au plus.
    fn fail(&mut self, now: NaiveDateTime, problem: &Problem) {
        self.failures += 1;
        let seconds = (30 * (1i64 << (self.failures - 1).min(5))).min(900);
        let seconds = if problem.suspended { seconds.max(300) } else { seconds };
        self.not_before = Some(now + TimeDelta::seconds(seconds));
        self.refused = problem.refused;
        self.message = Some(problem.message.clone());
    }
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct Problem {
    pub message: String,
    refused: bool,
    suspended: bool,
}

impl From<PronoteError> for Problem {
    fn from(error: PronoteError) -> Self {
        use PronoteError::*;
        Self {
            message: error.to_string(),
            refused: matches!(error, Credentials | Disabled | UnsupportedCheck),
            suspended: error == IpSuspended,
        }
    }
}

impl From<AliseError> for Problem {
    fn from(error: AliseError) -> Self {
        Self { message: error.to_string(), refused: error == AliseError::SessionExpired, suspended: false }
    }
}

impl Problem {
    fn refused(message: &str) -> Self {
        Self { message: message.into(), refused: true, suspended: false }
    }
}

/// Élève trouvé à la connexion, pour créer son compte.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub first_name: String,
    pub last_name: String,
    pub class_name: String,
    pub school: String,
}

/// PRONOTE écrit « DE LA RUE Camille » : les mots en majuscules forment le nom.
pub fn split_name(full: &str) -> (String, String) {
    let is_last = |w: &str| w.chars().any(char::is_alphabetic) && w == w.to_uppercase() && w.chars().count() > 1;
    let words: Vec<&str> = full.split_whitespace().collect();
    let split = words.iter().take_while(|w| is_last(w)).count();
    match split {
        0 => (full.trim().into(), String::new()),
        n if n == words.len() && n > 1 => (words[n - 1].into(), words[..n - 1].join(" ")),
        n if n == words.len() => (full.trim().into(), String::new()),
        n => (words[n..].join(" "), words[..n].join(" ")),
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct AliseSecret {
    host: String,
    session: String,
}

pub struct Sync {
    pub secrets: Secrets,
    http: Box<dyn Fn() -> Box<dyn Http> + Send + std::marker::Sync>,
    pages: Box<dyn papillon_alise::Pages>,
    running: Mutex<HashSet<String>>,
    /// Connexions Pronote encore ouvertes, pour ne pas se reconnecter à chaque devoir coché.
    clients: Mutex<HashMap<String, Client>>,
    /// Le trousseau a refusé un jeton : il ne survivra pas à la fermeture de l'appli.
    keychain_failed: AtomicBool,
}

/// Identifiant au hasard, au format UUID.
pub fn new_id() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("le système fournit du hasard");
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// Libère le service à la fin, même après une panique.
struct Running<'a>(&'a Sync, String);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        lock(&self.0.running).remove(&self.1);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Résultat d'une action. `gate` : l'attente à respecter, si la connexion a échoué.
pub struct Acted<T> {
    pub result: Result<T, Problem>,
    pub gate: Option<Gate>,
}

pub enum Connected {
    Ready,
    /// Pronote demande une vérification avant d'accepter cet appareil.
    Check(Box<Challenge>),
}

impl Sync {
    pub fn new(
        secrets: Secrets,
        http: impl Fn() -> Box<dyn Http> + Send + std::marker::Sync + 'static,
        pages: impl papillon_alise::Pages + 'static,
    ) -> Self {
        Self {
            secrets,
            http: Box::new(http),
            pages: Box::new(pages),
            running: Mutex::default(),
            clients: Mutex::default(),
            keychain_failed: AtomicBool::new(false),
        }
    }

    /// Vrais serveurs et trousseau du système.
    pub fn real() -> Self {
        Self::new(Secrets::system(), || Box::new(papillon_pronote::Web::default()), papillon_alise::Web)
    }

    /// Aucun échange n'est en cours, donc aucun jeton n'est en train de changer.
    pub fn idle(&self) -> bool {
        lock(&self.running).is_empty()
    }

    fn begin(&self, service: &str) -> Option<Running<'_>> {
        lock(&self.running).insert(service.into()).then(|| Running(self, service.into()))
    }

    /// Met à jour `cached`. `None` : une mise à jour est déjà en cours, ou il faut encore attendre.
    ///
    /// `changes` contient les devoirs cochés ou décochés ici depuis la dernière fois.
    pub fn refresh(
        &self,
        link: &ServiceLink,
        cached: &Cached,
        changes: &[(String, bool)],
        now: NaiveDateTime,
        force: bool,
    ) -> Option<Cached> {
        // Un clic passe outre l'attente, mais jamais un refus ni une adresse suspendue
        let patient =
            cached.gate.failures > 3 || cached.gate.not_before.is_some_and(|t| t - now > TimeDelta::minutes(4));
        if cached.gate.refused || !cached.gate.allows(now) && (!force || patient) {
            return None;
        }
        let _running = self.begin(&link.id)?;
        let result = match link.kind {
            ServiceKind::Pronote => self.pronote(&link.id, changes, now.date()).map(|fresh| merge(cached, fresh)),
            ServiceKind::Alise => self.alise(&link.id, now),
            _ => return None,
        };
        Some(match result {
            Ok(fresh) => Cached { updated_at: Some(now), gate: Gate::default(), ..fresh },
            Err(problem) => {
                let mut old = cached.clone();
                old.gate.fail(now, &problem);
                old
            }
        })
    }

    fn login(&self, service: &str) -> Result<Client, Problem> {
        let again = "Reconnecte-toi avec ton ENT pour mettre Pronote à jour.";
        let saved = self.secrets.get(service).map_err(|e| Problem {
            message: e.to_string(),
            refused: false,
            suspended: false,
        })?;
        let auth: Auth = saved.and_then(|s| serde_json::from_str(&s).ok()).ok_or_else(|| Problem::refused(again))?;
        match login_token(&auth, (self.http)())? {
            Login::Ready(client, next) => {
                // Avant toute autre requête : l'ancien jeton ne sert déjà plus
                self.save(service, &next);
                Ok(*client)
            }
            Login::Check(_) => Err(Problem::refused("Pronote demande une nouvelle vérification. Reconnecte-toi.")),
        }
    }

    fn save(&self, service: &str, auth: &Auth) {
        self.store_secret(service, &serde_json::to_string(auth).unwrap_or_default());
    }

    /// En cas d'échec, le secret reste en mémoire jusqu'à la fermeture.
    fn store_secret(&self, service: &str, value: &str) {
        if self.secrets.set(service, value).is_err() {
            self.keychain_failed.store(true, Ordering::Relaxed);
        }
    }

    /// Vrai une seule fois après un échec du trousseau.
    pub fn take_keychain_failure(&self) -> bool {
        self.keychain_failed.swap(false, Ordering::Relaxed)
    }

    fn pronote(
        &self,
        service: &str,
        changes: &[(String, bool)],
        today: NaiveDate,
    ) -> Result<papillon_pronote::Loaded, Problem> {
        let read = |client: &mut Client| {
            if !changes.is_empty() {
                client.set_done(service, changes, today)?;
            }
            client.load(service, today)
        };
        let open = lock(&self.clients).remove(service);
        if let Some(mut client) = open {
            match read(&mut client) {
                Ok(loaded) => {
                    lock(&self.clients).insert(service.into(), client);
                    return Ok(loaded);
                }
                // Inutile d'insister : une nouvelle connexion n'y changerait rien
                Err(error @ (PronoteError::Offline | PronoteError::IpSuspended)) => return Err(error.into()),
                Err(_) => {}
            }
        }
        let mut client = self.login(service)?;
        let loaded = read(&mut client)?;
        lock(&self.clients).insert(service.into(), client);
        Ok(loaded)
    }

    /// Fait une action demandée par l'utilisateur, après une éventuelle mise à jour en cours.
    ///
    /// Une session expirée est rouverte, et l'action recommence : Pronote n'en avait rien fait. Après toute autre
    /// erreur, elle n'est jamais rejouée, pour ne pas envoyer deux fois le même message.
    pub fn act<T>(
        &self,
        service: &str,
        gate: &Gate,
        now: NaiveDateTime,
        action: impl Fn(&mut Client) -> Result<T, PronoteError>,
    ) -> Acted<T> {
        let stop = |message: String, refused| Acted {
            result: Err(Problem { message, refused, suspended: false }),
            gate: None,
        };
        if gate.refused {
            return stop(gate.message.clone().unwrap_or_default(), true);
        }
        let Some(_running) = self.begin_waiting(service) else {
            return stop("Une mise à jour est en cours. Réessaie dans un instant.".into(), false);
        };
        let open = lock(&self.clients).remove(service);
        if let Some(mut client) = open {
            match action(&mut client) {
                Err(PronoteError::SessionExpired) => {}
                result => {
                    let keep = match &result {
                        Ok(_) => true,
                        Err(e) => {
                            use PronoteError::*;
                            matches!(e, ThreadGone | ItemGone | Ambiguous | AccessDenied | TooBig)
                        }
                    };
                    if keep {
                        lock(&self.clients).insert(service.into(), client);
                    }
                    return Acted { result: result.map_err(Problem::from), gate: None };
                }
            }
        }
        if !gate.allows(now) {
            let time = gate.wait_until().map(|t| t.format("%H:%M").to_string()).unwrap_or_default();
            return stop(format!("Pronote demande d'attendre jusqu'à {time}."), false);
        }
        let mut client = match self.login(service) {
            Ok(client) => client,
            Err(problem) => {
                let mut gate = gate.clone();
                gate.fail(now, &problem);
                return Acted { result: Err(problem), gate: Some(gate) };
            }
        };
        let result = action(&mut client);
        if result.is_ok() {
            lock(&self.clients).insert(service.into(), client);
        }
        Acted { result: result.map_err(Problem::from), gate: None }
    }

    fn begin_waiting(&self, service: &str) -> Option<Running<'_>> {
        (0..600).find_map(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            self.begin(service)
        })
    }

    /// Première connexion, avec ce que la fenêtre ENT a rapporté.
    pub fn connect_pronote(&self, service: &str, auth: &Auth) -> Result<Connected, Problem> {
        let busy = Problem { message: "Une connexion est déjà en cours.".into(), refused: false, suspended: false };
        let _running = self.begin(service).ok_or(busy)?;
        self.accept(service, login_token(auth, (self.http)())?)
    }

    /// Réponse à la vérification de Pronote. `Err` intérieur : le code PIN est faux.
    pub fn answer(
        &self,
        service: &str,
        check: Challenge,
        pin: Option<&str>,
        device: &str,
    ) -> Result<Result<Connected, Box<Challenge>>, Problem> {
        match check.answer(pin, device)? {
            Ok(login) => self.accept(service, login).map(Ok),
            Err(again) => Ok(Err(again)),
        }
    }

    fn accept(&self, service: &str, login: Login) -> Result<Connected, Problem> {
        match login {
            Login::Ready(client, next) => {
                self.save(service, &next);
                lock(&self.clients).insert(service.into(), *client);
                Ok(Connected::Ready)
            }
            Login::Check(check) => Ok(Connected::Check(check)),
        }
    }

    pub fn person(&self, service: &str) -> Result<Person, Problem> {
        let mut clients = lock(&self.clients);
        let client = clients.get_mut(service).ok_or_else(|| Problem::refused("La connexion a été perdue."))?;
        let student = client.student()?;
        let (first_name, last_name) = split_name(&student.name);
        Ok(Person { first_name, last_name, class_name: student.class.clone(), school: student.school.clone() })
    }

    pub fn connect_alise(
        &self,
        service: &str,
        host: String,
        session: String,
        now: NaiveDateTime,
    ) -> Result<Cached, Problem> {
        let json = serde_json::to_string(&AliseSecret { host, session }).unwrap_or_default();
        self.store_secret(service, &json);
        self.alise(service, now).map(|fresh| Cached { updated_at: Some(now), ..fresh })
    }

    fn alise(&self, service: &str, now: NaiveDateTime) -> Result<Cached, Problem> {
        let saved = self.secrets.get(service).ok().flatten();
        let secret: AliseSecret =
            saved.and_then(|s| serde_json::from_str(&s).ok()).ok_or(AliseError::SessionExpired)?;
        let balance = papillon_alise::read_balance(&*self.pages, &secret.host, &secret.session)?;
        let entry = Entry {
            title: "Carte de cantine".into(),
            body: format!("Alise, solde lu le {} à {}", dates::day_month(now.date()), now.format("%H:%M")),
            trailing: euros(balance),
            ..Default::default()
        };
        let data = SchoolData { entries: [(Section::Cards, vec![entry])].into(), ..Default::default() };
        Ok(Cached { data, sections: vec![Section::Cards], ..Default::default() })
    }

    /// Remplace la connexion de `to` par celle de `from`, une fois l'élève vérifié.
    pub fn adopt(&self, from: &str, to: &str) {
        if from == to {
            return;
        }
        let client = lock(&self.clients).remove(from);
        if let Some(client) = client {
            lock(&self.clients).insert(to.into(), client);
        }
        if let Ok(Some(secret)) = self.secrets.get(from) {
            self.store_secret(to, &secret);
        }
        let _ = self.secrets.delete(from);
    }

    /// Oublie un service : secrets et connexion ouverte.
    pub fn forget(&self, service: &str) -> Result<(), papillon_store::SecretError> {
        lock(&self.clients).remove(service);
        self.secrets.delete(service)
    }
}

pub fn euros(value: f64) -> String {
    // Pas de « -0,00 € »
    let value = if value.abs() < 0.005 { 0.0 } else { value };
    format!("{value:.2} €").replace('.', ",")
}

/// Complète les nouvelles données avec les anciennes, pour les rubriques en panne et les semaines passées.
fn merge(old: &Cached, fresh: papillon_pronote::Loaded) -> Cached {
    let papillon_pronote::Loaded { mut data, mut sections, problems } = fresh;
    for (section, _) in &problems {
        match section {
            Section::Courses => {
                data.courses.clone_from(&old.data.courses);
                data.courses_known = old.data.courses_known;
            }
            Section::Tasks => data.homework.clone_from(&old.data.homework),
            Section::Grades => {
                data.grades.clone_from(&old.data.grades);
                data.average = old.data.average;
            }
            Section::Absences => data.absences.clone_from(&old.data.absences),
            other => {
                if let Some(entries) = old.data.entries.get(other) {
                    data.entries.insert(*other, entries.clone());
                }
            }
        }
    }
    // Le texte d'une actualité n'est demandé qu'à son ouverture : on garde celui qui a déjà été lu
    for entry in data.entries.get_mut(&Section::News).into_iter().flatten() {
        let known = old.data.entries.get(&Section::News).and_then(|all| all.iter().find(|e| e.id == entry.id));
        if let Some(known) = known.filter(|_| entry.body.is_empty() && entry.files.is_empty()) {
            entry.body.clone_from(&known.body);
            entry.files.clone_from(&known.files);
        }
    }
    if let (Some((from, to)), Some((old_from, _))) = (data.courses_known, old.data.courses_known)
        && old_from < from
    {
        let past = old.data.courses.iter().filter(|c| c.start.date() < from && c.start.date() >= old_from);
        data.courses.extend(past.cloned());
        data.courses.sort_by_key(|c| c.start);
        data.courses.dedup_by(|a, b| a.id == b.id);
        data.courses_known = Some((old_from, to));
    }
    for subject in &old.data.subjects {
        let used = data.courses.iter().any(|c| c.subject_id == subject.id)
            || data.homework.iter().any(|h| h.subject_id == subject.id)
            || data.grades.iter().any(|g| g.subject_id == subject.id);
        if used && !data.subjects.iter().any(|s| s.id == subject.id) {
            data.subjects.push(subject.clone());
        }
    }
    sections.sort();
    Cached { data, sections, failed: problems.into_iter().map(|(s, _)| s).collect(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    };

    fn at(seconds: i64) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 15).unwrap().and_hms_opt(8, 0, 0).unwrap() + TimeDelta::seconds(seconds)
    }

    /// Serveur qui répond toujours la même erreur, et compte les demandes.
    struct Broken(Arc<AtomicUsize>, &'static str);
    impl Http for Broken {
        fn get(&self, _: &str, _: &str) -> Result<String, PronoteError> {
            self.0.fetch_add(1, SeqCst);
            Ok(self.1.into())
        }
        fn post(&self, _: &str, _: String) -> Result<String, PronoteError> {
            unreachable!()
        }
        fn download(&self, _: &str) -> Result<Vec<u8>, PronoteError> {
            unreachable!()
        }
    }

    fn link(kind: ServiceKind) -> ServiceLink {
        ServiceLink { id: "svc".into(), kind }
    }

    fn sync(page: &'static str) -> (Sync, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        let sync = Sync::new(Secrets::default(), move || Box::new(Broken(c.clone(), page)), papillon_alise::Web);
        let auth = Auth {
            url: "https://demo.fr/pronote".into(),
            username: "moi".into(),
            token: "JETON".into(),
            device_uuid: "u".into(),
            navigator_id: None,
        };
        sync.save("svc", &auth);
        (sync, count)
    }

    #[test]
    fn attente_de_plus_en_plus_longue() {
        let (sync, count) = sync("en travaux");
        let (mut cached, mut now, mut waits) = (Cached::default(), at(0), Vec::new());
        for _ in 0..8 {
            cached = sync.refresh(&link(ServiceKind::Pronote), &cached, &[], now, false).expect("essai permis");
            assert!(sync.refresh(&link(ServiceKind::Pronote), &cached, &[], now, false).is_none());
            let next = cached.gate.not_before.unwrap();
            waits.push((next - now).num_seconds());
            now = next;
        }
        assert_eq!(waits, [30, 60, 120, 240, 480, 900, 900, 900]);
        assert_eq!(count.load(SeqCst), 8);
        assert!(cached.gate.message.unwrap().contains("indisponible"));
    }

    #[test]
    fn adresse_suspendue_et_bouton_insistant() {
        let (sync, count) = sync("Votre adresse IP est provisoirement suspendue");
        let cached = sync.refresh(&link(ServiceKind::Pronote), &Cached::default(), &[], at(0), true).unwrap();
        assert_eq!(cached.gate.not_before, Some(at(300)));
        assert!(sync.refresh(&link(ServiceKind::Pronote), &cached, &[], at(10), true).is_none());
        assert_eq!(count.load(SeqCst), 1);
    }

    #[test]
    fn plus_aucun_essai_apres_un_refus() {
        let (sync, count) = sync("");
        sync.secrets.delete("svc").unwrap();
        let cached = sync.refresh(&link(ServiceKind::Pronote), &Cached::default(), &[], at(0), false).unwrap();
        assert!(cached.gate.refused);
        for i in 1..6 {
            assert!(sync.refresh(&link(ServiceKind::Pronote), &cached, &[], at(i * 3600), true).is_none());
        }
        assert_eq!(count.load(SeqCst), 0);
    }

    #[test]
    fn une_seule_mise_a_jour_a_la_fois() {
        let (sync, count) = sync("");
        let running = sync.begin("svc").unwrap();
        assert!(sync.refresh(&link(ServiceKind::Pronote), &Cached::default(), &[], at(0), true).is_none());
        drop(running);
        assert!(sync.refresh(&link(ServiceKind::Pronote), &Cached::default(), &[], at(0), true).is_some());
        assert_eq!(count.load(SeqCst), 1);
    }

    #[test]
    fn echec_garde_les_donnees() {
        let (sync, _) = sync("");
        let entry = Entry { title: "a".into(), body: "b".into(), trailing: "c".into(), ..Default::default() };
        let mut cached = Cached { updated_at: Some(at(-60)), ..Default::default() };
        cached.data.entries.insert(Section::News, vec![entry]);
        let after = sync.refresh(&link(ServiceKind::Pronote), &cached, &[], at(0), false).unwrap();
        assert_eq!((after.data, after.updated_at), (cached.data, cached.updated_at));
    }

    #[test]
    fn une_action_respecte_le_refus_et_l_attente() {
        let (sync, count) = sync("en travaux");
        let act = |gate: &Gate, now| sync.act("svc", gate, now, |_| Ok(()));
        let refused = Gate { refused: true, ..Default::default() };
        assert!(act(&refused, at(0)).result.is_err());
        assert_eq!(count.load(SeqCst), 0);
        let gate = act(&Gate::default(), at(0)).gate.expect("échec retenu");
        assert_eq!((count.load(SeqCst), gate.not_before), (1, Some(at(30))));
        assert!(act(&gate, at(10)).result.is_err());
        assert_eq!(count.load(SeqCst), 1);
    }

    #[test]
    fn rubrique_en_panne_completee() {
        let entry = Entry { title: "a".into(), body: "b".into(), trailing: "c".into(), ..Default::default() };
        let mut old = Cached::default();
        old.data.entries.insert(Section::News, vec![entry.clone()]);
        let fresh = papillon_pronote::Loaded {
            sections: vec![Section::Home, Section::News],
            problems: vec![(Section::News, PronoteError::Unavailable)],
            ..Default::default()
        };
        let merged = merge(&old, fresh);
        assert_eq!(
            (merged.data.entries[&Section::News].as_slice(), merged.failed.as_slice()),
            (&[entry][..], &[Section::News][..])
        );
    }

    #[test]
    fn reconnexion_remplace_l_ancien_jeton() {
        let (sync, _) = sync("");
        sync.secrets.set("nouveau", "NEUF").unwrap();
        sync.adopt("nouveau", "svc");
        assert_eq!(sync.secrets.get("svc").unwrap().as_deref(), Some("NEUF"));
        assert_eq!(sync.secrets.get("nouveau").unwrap(), None);
        sync.forget("svc").unwrap();
        assert_eq!(sync.secrets.get("svc").unwrap(), None);
        let id = new_id();
        assert!(id.len() == 36 && id != new_id(), "{id}");
    }

    #[test]
    fn noms_et_montants() {
        let name = |s: &str| split_name(s);
        assert_eq!(name("DURAND Camille"), ("Camille".into(), "DURAND".into()));
        assert_eq!(name("DE LA RUE Anne Marie"), ("Anne Marie".into(), "DE LA RUE".into()));
        assert_eq!(name("DURAND CAMILLE"), ("CAMILLE".into(), "DURAND".into()));
        assert_eq!(name("Camille"), ("Camille".into(), String::new()));
        assert_eq!(euros(14.2), "14,20 €");
        assert_eq!(euros(-3.5), "-3,50 €");
        assert_eq!(euros(-0.001), "0,00 €");
    }
}
