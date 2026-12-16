//! Faux serveur PRONOTE : mêmes règles de chiffrement et de numérotation que le vrai.

use base64::{Engine, engine::general_purpose::STANDARD};
use papillon_pronote::{Cipher, Http, PronoteError, inflate};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

const CHALLENGE: &str = "defi-a-resoudre";

#[derive(Default)]
pub struct State {
    pub order: u32,
    pub cipher: Cipher,
    pub expected: Vec<u8>,
    pub token: String,
    pub pin_ok: bool,
    pub calls: Vec<(String, Value)>,
    pub done: BTreeMap<String, bool>,
    pub threads: Vec<String>,
    pub sent: Vec<String>,
    /// L'élève a été demandé : avant cela, aucun onglet ne répond.
    student: bool,
}

#[derive(Clone)]
pub struct Server {
    pub state: Arc<Mutex<State>>,
    pub page: String,
    pub encrypted: bool,
    pub access: i64,
    /// Le serveur garde les devoirs cochés.
    pub saves: bool,
    pub double_auth: Option<&'static str>,
    /// La page des actualités répond.
    pub news: bool,
    pub pages: BTreeMap<&'static str, String>,
}

impl Server {
    pub fn new(token: &str) -> Self {
        let fixture = |json: &str| -> String {
            let v: Value = serde_json::from_str(json).unwrap();
            let v = v.get("dataSec").unwrap_or(&v);
            v.get("data").unwrap_or(v).to_string()
        };
        Self {
            state: Arc::new(Mutex::new(State {
                token: token.into(),
                threads: vec!["Sortie".into(), "Exposé".into()],
                ..Default::default()
            })),
            page: "<a>PRONOTE 2025.2.8</a><script>Start ({h:'42',a:6,CrA:true,CoA:true})</script>".into(),
            encrypted: true,
            access: 0,
            saves: true,
            double_auth: None,
            news: true,
            pages: BTreeMap::from([
                ("PageEmploiDuTemps", fixture(include_str!("../donnees/timetable.json"))),
                ("DernieresNotes", fixture(include_str!("../donnees/grades.json"))),
                ("PageCahierDeTexte", fixture(include_str!("../donnees/homework.json"))),
            ]),
        }
    }

