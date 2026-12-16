//! Connexion par jeton. Un jeton ne sert qu'une fois : chaque connexion en rend un nouveau.

use crate::{
    PronoteError,
    codec::Cipher,
    session::{Http, Session},
    value::{date, domain, list, text},
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// De quoi se reconnecter. À garder dans le trousseau du système.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Auth {
    pub url: String,
    pub username: String,
    pub token: String,
    pub device_uuid: String,
    pub navigator_id: Option<String>,
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Auth(…)")
    }
}

/// Adresse du serveur à partir de celle d'une de ses pages : sans page, ni paramètres, ni barre finale.
pub fn base_url(page: &str) -> Option<String> {
    let page = page.trim();
    let rest = page.strip_prefix("https://")?;
    let path = rest.split(['?', '#']).next()?;
    let path = match path.rsplit_once('/') {
        Some((before, last)) if last.ends_with(".html") || last.is_empty() => before,
        _ => path,
    };
    let (host, _) = path.split_once('/').unwrap_or((path, ""));
    let valid = host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    valid.then(|| format!("https://{}", path.trim_end_matches('/')))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub id: String,
    pub name: String,
    pub kind: Value,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Student {
    pub id: String,
    pub name: String,
    pub kind: Value,
    pub class: String,
    pub school: String,
    /// Onglets ouverts par l'établissement.
    pub tabs: Vec<u64>,
    /// Les messages s'écrivent en HTML.
    pub rich_messages: bool,
    /// Périodes proposées par onglet, celle en cours en premier.
    pub periods: BTreeMap<u64, Vec<String>>,
}

pub struct Client {
    pub(crate) session: Session,
    pub(crate) first_monday: NaiveDate,
    pub(crate) blocks_per_day: u64,
    pub(crate) endings: Vec<String>,
    pub(crate) periods: Vec<Period>,
    pub(crate) student: Student,
}

/// Vérification demandée avant d'accepter un nouvel appareil.
pub struct Challenge {
    client: Client,
    auth: Auth,
    /// Un code PIN est demandé. Sinon, nommer l'appareil suffit.
    pub needs_pin: bool,
}

pub enum Login {
    Ready(Box<Client>, Auth),
    Check(Box<Challenge>),
}

fn key_from(username: &str, secret: &str, random: &str) -> Vec<u8> {
    let hash = hex::encode_upper(Sha256::new().chain_update(random).chain_update(secret).finalize());
    format!("{}{hash}", username.to_lowercase()).into_bytes()
}

fn access_error(code: i64) -> PronoteError {
    match code {
        1 => PronoteError::Credentials,
        6 | 10 => PronoteError::Disabled,
        _ => PronoteError::AccessDenied,
    }
}

/// Connexion avec le jeton gardé pour cet appareil.
pub fn login_token(auth: &Auth, http: Box<dyn Http>) -> Result<Login, PronoteError> {
    login(auth, http, true)
}

/// Connexion directe, pour un Pronote sans ENT. `auth.token` contient le mot de passe ; la réponse, un jeton.
pub fn login_password(auth: &Auth, http: Box<dyn Http>) -> Result<Login, PronoteError> {
    login(auth, http, false)
}

fn login(auth: &Auth, http: Box<dyn Http>, known: bool) -> Result<Login, PronoteError> {
    use base64::{Engine, engine::general_purpose::STANDARD};

    let mut session = Session::open(http, &auth.url, known)?;
    let uuid = STANDARD.encode(&session.cipher.iv);
    let parameters =
        session.call("FonctionParametres", None, json!({ "identifiantNav": auth.navigator_id, "Uuid": uuid }))?;
    let general = &parameters["General"];
    let bad = PronoteError::Protocol("paramètres");
    let first_monday = date(&general["PremierLundi"]).ok_or(bad)?.date();
    let periods = list(&general["ListePeriodes"])
        .iter()
        .filter_map(|p| {
            Some(Period {
                id: text(&p["N"])?,
                name: text(&p["L"])?,
                kind: p["G"].clone(),
                start: date(&p["dateDebut"])?.date(),
                end: date(&p["dateFin"])?.date(),
            })
        })
        .collect();
    let endings = list(&general["ListeHeuresFin"]).iter().filter_map(|h| text(&h["L"])).collect();

    let identity = session.call(
        "Identification",
        None,
        json!({
            "genreConnexion": 0,
            "genreEspace": session.kind,
            "identifiant": auth.username,
            "pourENT": false,
            "enConnexionAuto": false,
            "demandeConnexionAuto": false,
            "enConnexionAppliMobile": known,
            "demandeConnexionAppliMobile": !known,
            "demandeConnexionAppliMobileJeton": false,
            "uuidAppliMobile": auth.device_uuid,
            "loginTokenSAV": if known { auth.token.as_str() } else { "" },
            "informationsAppareil": { "modele": "iPhone18,3", "platforme": "iOS" }
        }),
    )?;
    let lower = |flag: &str, s: &str| if identity[flag] == 1 { s.to_lowercase() } else { s.to_owned() };
    let username = lower("modeCompLog", &auth.username);
    let token = lower("modeCompMdp", &auth.token);
    let challenge = identity["challenge"].as_str().ok_or(PronoteError::Protocol("identification"))?;
    let cipher = Cipher {
        key: key_from(&username, &token, identity["alea"].as_str().unwrap_or_default()),
        iv: session.cipher.iv.clone(),
    };

    let answer = json!({ "connexion": 0, "challenge": cipher.encrypt(challenge.as_bytes()), "espace": session.kind });
    let granted = session.call("Authentification", None, answer)?;
    match granted["Acces"].as_i64() {
        Some(0) | None => {}
        Some(code) => return Err(access_error(code)),
    }
    let key = granted["cle"].as_str().and_then(|k| cipher.decrypt(k)).ok_or(PronoteError::Credentials)?;
    session.cipher.key = String::from_utf8_lossy(&key)
        .split(',')
        .map(|byte| byte.trim().parse::<u8>())
        .collect::<Result<_, _>>()
        .map_err(|_| PronoteError::Credentials)?;

    let client = Client {
        session,
        first_monday,
        blocks_per_day: general["PlacesParJour"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or(PronoteError::Protocol("horaires"))?,
        endings,
        periods,
        student: Student::default(),
    };
    let next = Auth {
        url: auth.url.clone(),
        username: text(&identity["login"]).unwrap_or(username),
        token: text(&granted["jetonConnexionAppliMobile"]).unwrap_or_default(),
        device_uuid: auth.device_uuid.clone(),
        navigator_id: text(&parameters["identifiantNav"]).or_else(|| auth.navigator_id.clone()),
    };

    if granted.get("actionsDoubleAuth").is_some_and(|a| !a.is_null()) {
        let actions = domain(&granted["actionsDoubleAuth"]);
        // 0 : choisir un mot de passe, 1 et 2 : choisir une protection. Cela se fait sur le site.
        if actions.iter().any(|a| matches!(a, 0..=2)) {
            return Err(PronoteError::UnsupportedCheck);
        }
        return Ok(Login::Check(Box::new(Challenge { client, auth: next, needs_pin: actions.contains(&3) })));
    }
    finish(client, next)
}

/// Rend le nouveau jeton sans rien demander d'autre : l'ancien ne marche déjà plus, il faut l'enregistrer.
fn finish(client: Client, auth: Auth) -> Result<Login, PronoteError> {
    if auth.token.is_empty() {
        return Err(PronoteError::Protocol("jeton absent"));
    }
    Ok(Login::Ready(Box::new(client), auth))
}

impl Challenge {
    /// Répond à la vérification. `None` : le code PIN est faux, un autre essai est possible.
    pub fn answer(mut self, pin: Option<&str>, device: &str) -> Result<Result<Login, Box<Self>>, PronoteError> {
        const CHECK_PIN: u32 = 0;
        const KNOWN_SOURCE: u32 = 2;
        const SAVE: u32 = 3;
        let device: String = device.chars().take(30).collect();
        let session = &self.client.session;
        let call = |data| session.call("SecurisationCompteDoubleAuth", None, data);

        let encrypted = pin.map(|p| session.cipher.encrypt(p.as_bytes()));
        if let Some(code) = &encrypted
            && call(json!({ "action": CHECK_PIN, "codePin": code }))?["result"] != true
        {
            return Ok(Err(Box::new(self)));
        }
        call(json!({ "action": KNOWN_SOURCE, "libelle": device }))?;
        let mut choice = json!({ "action": SAVE, "avecIdentification": true, "strIdentification": device });
        match &encrypted {
            Some(code) => choice["codePin"] = json!(code),
            None => choice["mode"] = json!(2),
        }
        if let Some(token) = text(&call(choice)?["jetonConnexionAppliMobile"]) {
            self.auth.token = token;
        }
        finish(self.client, self.auth).map(Ok)
    }
}

impl Client {
    /// Élève connecté. Demandé au serveur une seule fois.
    pub fn student(&mut self) -> Result<&Student, PronoteError> {
        if self.student.id.is_empty() {
            self.student = self.read_student()?;
        }
        Ok(&self.student)
    }

    fn read_student(&self) -> Result<Student, PronoteError> {
        let user = self.session.call("ParametresUtilisateur", None, json!({}))?;
        let resource = &user["ressource"];
        let periods = list(&resource["listeOngletsPourPeriodes"])
            .iter()
            .filter_map(|tab| {
                let default = text(&tab["periodeParDefaut"]["V"]["N"]);
                let mut ids: Vec<String> = list(&tab["listePeriodes"]).iter().filter_map(|p| text(&p["N"])).collect();
                ids.sort_by_key(|id| Some(id) != default.as_ref());
                Some((tab["G"].as_u64()?, ids))
            })
            .collect();
        let mut tabs = Vec::new();
        collect_tabs(&user["listeOnglets"], &mut tabs);
        Ok(Student {
            id: text(&resource["N"]).ok_or(PronoteError::Protocol("élève"))?,
            name: text(&resource["L"]).unwrap_or_default(),
            kind: resource["G"].clone(),
            class: text(&resource["classeDEleve"]["L"]).unwrap_or_default(),
            school: text(&resource["Etablissement"]["V"]["L"]).unwrap_or_default(),
            tabs,
            rich_messages: user["autorisations"]["AvecDiscussionAvancee"] == true,
            periods,
        })
    }
}

fn collect_tabs(value: &Value, out: &mut Vec<u64>) {
    for tab in list(value) {
        out.extend(tab["G"].as_u64());
        collect_tabs(&tab["Onglet"], out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_du_serveur() {
        let base = Some("https://demo.index-education.net/pronote".to_owned());
        for page in [
            "https://demo.index-education.net/pronote/eleve.html?identifiant=abc",
            "https://demo.index-education.net/pronote/mobile.eleve.html",
            " https://demo.index-education.net/pronote/ ",
            "https://demo.index-education.net/pronote",
        ] {
            assert_eq!(base_url(page), base, "{page}");
        }
        for page in ["http://demo.fr/pronote", "pronote", "https://", "https://demo.fr@autre.fr/pronote"] {
            assert_eq!(base_url(page), None, "{page}");
        }
    }

    #[test]
    fn rien_de_secret_dans_les_journaux() {
        let auth = Auth {
            url: "https://a.fr".into(),
            username: "moi".into(),
            token: "JETON".into(),
            device_uuid: "u".into(),
            navigator_id: None,
        };
        assert_eq!(format!("{auth:?}"), "Auth(…)");
    }
}
