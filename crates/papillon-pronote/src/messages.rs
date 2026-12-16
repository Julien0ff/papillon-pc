//! Conversations : lecture, réponse, corbeille et nouveau message.
//!
//! Les identifiants de PRONOTE changent à chaque connexion. Une conversation est donc retrouvée par son contenu,
//! et rien n'est envoyé si deux conversations ou deux personnes peuvent correspondre.

use crate::{
    Client, PronoteError,
    data::{attachments, files, tab::MESSAGES},
    value::{date, inner, list, text},
};
use papillon_core::{
    html::{hidden_links, plain},
    model::{Conversation, Entry, File, Message, Recipient, stable_id},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const TEACHER: u32 = 3;
const STAFF: u32 = 34;
/// Identifiant provisoire d'un brouillon créé par l'envoi.
const NEW_DRAFT: i32 = -1001;

/// Genre du dossier « Corbeille ».
const TRASH: u64 = 5;

/// Conversations, sauf celles qui sont à la corbeille.
fn discussions(page: &Value) -> impl Iterator<Item = &Value> {
    let bins: Vec<&Value> =
        list(&page["listeEtiquettes"]).iter().filter(|f| f["G"] == TRASH).map(|f| &f["N"]).collect();
    list(&page["listeMessagerie"]).iter().filter(move |m| {
        let trashed = list(&m["listeEtiquettes"]).iter().any(|f| f["G"] == TRASH || bins.contains(&&f["N"]));
        m["estUneDiscussion"] == true && m["profondeur"].as_u64().unwrap_or(0) == 0 && !trashed
    })
}

pub(crate) fn threads(page: &Value, service: &str) -> Vec<Entry> {
    let mut seen = BTreeMap::<String, u32>::new();
    discussions(page)
        .map(|m| {
            let people = text(&m["initiateur"]).or_else(|| text(&m["public"])).unwrap_or_default();
            let title = text(&m["objet"]).unwrap_or_else(|| "Sans objet".into());
            let mut id = stable_id(service, "message", &[&title, &people]);
            let copies = seen.entry(id.clone()).or_default();
            *copies += 1;
            if *copies > 1 {
                id += &format!("-{copies}");
            }
            Entry {
                id,
                title,
                body: people,
                trailing: text(&m["libelleDate"]).unwrap_or_default(),
                unread: m["nbNonLus"].as_u64().unwrap_or(0),
                ..Default::default()
            }
        })
        .collect()
}

/// Conversation qui correspond à `entry`, seulement s'il n'y en a qu'une.
fn find<'a>(page: &'a Value, entry: &Entry, service: &str) -> Result<&'a Value, PronoteError> {
    let same = |(_, e): &(&Value, Entry)| e.title == entry.title && e.body == entry.body;
    let mut found: Vec<(&Value, Entry)> = discussions(page).zip(threads(page, service)).filter(same).collect();
    if found.len() > 1 {
        found.retain(|(_, e)| e.trailing == entry.trailing);
    }
    match found.as_slice() {
        [(thread, _)] => Ok(thread),
        [] => Err(PronoteError::ThreadGone),
        _ => Err(PronoteError::Ambiguous),
    }
}

/// Messages envoyés, du plus ancien au plus récent.
fn sent(page: &Value) -> Vec<&Value> {
    let draft = |m: &Value| m.get("brouillon").is_some_and(|b| !b.is_null() && b != false);
    let mut messages: Vec<&Value> = list(&page["listeMessages"]).iter().filter(|m| !draft(m)).collect();
    messages.sort_by_key(|m| date(&m["date"]));
    messages
}

fn conversation(page: &Value) -> Conversation {
    let messages = sent(page)
        .into_iter()
        .map(|m| {
            let content = inner(&m["contenu"]).as_str().unwrap_or_default();
            let mut files = files(&m["listeDocumentsJoints"]);
            if m["estHTML"] == true {
                files.extend(hidden_links(content));
            }
            Message {
                author: text(&m["public_gauche"]).filter(|name| name != "Moi"),
                text: if m["estHTML"] == true { plain(content) } else { content.trim().to_owned() },
                date: date(&m["date"]),
                files,
            }
        })
        .collect();
    Conversation { messages, reply: send_button(page).map(|(label, _)| label) }
}