    fn answer(&self, s: &mut State, name: &str, data: &Value) -> Value {
        match name {
            "FonctionParametres" => {
                s.cipher.iv = STANDARD.decode(data["Uuid"].as_str().unwrap()).unwrap();
                let day = |d: &str| json!({ "_T": 7, "V": d });
                let hours: Vec<_> = (0..20)
                    .map(|i| json!({ "G": i, "L": format!("{}h{:02}", 8 + (i + 1) / 2, (i + 1) % 2 * 30) }))
                    .collect();
                json!({ "identifiantNav": "nav", "General": {
                    "PremierLundi": day("01/09/2025"), "PlacesParJour": 20, "ListeHeuresFin": { "V": hours },
                    "ListePeriodes": [{ "N": "p1", "G": 1, "L": "Trimestre 1", "dateDebut": day("01/09/2025"), "dateFin": day("30/11/2025") }]
                } })
            }
            "Identification" => {
                let secret = s.token.to_lowercase();
                let hash = hex::encode_upper(Sha256::digest(format!("sel{secret}")));
                s.expected = format!("eleve{hash}").into_bytes();
                json!({ "challenge": CHALLENGE, "alea": "sel", "modeCompLog": 1, "modeCompMdp": 1 })
            }
            "Authentification" => {
                let key = Cipher { key: s.expected.clone(), iv: s.cipher.iv.clone() };
                if self.access != 0
                    || key.decrypt(data["challenge"].as_str().unwrap()).as_deref() != Some(CHALLENGE.as_bytes())
                {
                    return json!({ "Acces": if self.access != 0 { self.access } else { 1 } });
                }
                s.token = format!("JETON{}", s.token.len());
                let new = [1u8, 2, 250];
                let mut answer =
                    json!({ "Acces": 0, "cle": key.encrypt(b"1,2,250"), "jetonConnexionAppliMobile": s.token });
                if let Some(actions) = self.double_auth {
                    answer["actionsDoubleAuth"] = json!({ "_T": 26, "V": actions });
                }
                s.cipher.key = new.to_vec();
                answer
            }
            "SecurisationCompteDoubleAuth" => {
                if let Some(pin) = data["codePin"].as_str() {
                    s.pin_ok = s.cipher.decrypt(pin).as_deref() == Some(b"1234");
                }
                match data["action"].as_u64() {
                    Some(0) => json!({ "result": s.pin_ok }),
                    Some(3) => {
                        s.token = "JETON-APRES-VERIFICATION".into();
                        json!({ "jetonConnexionAppliMobile": s.token })
                    }
                    _ => json!({ "dejaConnu": false }),
                }
            }
            "PageActualites" if data["genreRequeteActualite"] == 1 => {
                // L'élément doit revenir entier, avec l'identifiant de cette session
                assert_eq!((&data["actualite"]["N"], &data["actualite"]["L"]), (&json!("a1"), &json!("Forum")));
                json!({ "genreRequeteActualite": 1, "detailsActualite": { "listeQuestions": { "V": [{
                    "texte": { "V": "<p>Le forum est <a href='https://exemple.fr/plan'>ici</a></p>" },
                    "listePiecesJointes": { "V": [{ "G": 1, "L": "plan du forum.pdf", "N": "f#1" }] } }] } } })
            }
            "PageActualites" if self.news => json!({ "listeModesAff": [{ "listeActualites": { "V": [
                { "N": "a1", "L": "Forum", "auteur": "Vie scolaire", "lue": false, "dateDebut": { "V": "14/12/2026" } }
            ] } }] }),
            "ParametresUtilisateur" => json!({
                "ressource": { "N": "e1", "G": 4, "L": "DURAND Camille", "classeDEleve": { "L": "1re 3" },
                    "Etablissement": { "V": { "L": "Lycée" } },
                    "listeOngletsPourPeriodes": { "V": [{ "G": 198, "listePeriodes": { "V": [{ "N": "p1" }] }, "periodeParDefaut": { "V": { "N": "p1" } } }] } },
                "listeOnglets": [{ "G": 1, "Onglet": [{ "G": 16 }, { "G": 88 }, { "G": 198 }, { "G": 8 }, { "G": 131 }] }]
            }),
            "SaisieTAFFaitEleve" => {
                for change in data["listeTAF"].as_array().unwrap() {
                    s.done.insert(change["N"].as_str().unwrap().into(), change["TAFFait"] == true);
                }
                json!({})
            }
            "PageCahierDeTexte" => {
                let mut page: Value = serde_json::from_str(&self.pages[name]).unwrap();
                for item in page["ListeTravauxAFaire"]["V"].as_array_mut().unwrap() {
                    if let Some(done) = s.done.get(item["N"].as_str().unwrap()).filter(|_| self.saves) {
                        item["TAFFait"] = json!(done);
                    }
                }
                page
            }
            "ListeMessagerie" => json!({ "listeMessagerie": { "V": s.threads.iter().map(|t| json!({
                "estUneDiscussion": true, "objet": t, "initiateur": "Mme Moreau", "libelleDate": "lundi",
                "nbNonLus": 1, "listePossessionsMessages": { "V": [{ "N": t }] },
            })).collect::<Vec<_>>() } }),
            "ListeMessages" => {
                let mut messages = vec![json!({ "N": "1", "contenu": { "V": "<p>Bonjour &amp; bienvenue</p>" },
                    "estHTML": true, "date": { "V": "14/12/2026 09:00:00" }, "public_gauche": "Mme Moreau" })];
                messages.extend(s.sent.iter().map(|text| {
                    json!({ "N": "2", "contenu": text,
                    "date": { "V": "15/12/2026 09:00:00" }, "public_gauche": "Moi" })
                }));
                json!({ "listeMessages": { "V": messages }, "messagePourReponse": { "V": { "N": "1" } },
                    "listeBoutons": { "V": [{ "L": "Envoyer à Mme Moreau", "G": 0 }] } })
            }
            "ListeRessourcesPourCommunication" => {
                let name = if data["onglet"]["G"] == 3 { "Mme Moreau" } else { "Vie scolaire" };
                json!({ "listeRessourcesPourCommunication": { "V": [
                    { "N": format!("id-{name}"), "L": name, "avecDiscussion": true,
                      "listeRessources": { "V": [{ "L": "SVT" }] } },
                    { "N": "x", "L": "Injoignable", "avecDiscussion": false },
                ] } })
            }
            "SaisieMessage" => {
                if data["commande"] == "corbeille" {
                    let gone = data["listePossessionsMessages"][0]["N"].as_str().unwrap().to_owned();
                    s.threads.retain(|t| *t != gone);
                } else if let Some(subject) = data["objet"].as_str() {
                    assert_eq!(data["listeDestinataires"][0]["N"], "id-Mme Moreau");
                    s.threads.push(subject.into());
                } else {
                    s.sent.push(data["contenu"].as_str().unwrap().into());
                }
                json!({})
            }
            other => self.pages.get(other).map_or(Value::Null, |p| serde_json::from_str(p).unwrap()),
        }
    }
}

