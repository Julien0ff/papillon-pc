//! Messages et actualités : ouvrir, répondre, jeter et écrire.

use crate::{shell::Shell, state::Page};
use gpui::{Context, SharedString};
use papillon_core::{
    account::ServiceKind,
    model::{Conversation, Entry, Message, Recipient, Section},
};
use papillon_services::demo;

pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(SharedString),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        if let Load::Ready(value) = self { Some(value) } else { None }
    }
}

/// Conversation affichée.
pub struct Thread {
    pub entry: Entry,
    pub content: Load<Conversation>,
    pub sending: bool,
    /// La mise à la corbeille attend un deuxième clic.
    pub trashing: bool,
}

/// Nouveau message en cours d'écriture.
pub struct Compose {
    pub people: Load<Vec<Recipient>>,
    pub to: Vec<Recipient>,
    pub sending: bool,
}

const KEPT: &str = "Ton texte est gardé. Vérifie dans la conversation avant de le renvoyer.";

impl Shell {
    fn pronote(&self) -> Option<String> {
        self.state.service(ServiceKind::Pronote).map(|s| s.id.clone())
    }

    fn set_thread(&mut self, id: &str, content: Load<Conversation>, cx: &mut Context<Self>) {
        if let Some(thread) = self.thread.as_mut().filter(|t| t.entry.id == id) {
            thread.content = content;
            self.thread_scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    pub fn open_thread(&mut self, entry: Entry, cx: &mut Context<Self>) {
        self.compose = None;
        self.reply.update(cx, |f, cx| f.set_text("", cx));
        let id = entry.id.clone();
        self.thread = Some(Thread { entry: entry.clone(), content: Load::Loading, sending: false, trashing: false });
        let Some(service) = self.pronote() else {
            self.change(cx, |s| s.mark_read(Section::Messages, &id));
            return self.set_thread(&id, Load::Ready(demo::conversation(&entry)), cx);
        };
        let scope = service.clone();
        let action = move |client: &mut papillon_services::Client| client.conversation(&entry, &scope);
        self.act(&service.clone(), cx, action, move |this, result, cx| match result {
            Ok(conversation) => {
                this.change(cx, |s| s.mark_read(Section::Messages, &id));
                this.save_cache(&service);
                this.set_thread(&id, Load::Ready(conversation), cx);
            }
            Err(problem) => this.set_thread(&id, Load::Failed(problem.message.into()), cx),
        });
        cx.notify();
    }

    /// Demande à Pronote le texte de l'actualité affichée : la liste n'en donne souvent que le titre.
    pub fn load_article(&mut self, cx: &mut Context<Self>) {
        if self.state.page != Page::Section(Section::News) {
            return;
        }
        let entries = self.state.entries(Section::News);
        let shown = entries.iter().find(|e| Some(&e.id) == self.reading.as_ref()).or(entries.first());
        let Some(entry) = shown.filter(|e| e.body.is_empty() && e.files.is_empty()) else { return };
        let id = entry.id.clone();
        let Some(service) = self.pronote().filter(|_| self.sync.is_some()) else { return };
        if self.articles.contains_key(&id) {
            return;
        }
        self.articles.insert(id.clone(), Load::Loading);
        let (wanted, scope) = (id.clone(), service.clone());
        let action = move |client: &mut papillon_services::Client| client.article(&wanted, &scope);
        self.act(&service.clone(), cx, action, move |this, result, cx| match result {
            Ok((body, files)) => {
                this.articles.insert(id.clone(), Load::Ready(()));
                this.change(cx, |s| s.set_article(&service, &id, body, files));
                this.save_cache(&service);
            }
            Err(problem) => _ = this.articles.insert(id, Load::Failed(problem.message.into())),
        });
        cx.notify();
    }

    pub fn send_reply(&mut self, cx: &mut Context<Self>) {
        let text = self.reply.read(cx).text().trim().to_owned();
        let service = self.pronote();
        let Some(thread) = self.thread.as_mut().filter(|t| !t.sending && !text.is_empty()) else { return };
        let Load::Ready(Conversation { reply: Some(button), messages }) = &mut thread.content else { return };
        let sent = Message { author: None, text: text.clone(), date: None, files: Vec::new() };
        let Some(service) = service else {
            messages.push(sent);
            self.reply.update(cx, |f, cx| f.set_text("", cx));
            self.thread_scroll.scroll_to_bottom();
            return cx.notify();
        };
        thread.sending = true;
        let (entry, button, id) = (thread.entry.clone(), button.clone(), thread.entry.id.clone());
        let scope = service.clone();
        let action = move |client: &mut papillon_services::Client| {
            client.reply(&entry, &scope, &button, &text)?;
            // Le message est parti : une relecture ratée ne doit pas faire croire le contraire
            Ok(client.conversation(&entry, &scope).ok())
        };
        self.act(&service, cx, action, move |this, result, cx| {
            let Some(thread) = this.thread.as_mut().filter(|t| t.entry.id == id) else {
                if let Err(problem) = result {
                    this.notice = Some(format!("Ta réponse n'est pas partie. {problem}").into());
                }
                return;
            };
            thread.sending = false;
            match result {
                Ok(fresh) => {
                    if let Some(fresh) = fresh {
                        thread.content = Load::Ready(fresh);
                    } else if let Load::Ready(c) = &mut thread.content {
                        c.messages.push(sent);
                    }
                    this.reply.update(cx, |f, cx| f.set_text("", cx));
                    this.thread_scroll.scroll_to_bottom();
                }
                Err(problem) => this.notice = Some(format!("{problem} {KEPT}").into()),
            }
        });
        cx.notify();
    }

    /// Premier clic : demande confirmation. Deuxième : corbeille de Pronote.
    pub fn trash_thread(&mut self, cx: &mut Context<Self>) {
        let service = self.pronote();
        let Some(thread) = self.thread.as_mut().filter(|t| !t.sending) else { return };
        if !std::mem::replace(&mut thread.trashing, true) {
            return cx.notify();
        }
        let entry = thread.entry.clone();
        let Some(service) = service else {
            self.thread = None;
            return self.change(cx, |s| s.hide_message(&entry.id));
        };
        thread.sending = true;
        let (scope, id) = (service.clone(), entry.id.clone());
        let action = move |client: &mut papillon_services::Client| {
            client.trash(&entry, &scope)?;
            Ok(client.threads(&scope).ok())
        };
        self.act(&service.clone(), cx, action, move |this, result, cx| match result {
            Ok(fresh) => {
                this.thread.take_if(|t| t.entry.id == id);
                let old = || this.state.entries(Section::Messages).iter().filter(|e| e.id != id).cloned().collect();
                let messages = fresh.unwrap_or_else(old);
                this.change(cx, |s| s.set_messages(&service, messages));
                this.save_cache(&service);
            }
            Err(problem) => {
                if let Some(thread) = this.thread.as_mut().filter(|t| t.entry.id == id) {
                    (thread.sending, thread.trashing) = (false, false);
                }
                this.notice = Some(format!("La conversation n'a pas été supprimée. {problem}").into());
            }
        });
        cx.notify();
    }

    pub fn start_compose(&mut self, cx: &mut Context<Self>) {
        self.thread = None;
        for field in [&self.search, &self.subject, &self.letter] {
            field.update(cx, |f, cx| f.set_text("", cx));
        }
        let service = self.pronote();
        let people = if service.is_some() { Load::Loading } else { Load::Ready(demo::recipients()) };
        self.compose = Some(Compose { people, to: Vec::new(), sending: false });
        cx.notify();
        let Some(service) = service else { return };
        self.act(
            &service,
            cx,
            |client| client.recipients(),
            |this, result, _| {
                let Some(compose) = &mut this.compose else { return };
                compose.people = match result {
                    Ok(people) if people.is_empty() => {
                        Load::Failed("Ton établissement ne permet d'écrire à personne depuis Pronote.".into())
                    }
                    Ok(people) => Load::Ready(people),
                    Err(problem) => Load::Failed(problem.message.into()),
                };
            },
        );
    }

    /// Ajoute ou retire un destinataire.
    pub fn toggle_recipient(&mut self, person: &Recipient, cx: &mut Context<Self>) {
        let Some(compose) = &mut self.compose else { return };
        match compose.to.iter().position(|p| p == person) {
            Some(i) => drop(compose.to.remove(i)),
            None => {
                compose.to.push(person.clone());
                self.search.update(cx, |f, cx| f.set_text("", cx));
            }
        }
        cx.notify();
    }

    pub fn send_letter(&mut self, cx: &mut Context<Self>) {
        let (subject, text) =
            (self.subject.read(cx).text().trim().to_owned(), self.letter.read(cx).text().trim().to_owned());
        let service = self.pronote();
        let Some(compose) = self.compose.as_mut().filter(|c| !c.sending) else { return };
        if compose.to.is_empty() || subject.is_empty() || text.is_empty() {
            self.notice = Some("Choisis au moins une personne, puis écris un objet et un message.".into());
            return cx.notify();
        }
        let Some(service) = service else {
            self.compose = None;
            self.notice = Some("C'est un compte d'exemple : ton message n'est parti nulle part.".into());
            return cx.notify();
        };
        compose.sending = true;
        let (to, scope) = (compose.to.clone(), service.clone());
        let action = move |client: &mut papillon_services::Client| {
            client.write(&to, &subject, &text)?;
            Ok(client.threads(&scope).ok())
        };
        self.act(&service.clone(), cx, action, move |this, result, cx| match result {
            Ok(fresh) => {
                this.compose = None;
                this.notice = Some("Message envoyé.".into());
                if let Some(messages) = fresh {
                    this.change(cx, |s| s.set_messages(&service, messages));
                    this.save_cache(&service);
                }
            }
            Err(problem) => {
                if let Some(compose) = &mut this.compose {
                    compose.sending = false;
                }
                this.notice = Some(format!("{problem} {KEPT}").into());
            }
        });
        cx.notify();
    }
}
