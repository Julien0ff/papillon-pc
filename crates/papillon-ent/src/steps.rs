//! Étapes de la connexion, décidées à partir des pages ouvertes. Sans fenêtre, donc testable.

use crate::{Outcome, Service};
use papillon_alise::{alise_host, https_host};
use papillon_pronote::base_url;
use serde::Deserialize;

/// Identifiant de l'appli mobile officielle, que Papillon utilise aussi.
const INFO: &str = "InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4";

#[derive(Debug, PartialEq)]
pub enum Action {
    Nothing,
    Load(String),
    Run(String),
    /// Essayer la session d'Alise gardée par la vue web pour ce site.
    TryAlise(String),
    Done(Outcome),
}

enum Step {
    /// L'utilisateur se connecte et cherche son service.
    Portal,
    /// Pronote dit comment préparer la connexion.
    Info {
        base: String,
    },
    /// Pronote donne le jeton.
    Login {
        base: String,
    },
    Alise,
}

pub struct Steps {
    step: Step,
    uuid: String,
    pub start: String,
}

#[derive(Deserialize)]
struct LoginState {
    status: i64,
    login: Option<String>,
    mdp: Option<String>,
}

fn file(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default()
}

/// La page est-elle bien sur ce serveur Pronote ?
fn under(url: &str, base: &str) -> bool {
    url.strip_prefix(base).is_some_and(|rest| rest.starts_with('/'))
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

impl Steps {
    pub fn new(service: &Service, start: &str) -> Self {
        match service {
            Service::Alise => Self { step: Step::Alise, uuid: String::new(), start: start.into() },
            Service::Pronote { device_uuid } => {
                // Une adresse de Pronote mène droit au but, sinon on part du portail
                let pronote = base_url(start).filter(|_| looks_like_pronote(start));
                let (step, start) = match pronote {
                    Some(base) => (Step::Info { base: base.clone() }, format!("{base}/{INFO}")),
                    None => (Step::Portal, start.to_owned()),
                };
                Self { step, uuid: device_uuid.clone(), start }
            }
        }
    }

    pub fn loaded(&mut self, url: &str) -> Action {
        match &self.step {
            Step::Alise => alise_host(url).map_or(Action::Nothing, Action::TryAlise),
            Step::Portal => match (file(url), base_url(url)) {
                ("eleve.html" | "mobile.eleve.html", Some(base)) => {
                    let info = format!("{base}/{INFO}");
                    self.step = Step::Info { base };
                    Action::Load(info)
                }
                ("parent.html" | "mobile.parent.html", Some(_)) => Action::Done(Outcome::Failed(
                    "C'est un compte parent. Papillon PC ne gère que les comptes élève pour l'instant.".into(),
                )),
                _ => Action::Nothing,
            },
            Step::Info { base } => {
                if !under(url, base) || file(url) != "InfoMobileApp.json" {
                    return Action::Nothing;
                }
                let script = INFO_SCRIPT.replace("UUID", &quoted(&self.uuid)).replace("BASE", &quoted(base));
                self.step = Step::Login { base: base.clone() };
                Action::Run(script)
            }
            Step::Login { base } if under(url, base) && file(url) == "mobile.eleve.html" => {
                Action::Run(LOGIN_SCRIPT.replace("UUID", &quoted(&self.uuid)))
            }
            Step::Login { .. } => Action::Nothing,
        }
    }

    /// Message envoyé par une page. N'importe quel site peut en envoyer : seul le Pronote choisi compte.
    pub fn message(&self, page: &str, body: &str) -> Action {
        let Step::Login { base } = &self.step else { return Action::Nothing };
        if !under(page, base) || https_host(page) != https_host(base) {
            return Action::Nothing;
        }
        match serde_json::from_str(body) {
            Ok(LoginState { status: 0, login: Some(username), mdp: Some(token) })
                if !username.is_empty() && !token.is_empty() =>
            {
                Action::Done(Outcome::Pronote { url: base.clone(), username, token })
            }
            // Un refus est expliqué dans la page elle-même, où l'on peut réessayer
            _ => Action::Nothing,
        }
    }

    /// Script présent avant le contenu de chaque page. Il n'agit que sur la page mobile de Pronote.
    pub fn before_content(&self) -> Option<String> {
        (!self.uuid.is_empty()).then(|| BEFORE_SCRIPT.replace("UUID", &quoted(&self.uuid)))
    }
}

/// Le portail d'un ENT passe aussi `base_url` : il faut un indice de plus.
fn looks_like_pronote(url: &str) -> bool {
    let url = url.to_lowercase();
    url.contains("pronote") || url.contains("index-education.net") || url.contains("eleve.html")
}

const INFO_SCRIPT: &str = r#"(function () {
  try {
    var json = JSON.parse(document.body.innerText);
    var later = new Date(new Date().getTime() + 5 * 60 * 1000).toUTCString();
    if (json && json.CAS && json.CAS.jetonCAS) {
      document.cookie = 'appliMobile=; expires=' + new Date(0).toUTCString();
      document.cookie = 'validationAppliMobile=' + json.CAS.jetonCAS + '; expires=' + later;
      document.cookie = 'uuidAppliMobile=' + UUID + '; expires=' + later;
    } else {
      document.cookie = 'appliMobile=1; expires=' + later;
    }
    document.cookie = 'ielang=1036; expires=' + later;
  } catch (e) {}
  location.assign(BASE + '/mobile.eleve.html?fd=1');
})()"#;