impl Http for Server {
    fn get(&self, url: &str, _: &str) -> Result<String, PronoteError> {
        assert!(url.starts_with("https://demo.fr/pronote/mobile.eleve.html"));
        let mut state = self.state.lock().unwrap();
        let old = std::mem::take(&mut *state);
        *state = State {
            token: old.token,
            done: old.done,
            threads: old.threads,
            sent: old.sent,
            calls: old.calls,
            ..Default::default()
        };
        Ok(self.page.clone())
    }

    fn post(&self, url: &str, body: String) -> Result<String, PronoteError> {
        let s = &mut *self.state.lock().unwrap();
        let body: Value = serde_json::from_str(&body).unwrap();
        s.order += 1;
        let first = s.order == 1;
        let cipher = Cipher { iv: if first { Vec::new() } else { s.cipher.iv.clone() }, ..s.cipher.clone() };
        let number = cipher.encrypt(s.order.to_string().as_bytes());
        assert_eq!(body["no"], number, "numéro d'ordre");
        assert_eq!(url, format!("https://demo.fr/pronote/appelfonction/6/42/{number}"));
        s.order += 1;

        let content = match body["dataSec"].as_str() {
            Some(hexa) if self.encrypted => inflate(&cipher.decrypt(hexa).expect("déchiffrable")).unwrap(),
            Some(_) => panic!("chiffrement inattendu"),
            None => body["dataSec"].to_string(),
        };
        // Le texte compressé par le client est l'écriture hexadécimale du JSON
        let content = if self.encrypted { String::from_utf8(hex::decode(content).unwrap()).unwrap() } else { content };
        let sent: Value = serde_json::from_str(&content).unwrap();
        let name = body["id"].as_str().unwrap().to_owned();
        s.calls.push((name.clone(), sent["data"].clone()));

        let student = name == "ParametresUtilisateur";
        if sent["Signature"].get("onglet").is_some() && !s.student || student && s.student {
            return Ok("<html>Accès refusé</html>".into());
        }
        s.student |= student;

        // La réponse à « Authentification » part encore avec l'ancienne clé
        let before = s.cipher.clone();
        let data = self.answer(s, &name, &sent["data"]);
        if data.is_null() {
            return Ok("<html>Impossible d'afficher la page</html>".into());
        }
        let out = json!({ "data": data }).to_string();
        let key = Cipher { key: before.key, iv: s.cipher.iv.clone() };
        let out =
            if self.encrypted { json!(key.encrypt(&raw_deflate(&out))) } else { serde_json::from_str(&out).unwrap() };
        Ok(json!({ "dataSec": out }).to_string())
    }

    fn download(&self, url: &str) -> Result<Vec<u8>, PronoteError> {
        let path = url.strip_prefix("https://demo.fr/pronote/FichiersExternes/").expect("adresse du fichier");
        let (key, name) = path.split_once('/').unwrap();
        let id = self.state.lock().unwrap().cipher.decrypt(key).expect("déchiffrable avec la clé de la session");
        Ok(format!("{} {name}", String::from_utf8(id).unwrap()).into_bytes())
    }
}

/// Le serveur, lui, compresse directement le texte.
fn raw_deflate(text: &str) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(text.as_bytes()).unwrap();
    e.finish().unwrap()
}