/// Bouton « Envoyer… » proposé par l'établissement, avec son numéro.
fn send_button(page: &Value) -> Option<(String, Value)> {
    list(&page["listeBoutons"]).iter().find_map(|b| {
        let label = text(&b["L"]).filter(|l| l.starts_with("Envoyer"))?;
        Some((label, b["G"].clone()))
    })
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>")
}

impl Client {
    pub(crate) fn threads_page(&self) -> Result<Value, PronoteError> {
        let all = json!({ "avecLu": true, "avecMessage": true, "possessionMessageDiscussionUnique": null });
        self.session.call("ListeMessagerie", Some(MESSAGES), all)
    }

    fn messages_page(&self, thread: &Value) -> Result<Value, PronoteError> {
        let body = json!({
            "listePossessionsMessages": inner(&thread["listePossessionsMessages"]),
            "marquerCommeLu": true,
            "nbMessagesVus": 0,
        });
        self.session.call("ListeMessages", Some(MESSAGES), body)
    }

    fn content(&self, text: &str) -> Value {
        if self.student.rich_messages { json!({ "_T": 21, "V": escaped(text) }) } else { json!(text) }
    }

    pub fn threads(&mut self, service: &str) -> Result<Vec<Entry>, PronoteError> {
        self.student()?;
        Ok(threads(&self.threads_page()?, service))
    }

    /// Lit une conversation, et la marque comme lue.
    pub fn conversation(&mut self, entry: &Entry, service: &str) -> Result<Conversation, PronoteError> {
        self.student()?;
        let page = self.threads_page()?;
        Ok(conversation(&self.messages_page(find(&page, entry, service)?)?))
    }

    /// Fichiers d'une conversation, message par message, sans les liens.
    pub(crate) fn message_files(
        &self,
        entry: &Entry,
        service: &str,
    ) -> Result<Vec<(File, Option<String>)>, PronoteError> {
        let threads = self.threads_page()?;
        let page = self.messages_page(find(&threads, entry, service)?)?;
        let all = sent(&page).into_iter().flat_map(|m| attachments(&m["listeDocumentsJoints"]));
        Ok(all.filter(|(file, _)| file.url.is_none()).collect())
    }

    /// Envoie une réponse. `button` est le bouton montré à l'utilisateur : s'il a changé, rien ne part.
    pub fn reply(&mut self, entry: &Entry, service: &str, button: &str, answer: &str) -> Result<(), PronoteError> {
        self.student()?;
        let threads = self.threads_page()?;
        let page = self.messages_page(find(&threads, entry, service)?)?;
        let Some((_, action)) = send_button(&page).filter(|(label, _)| label == button) else {
            return Err(PronoteError::AccessDenied);
        };
        let source = text(&inner(&page["messagePourReponse"])["N"]).ok_or(PronoteError::Protocol("réponse"))?;
        let body = json!({
            "contenu": self.content(answer),
            "bouton": { "N": 0, "G": action },
            "brouillon": { "N": NEW_DRAFT, "E": 1 },
            "genreDiscussion": 0,
            "messagePourReponse": { "G": 0, "N": source },
            "listeFichiers": [],
        });
        self.session.call("SaisieMessage", Some(MESSAGES), body).map(drop)
    }

    /// Met une conversation à la corbeille de Pronote, d'où elle peut être restaurée.
    pub fn trash(&mut self, entry: &Entry, service: &str) -> Result<(), PronoteError> {
        self.student()?;
        let page = self.threads_page()?;
        let thread = find(&page, entry, service)?;
        let possessions = inner(&thread["listePossessionsMessages"]);
        if list(possessions).is_empty() {
            return Err(PronoteError::Protocol("conversation"));
        }
        let body = json!({ "commande": "corbeille", "listePossessionsMessages": possessions });
        self.session.call("SaisieMessage", Some(MESSAGES), body).map(drop)
    }

