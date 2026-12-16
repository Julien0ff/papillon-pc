//! Session ouverte avec un serveur : numérotation, chiffrement et erreurs.

use crate::{
    PronoteError,
    codec::{Cipher, deflate, inflate},
};
use serde_json::{Value, json};
use std::{sync::Mutex, time::Duration};

const USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148 PRONOTE Mobile APP Version/2.0.11";

/// Taille maximale d'une pièce jointe.
const MAX_FILE: u64 = 200 << 20;

/// Accès réseau, remplacé par un faux serveur dans les tests.
pub trait Http: Send + Sync {
    fn get(&self, url: &str, cookie: &str) -> Result<String, PronoteError>;
    fn post(&self, url: &str, json: String) -> Result<String, PronoteError>;
    fn download(&self, url: &str) -> Result<Vec<u8>, PronoteError>;
}

pub struct Web(ureq::Agent);

impl Default for Web {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .https_only(true)
            // Le jeton est en jeu : une redirection vers un autre site n'est jamais suivie
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build();
        Self(config.into())
    }
}

fn body(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<String, PronoteError> {
    let mut response = response.map_err(|_| PronoteError::Offline)?;
    let status = response.status();
    let text = response.body_mut().with_config().lossy_utf8(true).limit(64 << 20).read_to_string();
    let text = text.map_err(|_| PronoteError::Offline)?;
    if status.is_server_error() || status.is_redirection() {
        return Err(known_message(&text).unwrap_or(PronoteError::Unavailable));
    }
    Ok(text)
}

impl Http for Web {
    fn get(&self, url: &str, cookie: &str) -> Result<String, PronoteError> {
        let request = self.0.get(url);
        body(if cookie.is_empty() { request } else { request.header("Cookie", cookie) }.call())
    }
    fn post(&self, url: &str, json: String) -> Result<String, PronoteError> {
        body(self.0.post(url).header("Content-Type", "application/json").send(json))
    }
    fn download(&self, url: &str) -> Result<Vec<u8>, PronoteError> {
        let request = self.0.get(url).config().timeout_global(Some(Duration::from_secs(180))).build();
        let mut response = request.call().map_err(|_| PronoteError::Offline)?;
        if !response.status().is_success() {
            return Err(PronoteError::ItemGone);
        }
        let page = response.body().mime_type() == Some("text/html");
        let bytes = response.body_mut().with_config().limit(MAX_FILE).read_to_vec();
        let bytes = bytes.map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => PronoteError::TooBig,
            _ => PronoteError::Offline,
        })?;
        // PRONOTE répond parfois par une page d'erreur au lieu du fichier
        let refused = page.then(|| known_message(&String::from_utf8_lossy(&bytes))).flatten();
        refused.map_or(Ok(bytes), Err)
    }
}

/// Pages d'erreur que PRONOTE envoie à la place d'une réponse.
fn known_message(text: &str) -> Option<PronoteError> {
    [
        ("Votre adresse IP ", PronoteError::IpSuspended),
        ("La page a expir", PronoteError::SessionExpired),
        ("Vous avez d", PronoteError::IpSuspended),
        ("La page dem", PronoteError::Unavailable),
        ("Impossible d'a", PronoteError::Unavailable),
        ("Le site n'est pas disponible", PronoteError::Unavailable),
        ("Le site est momentan", PronoteError::Unavailable),
        ("s refus", PronoteError::AccessDenied),
    ]
    .into_iter()
    .find_map(|(message, error)| text.contains(message).then_some(error))
}

/// Noms des champs, qui ont changé au fil des versions.
#[derive(Clone, Copy)]
struct Names {
    data: &'static str,
    signature: &'static str,
    order: &'static str,
    secure: &'static str,
    request: &'static str,
}