const BEFORE_SCRIPT: &str = r#"if (location.pathname.endsWith('/mobile.eleve.html')) {
  window.hookAccesDepuisAppli = function () { this.passerEnModeValidationAppliMobile('', UUID); };
}"#;

const LOGIN_SCRIPT: &str = r#"(function () {
  if (window.papillonAttend) return;
  window.papillonAttend = setInterval(function () {
    var state = window.loginState;
    if (!state) return;
    if (Number(state.status) !== 0) {
      window.loginState = undefined;
      alert(state.message || 'Identifiant ou mot de passe incorrect.');
      return;
    }
    clearInterval(window.papillonAttend);
    window.ipc.postMessage(JSON.stringify({ status: 0, login: state.login, mdp: state.mdp }));
  }, 500);
  try {
    window.GInterface.passerEnModeValidationAppliMobile('', UUID, '', '', '{"model": "random", "platform": "android"}');
  } catch (e) {}
})()"#;

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://0690000a.index-education.net/pronote";
    const STATE: &str = r#"{"status":0,"login":"moi","mdp":"JETON"}"#;

    fn pronote(start: &str) -> Steps {
        Steps::new(&Service::Pronote { device_uuid: "u\"1".into() }, start)
    }

    #[test]
    fn du_portail_au_jeton() {
        let mut s = pronote("https://www.ent.auvergnerhonealpes.fr/");
        assert_eq!(s.loaded("https://www.ent.auvergnerhonealpes.fr/accueil"), Action::Nothing);
        assert_eq!(s.loaded(&format!("{BASE}/eleve.html?identifiant=abc")), Action::Load(format!("{BASE}/{INFO}")));
        // Le message arrive trop tôt : ignoré
        assert_eq!(s.message(&format!("{BASE}/mobile.eleve.html"), STATE), Action::Nothing);
        let Action::Run(script) = s.loaded(&format!("{BASE}/{INFO}")) else { panic!() };
        assert!(script.contains(r#"'uuidAppliMobile=' + "u\"1""#) && script.contains(BASE));
        // L'ENT peut s'intercaler
        assert_eq!(s.loaded("https://cas.exemple.fr/login"), Action::Nothing);
        assert!(matches!(s.loaded(&format!("{BASE}/mobile.eleve.html?fd=1")), Action::Run(_)));
        assert_eq!(
            s.message(&format!("{BASE}/mobile.eleve.html?fd=1"), STATE),
            Action::Done(Outcome::Pronote { url: BASE.into(), username: "moi".into(), token: "JETON".into() })
        );
    }

    #[test]
    fn jeton_d_un_autre_site_refuse() {
        let mut s = pronote(&format!("{BASE}/"));
        assert_eq!(s.start, format!("{BASE}/{INFO}"));
        s.loaded(&format!("{BASE}/{INFO}"));
        for page in [
            "https://exemple.fr/pronote/mobile.eleve.html",
            "https://0690000a.index-education.net/pronote2/mobile.eleve.html",
            "http://0690000a.index-education.net/pronote/mobile.eleve.html",
            "https://0690000a.index-education.net/pronote@exemple.fr/",
        ] {
            assert_eq!(s.message(page, STATE), Action::Nothing, "{page}");
        }
        let page = format!("{BASE}/mobile.eleve.html");
        assert_eq!(s.message(&page, "pas du json"), Action::Nothing);
        assert_eq!(s.message(&page, r#"{"status":0}"#), Action::Nothing);
        assert_eq!(s.message(&page, r#"{"status":1}"#), Action::Nothing);
    }

    #[test]
    fn compte_parent_et_alise() {
        let mut s = pronote("https://www.ent.auvergnerhonealpes.fr/");
        assert!(matches!(s.loaded(&format!("{BASE}/parent.html")), Action::Done(Outcome::Failed(_))));
        let mut s = Steps::new(&Service::Alise, "https://www.ent.auvergnerhonealpes.fr/");
        assert_eq!(s.loaded("https://www.ent.auvergnerhonealpes.fr/"), Action::Nothing);
        let found = Action::TryAlise("webparent.paiementdp.com".into());
        assert_eq!(s.loaded("https://webparent.paiementdp.com/aliIndexClient.php"), found);
        assert_eq!(s.before_content(), None);
    }
}
