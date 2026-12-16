//! Lecture d'une image du menu par un modèle de Groq, avec la clé de l'utilisateur.

use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{Datelike, NaiveDate};
use papillon_core::{
    canteen::{Course, Day, Dish},
    dates,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;

/// Nom sous lequel la clé est rangée dans le trousseau.
pub const SECRET: &str = "groq";
/// Page où l'on crée une clé.
pub const KEYS: &str = "https://console.groq.com/keys";
const API: &str = "https://api.groq.com/openai/v1/chat/completions";
const MODEL: &str = "qwen/qwen3.8-27b";
/// Un compte gratuit a droit à 8 000 jetons par minute, dont 2 048 pour l'image.
const MAX_ANSWER: u32 = 5000;
/// Attente la plus longue que l'on fait sans le demander, en secondes.
const PATIENCE: u64 = 90;
const MAX_DISHES: usize = 40;
const MAX_TEXT: usize = 140;

const INSTRUCTIONS: &str = "Cette image est le menu d'une cantine scolaire française, en tableau : \
une colonne par jour, les repas de haut en bas. \
Recopie-la en JSON, sur une seule ligne et sans espace inutile, sous cette forme : \
{\"jours\":[{\"date\":\"AAAA-MM-JJ\",\"jour\":\"lundi\",\"dejeuner\":[{\"t\":\"plat\",\"n\":\"Filet de poisson\",\
\"a\":\"Poisson\"}],\"diner\":[]}]}. \
n : le nom du plat, recopié sans rien inventer ni corriger, avec une majuscule au début. \
a : les allergènes écrits sous ce plat (gluten, lait, œufs, poisson, moutarde, sulfites...), ou une chaîne vide \
s'il n'y en a pas. Un allergène n'est jamais un plat. \
t : entree, plat (viande, poisson ou plat végétarien), accompagnement (légumes et féculents), laitage ou dessert \
(fruits et compotes compris). \
Suis chaque colonne sans la mélanger avec sa voisine. Une case fusionnée sur plusieurs colonnes vaut pour chaque jour. \
Ignore le petit déjeuner et les cases vides. \
Si l'image n'est pas un menu, réponds {\"jours\":[]}.";

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ReadError {
    #[error("Groq refuse ta clé. Vérifie-la dans les réglages.")]
    Key,
    /// Trop de demandes : réessayer après ce nombre de secondes.
    #[error("Ta limite gratuite chez Groq est atteinte. Réessaie un peu plus tard.")]
    Wait(u64),
    #[error("Ce menu est trop long pour être lu.")]
    TooLong,
    #[error("{0}")]
    Other(String),
}

/// Clé saisie, sans les espaces d'un copier-coller. `None` si ce n'en est pas une.
pub fn clean_key(typed: &str) -> Option<&str> {
    let key = typed.trim();
    let body = key.strip_prefix("gsk_")?;
    (body.len() >= 20 && body.chars().all(|c| c.is_ascii_alphanumeric())).then_some(key)
}

pub fn fingerprint(picture: &[u8]) -> String {
    Sha256::digest(picture).iter().map(|b| format!("{b:02x}")).collect()
}

fn mime(picture: &[u8]) -> Option<&'static str> {
    match picture {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

fn schema() -> Value {
    let object = |fields: Value| {
        let names: Vec<_> = fields.as_object().into_iter().flatten().map(|(name, _)| name.clone()).collect();
        json!({ "type": "object", "properties": fields, "required": names, "additionalProperties": false })
    };
    let text = json!({ "type": "string" });
    let kinds = json!({ "type": "string", "enum": ["entree", "plat", "accompagnement", "laitage", "dessert"] });
    let meal = json!({ "type": "array", "items": object(json!({ "t": kinds, "n": text, "a": text })) });
    let day = object(json!({ "date": text, "jour": text, "dejeuner": meal, "diner": meal }));
    object(json!({ "jours": { "type": "array", "items": day } }))
}

#[derive(Deserialize)]
struct Menu {
    jours: Vec<MenuDay>,
}

#[derive(Deserialize)]
struct MenuDay {
    date: String,
    jour: String,
    #[serde(default)]
    dejeuner: Vec<MenuDish>,
    #[serde(default)]
    diner: Vec<MenuDish>,
}

#[derive(Deserialize)]
struct MenuDish {
    t: String,
    n: String,
    #[serde(default)]
    a: String,
}

fn dishes(read: Vec<MenuDish>) -> Vec<Dish> {
    let tidy = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect::<String>();
    let dish = |d: MenuDish| {
        let course = match d.t.as_str() {
            "entree" => Course::Starter,
            "plat" => Course::Main,
            "laitage" => Course::Dairy,
            "dessert" => Course::Dessert,
            _ => Course::Side,
        };
        Dish { course, name: tidy(&d.n), allergens: tidy(&d.a) }
    };
    read.into_iter().map(dish).filter(|d| !d.name.is_empty()).take(MAX_DISHES).collect()
}

/// Jours du menu. Une date qui ne tombe pas sur le jour écrit à côté a été mal lue : ce jour est laissé de côté.
fn days(answer: &str, today: NaiveDate) -> Result<Vec<Day>, ReadError> {
    let unclear = || ReadError::Other("Le menu n'a pas pu être lu sur cette image.".into());
    let menu: Menu = serde_json::from_str(answer).map_err(|_| unclear())?;
    let empty = menu.jours.is_empty();
    let day = |d: MenuDay| {
        let date: NaiveDate = d.date.parse().ok()?;
        let named = d.jour.trim().to_lowercase().starts_with(&dates::day_name(date).to_lowercase());
        let (lunch, dinner) = (dishes(d.dejeuner), dishes(d.diner));
        (named && !(lunch.is_empty() && dinner.is_empty())).then_some(Day { date, lunch, dinner })
    };
    let mut days: Vec<_> = menu.jours.into_iter().filter_map(day).collect();
    if days.is_empty() && !empty {
        return Err(unclear());
    }
    // Un vieux menu oublié sur la page n'est pas une erreur
    days.retain(|d| (d.date - today).num_days().abs() <= 120);
    Ok(days)
}

pub struct Reader {
    key: String,
    api: String,
}

impl Reader {
    pub fn new(key: String) -> Self {
        Self { key, api: API.into() }
    }

    /// Lit une image. Une liste vide veut dire que ce n'est pas un menu.
    pub fn read(&self, picture: &[u8], today: NaiveDate) -> Result<Vec<Day>, ReadError> {
        let mime =
            mime(picture).ok_or_else(|| ReadError::Other("Ce format d'image n'est pas pris en charge.".into()))?;
        let picture = format!("data:{mime};base64,{}", STANDARD.encode(picture));
        let text = format!("{INSTRUCTIONS} Nous sommes en {}.", today.year());
        match self.patient(&text, &picture) {
            // Trop long pour une seule réponse : un repas à la fois
            Err(ReadError::TooLong) => {
                let only = |meal: &str, empty: &str| {
                    let text = format!("{text} Cette fois, recopie seulement le {meal} et laisse \"{empty}\" vide.");
                    days(&self.patient(&text, &picture)?, today)
                };
                let (mut read, dinners) = (only("déjeuner", "diner")?, only("dîner", "dejeuner")?);
                for day in dinners {
                    match read.iter_mut().find(|d| d.date == day.date) {
                        Some(known) => known.dinner = day.dinner,
                        None => read.push(day),
                    }
                }
                Ok(read)
            }
            answer => days(&answer?, today),
        }
    }

    /// Pose la question, et la repose une fois si Groq demande d'attendre un peu.
    fn patient(&self, text: &str, picture: &str) -> Result<String, ReadError> {
        let body = json!({
            "model": MODEL,
            "messages": [{ "role": "user", "content": [
                { "type": "text", "text": text },
                { "type": "image_url", "image_url": { "url": picture } }
            ]}],
            "reasoning_effort": "none",
            "temperature": 0,
            "max_completion_tokens": MAX_ANSWER,
            "response_format": {
                "type": "json_schema",
                "json_schema": { "name": "menu", "strict": true, "schema": schema() }
            }
        });
        match self.ask(&body) {
            Err(ReadError::Wait(seconds @ ..=PATIENCE)) => {
                std::thread::sleep(Duration::from_secs(seconds + 1));
                self.ask(&body)
            }
            answer => answer,
        }
    }

    fn ask(&self, body: &Value) -> Result<String, ReadError> {
        let other = |text: &str| ReadError::Other(text.into());
        // Aucune redirection : la clé ne part que chez Groq
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(self.api.starts_with("https://"))
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(120)))
            .build()
            .into();
        let mut response = agent
            .post(&self.api)
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|_| other("Impossible de joindre Groq. Vérifie ta connexion internet."))?;
        match response.status().as_u16() {
            200 => {}
            401 | 403 => return Err(ReadError::Key),
            429 => {
                let wait = response.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<f64>().ok());
                return Err(ReadError::Wait(wait.map_or(60, |s| s.ceil() as u64)));
            }
            404 => return Err(other("Le modèle de Groq utilisé par Papillon n'existe plus. Mets l'appli à jour.")),
            413 => return Err(other("Cette image est trop lourde pour Groq.")),
            code => return Err(ReadError::Other(format!("Groq répond par une erreur ({code}). Réessaie plus tard."))),
        }
        let unreadable = || other("Réponse de Groq illisible.");
        let text = response.body_mut().read_to_string().map_err(|_| unreadable())?;
        let answer: Value = serde_json::from_str(&text).map_err(|_| unreadable())?;
        let choice = &answer["choices"][0];
        if choice["finish_reason"] == "length" {
            return Err(ReadError::TooLong);
        }
        choice["message"]["content"].as_str().map(str::to_owned).ok_or_else(unreadable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread::JoinHandle,
    };

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nimage";

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 16).unwrap()
    }

    fn server(head: &'static str, body: String) -> (Reader, JoinHandle<Vec<String>>) {
        answers(vec![(head, body)])
    }

    /// Faux serveur : donne ces réponses l'une après l'autre, et rend les demandes reçues.
    fn answers(all: Vec<(&'static str, String)>) -> (Reader, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}/", listener.local_addr().unwrap());
        let one = move |(head, body): (&str, String)| {
            let (mut stream, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut part = [0; 4096];
            loop {
                let n = stream.read(&mut part).unwrap();
                got.extend_from_slice(&part[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                let Some((top, rest)) = text.split_once("\r\n\r\n") else { continue };
                let size = top.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ")?.parse().ok());
                if n == 0 || size.map_or(rest.ends_with("0\r\n\r\n"), |s: usize| rest.len() >= s) {
                    let length = body.len();
                    write!(stream, "HTTP/1.1 {head}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}")
                        .unwrap();
                    return text;
                }
            }
        };
        let seen = std::thread::spawn(move || all.into_iter().map(one).collect());
        (Reader { key: "gsk_essai".into(), api }, seen)
    }

    fn answer(content: &str, reason: &str) -> String {
        json!({ "choices": [{ "finish_reason": reason, "message": { "content": content } }] }).to_string()
    }

    #[test]
    fn image_envoyee_et_menu_compris() {
        let menu = r#"{"jours":[{"date":"2026-12-16","jour":"Mercredi","dejeuner":[
            {"t":"plat","n":" Quenelles  sauce nantua ","a":"Gluten, œufs, lait"},{"t":"dessert","n":"Paris-Brest","a":""},
            {"t":"plat","n":" ","a":""}],"diner":[]},
            {"date":"2026-12-17","jour":"lundi","dejeuner":[{"t":"plat","n":"Mal lu","a":""}],"diner":[]}]}"#;
        let (reader, seen) = server("200 OK", answer(menu, "stop"));
        let days = reader.read(PNG, today()).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date, today());
        assert_eq!(days[0].summary(), "Quenelles sauce nantua");
        assert_eq!(days[0].lunch[0].allergens, "Gluten, œufs, lait");
        assert_eq!(days[0].lunch[1].course, Course::Dessert);
        let request = seen.join().unwrap().remove(0);
        assert!(request.to_lowercase().contains("authorization: bearer gsk_essai"));
        let body: Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        let url = body["messages"][0]["content"][1]["image_url"]["url"].as_str().unwrap();
        assert_eq!(url, format!("data:image/png;base64,{}", STANDARD.encode(PNG)));
        assert_eq!(body["response_format"]["json_schema"]["strict"], true);
    }

    #[test]
    fn refus_et_attente() {
        let ask = |head, body: String| server(head, body).0.read(PNG, today()).unwrap_err();
        assert_eq!(ask("401 Unauthorized", "{}".into()), ReadError::Key);
        assert_eq!(ask("429 Too Many\r\nRetry-After: 4000.2", "{}".into()), ReadError::Wait(4001));
        assert!(matches!(ask("500 Oups", "{}".into()), ReadError::Other(_)));
        assert!(matches!(ask("200 OK", answer("bonjour", "stop")), ReadError::Other(_)));
        // Une redirection n'emporte pas la clé ailleurs
        assert!(matches!(ask("302 Found\r\nLocation: http://127.0.0.1:1/", String::new()), ReadError::Other(_)));
    }

    #[test]
    fn menu_trop_long_lu_repas_par_repas() {
        let day = |lunch: &str, dinner: &str| {
            let day = format!(r#"{{"date":"2026-12-16","jour":"mercredi","dejeuner":[{lunch}],"diner":[{dinner}]}}"#);
            ("200 OK", answer(&format!(r#"{{"jours":[{day}]}}"#), "stop"))
        };
        let dish = |name: &str| format!(r#"{{"t":"plat","n":"{name}","a":""}}"#);
        let (reader, seen) = answers(vec![
            ("200 OK", answer("{\"jours\":[", "length")),
            ("429 Too Many\r\nRetry-After: 0", "{}".into()),
            day(&dish("Colin"), ""),
            day("", &dish("Gratin")),
        ]);
        let days = reader.read(PNG, today()).unwrap();
        assert_eq!((days[0].lunch[0].name.as_str(), days[0].dinner[0].name.as_str()), ("Colin", "Gratin"));
        assert_eq!((days.len(), seen.join().unwrap().len()), (1, 4));
    }

    #[test]
    fn image_sans_menu() {
        assert_eq!(days(r#"{"jours":[]}"#, today()), Ok(vec![]));
        let old = r#"{"jours":[{"date":"2025-11-26","jour":"mercredi","dejeuner":[{"t":"plat","n":"Colin","a":""}]}]}"#;
        assert_eq!(days(old, today()), Ok(vec![]));
        assert!(days(r#"{"jours":[{"date":"16/12","jour":"mercredi"}]}"#, today()).is_err());
        assert!(Reader::new(String::new()).read(b"GIF89a", today()).is_err());
    }

    #[test]
    fn cle_saisie() {
        assert_eq!(clean_key("  gsk_abcdefghijklmnopqrstuv\n"), Some("gsk_abcdefghijklmnopqrstuv"));
        assert!(clean_key("sk-autre").is_none() && clean_key("gsk_court").is_none());
        assert!(clean_key("gsk_abcdefghijklmnopqrstuv\r\nX: y").is_none());
    }

    /// `PAPILLON_GROQ=… PAPILLON_MENU=image.png cargo test -p papillon-services groq -- --ignored --nocapture`
    #[test]
    #[ignore = "utilise une vraie clé"]
    fn vraie_image() {
        let key = std::env::var("PAPILLON_GROQ").unwrap();
        let picture = std::fs::read(std::env::var("PAPILLON_MENU").unwrap()).unwrap();
        for day in Reader::new(key).read(&picture, chrono::Local::now().date_naive()).unwrap() {
            println!("{day:#?}");
        }
    }
}