impl Names {
    fn of(version: [u32; 3]) -> Self {
        let (data, signature) =
            if version >= [2024, 3, 9] { ("data", "Signature") } else { ("donnees", "_Signature_") };
        if version >= [2025, 1, 3] {
            Self { data, signature, order: "no", secure: "dataSec", request: "id" }
        } else {
            Self { data, signature, order: "numeroOrdre", secure: "donneesSec", request: "nom" }
        }
    }
}

pub struct Session {
    http: Box<dyn Http>,
    pub url: String,
    pub cipher: Cipher,
    id: u64,
    pub kind: u64,
    names: Names,
    encrypted: bool,
    compressed: bool,
    order: Mutex<u32>,
}

/// `Start ({h:'123',a:6,CrA:true})` : réglages de la session, écrits dans la page d'accueil.
fn start_object(html: &str) -> Option<Value> {
    let compact: String = html.chars().filter(|c| !c.is_whitespace()).collect();
    let object = &compact[compact.find("Start({")? + "Start(".len()..];
    let (mut depth, mut quote, mut escaped, mut out) = (0, None, false, String::new());
    let mut word = String::new();
    for c in object.chars() {
        if let Some(q) = quote {
            match c {
                _ if escaped => {
                    escaped = false;
                    out.push(c);
                }
                '\\' => {
                    escaped = true;
                    out.push(c);
                }
                _ if c == q => {
                    quote = None;
                    out.push('"');
                }
                '"' => out.push_str("\\\""),
                _ => out.push(c),
            }
            continue;
        }
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
            word.push(c);
            continue;
        }
        let literal = word.parse::<f64>().is_ok() || matches!(word.as_str(), "true" | "false" | "null");
        if c == ':' && !word.is_empty() || !word.is_empty() && !literal {
            out.push_str(&format!("\"{word}\""));
        } else {
            out.push_str(&word);
        }
        word.clear();
        match c {
            '\'' | '"' => {
                quote = Some(c);
                out.push('"');
                continue;
            }
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        out.push(c);
        if depth == 0 {
            return serde_json::from_str(&out).ok();
        }
    }
    None
}

/// Le titre de la page contient souvent « PRONOTE - NOM DU LYCÉE » : seul celui suivi d'un numéro compte.
fn version(html: &str) -> Option<[u32; 3]> {
    html.split(">PRONOTE ").skip(1).find_map(|text| {
        let mut numbers = text.split(|c: char| !c.is_ascii_digit()).map_while(|n| n.parse().ok());
        Some([numbers.next()?, numbers.next()?, numbers.next()?])
    })
}

impl Session {
    /// `known` : l'appareil a déjà un jeton.
    pub fn open(http: Box<dyn Http>, url: &str, known: bool) -> Result<Self, PronoteError> {
        let direct = if known { "" } else { "&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335" };
        let cookie = if known { "appliMobile=1" } else { "" };
        let html = http.get(&format!("{url}/mobile.eleve.html?fd=1&login=true{direct}"), cookie)?;
        let (Some(version), Some(start)) = (version(&html), start_object(&html)) else {
            return Err(known_message(&html).unwrap_or(PronoteError::Unavailable));
        };
        // Seuls de très vieux serveurs fournissent leur propre clé
        if start.get("MR").is_some() || start.get("ER").is_some() || start["http"] == true {
            return Err(PronoteError::Protocol("version trop ancienne"));
        }
        let on = |name: &str| start[name].as_bool().unwrap_or(false);
        let (encrypted, compressed) =
            if version >= [2025, 1, 3] { (on("CrA"), on("CoA")) } else { (!on("sCrA"), !on("sCoA")) };
        let id = start["h"].as_u64().or_else(|| start["h"].as_str()?.parse().ok());
        let mut iv = vec![0; 16];
        getrandom::fill(&mut iv).map_err(|_| PronoteError::Protocol("hasard"))?;
        Ok(Self {
            http,
            url: url.to_owned(),
            cipher: Cipher { key: Vec::new(), iv },
            id: id.ok_or(PronoteError::Protocol("session"))?,
            kind: start["a"].as_u64().unwrap_or(6),
            names: Names::of(version),
            encrypted,
            compressed,
            order: Mutex::new(0),
        })
    }