    /// Professeurs et personnels à qui l'on peut écrire, avec leur identifiant de session.
    fn people(&mut self) -> Result<Vec<(Recipient, Value)>, PronoteError> {
        self.student()?;
        let me = json!({ "G": self.student.kind, "L": self.student.name, "N": self.student.id });
        let (mut out, mut refused) = (Vec::new(), 0);
        for kind in [TEACHER, STAFF] {
            let body = json!({ "filtreElement": me, "onglet": { "N": 0, "G": kind } });
            let page = match self.session.call("ListeRessourcesPourCommunication", Some(MESSAGES), body) {
                // Certains établissements n'ouvrent que les professeurs, ou que le personnel
                Err(PronoteError::AccessDenied) => {
                    refused += 1;
                    continue;
                }
                page => page?,
            };
            out.extend(list(&page["listeRessourcesPourCommunication"]).iter().filter_map(|r| {
                (r["avecDiscussion"] == true).then_some(())?;
                let subjects = list(&r["listeRessources"]).iter().filter(|s| s["estUneSousMatiere"] != true);
                let mut detail: Vec<String> = subjects.filter_map(|s| text(&s["L"])).collect();
                detail.extend(text(&inner(&r["fonction"])["L"]));
                detail.dedup();
                let person = Recipient { kind, name: text(&r["L"])?, detail: detail.join(", ") };
                Some((person, r["N"].clone()))
            }));
        }
        if refused == 2 { Err(PronoteError::AccessDenied) } else { Ok(out) }
    }

    pub fn recipients(&mut self) -> Result<Vec<Recipient>, PronoteError> {
        Ok(self.people()?.into_iter().map(|(person, _)| person).collect())
    }

    /// Commence une conversation avec ces personnes.
    pub fn write(&mut self, to: &[Recipient], subject: &str, message: &str) -> Result<(), PronoteError> {
        let people = self.people()?;
        let mut recipients = Vec::new();
        for person in to {
            let same: Vec<&Value> = people.iter().filter(|(p, _)| p == person).map(|(_, n)| n).collect();
            let [id] = same.as_slice() else { return Err(PronoteError::Ambiguous) };
            recipients.push(json!({ "E": 2, "G": person.kind, "N": id }));
        }
        if recipients.is_empty() {
            return Err(PronoteError::Protocol("destinataires"));
        }
        let body = json!({
            "contenu": self.content(message),
            "objet": subject,
            "estCreationCarnetLiaison": false,
            "listeFichiers": [],
            "listeDestinataires": recipients,
        });
        self.session.call("SaisieMessage", Some(MESSAGES), body).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(subject: &str, who: &str, when: &str, n: &str) -> Value {
        json!({ "estUneDiscussion": true, "objet": subject, "initiateur": who, "libelleDate": when,
            "listePossessionsMessages": { "V": [{ "N": n }] } })
    }

    #[test]
    fn jamais_la_mauvaise_conversation() {
        let page = json!({ "listeMessagerie": { "V": [
            thread("Sortie", "Mme A", "lundi", "1"), thread("Sortie", "Mme A", "mardi", "2"),
            thread("Devoir", "M. B", "lundi", "3"),
        ] } });
        let all = threads(&page, "p");
        let found = |e: &Entry, page| find(page, e, "p").map(|t| t["listePossessionsMessages"]["V"][0]["N"].clone());
        assert_eq!(found(&all[0], &page), Ok(json!("1")));
        assert_eq!(found(&all[1], &page), Ok(json!("2")));
        // La date d'une conversation unique peut changer sans la perdre
        let newer = Entry { trailing: "hier".into(), ..all[2].clone() };
        assert_eq!(found(&newer, &page), Ok(json!("3")));
        let twin = json!({ "listeMessagerie": { "V": [
            thread("Sortie", "Mme A", "lundi", "1"), thread("Sortie", "Mme A", "lundi", "2"),
        ] } });
        assert_eq!(found(&all[0], &twin), Err(PronoteError::Ambiguous));
        assert_eq!(found(&all[2], &twin), Err(PronoteError::ThreadGone));
    }

    #[test]
    fn corbeille_cachee() {
        let mut gone = thread("Vieux", "Mme A", "lundi", "1");
        gone["listeEtiquettes"] = json!({ "V": [{ "N": "dossier" }] });
        let page = json!({ "listeEtiquettes": { "V": [{ "N": "dossier", "G": 5 }, { "N": "autre", "G": 7 }] },
            "listeMessagerie": { "V": [gone, thread("Neuf", "Mme A", "mardi", "2")] } });
        let titles: Vec<_> = threads(&page, "p").into_iter().map(|e| e.title).collect();
        assert_eq!(titles, ["Neuf"]);
    }

    #[test]
    fn texte_envoye_sans_balise() {
        assert_eq!(escaped("a < b & c\nd"), "a &lt; b &amp; c<br>d");
    }
}