    /// Appelle une fonction. `tab` est l'onglet dont elle dépend, s'il y en a un.
    pub fn call(&self, function: &str, tab: Option<u32>, data: Value) -> Result<Value, PronoteError> {
        let mut payload = json!({ self.names.data: data });
        if let Some(tab) = tab {
            payload[self.names.signature] = json!({ "onglet": tab });
        }
        // Une requête à la fois : le serveur refuse un numéro sauté
        let mut order = self.order.lock().unwrap_or_else(|e| e.into_inner());
        *order += 1;
        let cipher =
            Cipher { iv: if *order == 1 { Vec::new() } else { self.cipher.iv.clone() }, ..self.cipher.clone() };
        let number = cipher.encrypt(order.to_string().as_bytes());
        let content = match (self.compressed, self.encrypted) {
            (true, true) => Value::String(cipher.encrypt(&deflate(&payload.to_string()))),
            (true, false) => Value::String(hex::encode(deflate(&payload.to_string()))),
            (false, true) => Value::String(cipher.encrypt(payload.to_string().as_bytes())),
            (false, false) => payload,
        };
        let request = json!({
            "session": self.id,
            self.names.order: number,
            self.names.request: function,
            self.names.secure: content,
        });
        let url = format!("{}/appelfonction/{}/{}/{number}", self.url, self.kind, self.id);
        let text = self.http.post(&url, request.to_string())?;
        *order += 1;
        self.read(&text).map_err(|error| known_message(&text).unwrap_or(error))
    }

    /// Télécharge une pièce jointe. Son adresse ne vaut que pour cette session et ne sort pas d'ici.
    pub fn download(&self, id: &str, name: &str) -> Result<Vec<u8>, PronoteError> {
        let key = self.cipher.encrypt(format!(r#"{{"N":{},"Actif":true}}"#, json!(id)).as_bytes());
        let name: String = name
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => char::from(b).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        self.http.download(&format!("{}/FichiersExternes/{key}/{name}?Session={}", self.url, self.id))
    }

    fn read(&self, text: &str) -> Result<Value, PronoteError> {
        let mut response: Value = serde_json::from_str(text).map_err(|_| PronoteError::Protocol("réponse"))?;
        if response.get("Erreur").is_some_and(|e| !e.is_null()) {
            let expired = response["Erreur"]["G"] == 22;
            return Err(if expired {
                PronoteError::SessionExpired
            } else {
                PronoteError::Protocol("erreur du serveur")
            });
        }
        let mut content = response[self.names.secure].take();
        if let Some(hexa) = content.as_str() {
            let bad = PronoteError::Protocol("déchiffrement");
            let bytes = if self.encrypted { self.cipher.decrypt(hexa) } else { hex::decode(hexa).ok() };
            let bytes = bytes.ok_or(bad)?;
            let json = if self.compressed { inflate(&bytes)? } else { String::from_utf8_lossy(&bytes).into_owned() };
            content = serde_json::from_str(&json).map_err(|_| PronoteError::Protocol("contenu"))?;
        }
        if content[self.names.signature].get("Erreur").is_some() {
            return Err(PronoteError::AccessDenied);
        }
        Ok(content[self.names.data].take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_de_la_page_d_accueil() {
        let html = r#"<title>PRONOTE - LYCÉE</title><a>PRONOTE 2025.2.8</a> <body onload="try { Start ({h:'3622780',a:6,d:true,CrA:true, n: {x: "a}b"}}) } catch"#;
        assert_eq!(version(html), Some([2025, 2, 8]));
        let start = start_object(html).unwrap();
        assert_eq!((start["h"].as_str(), start["a"].as_u64(), &start["CrA"]), (Some("3622780"), Some(6), &json!(true)));
        assert_eq!(start_object("Start({h:1"), None);
        assert_eq!(start_object("rien"), None);
    }
}
