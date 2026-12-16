//! Connexion par l'ENT, dans une fenêtre web à part.
//!
//! La fenêtre est un autre processus : l'appli se relance avec [`ARGUMENT`]. GPUI et la vue web ont chacun
//! besoin de leur propre boucle d'événements. Les demandes et les résultats passent par l'entrée et la sortie
//! standard, jamais par les arguments, que les autres programmes peuvent lire.

mod steps;
mod window;

pub use window::show;

use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

pub const ENT_AURA: &str = "https://www.ent.auvergnerhonealpes.fr/";
pub const ARGUMENT: &str = "--fenetre-ent";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub service: Service,
    /// Portail de l'ENT, ou adresse du Pronote de l'établissement.
    pub start: String,
    /// Dossier où garder la session de l'ENT. Sans lui, tout est oublié à la fermeture.
    pub keep_session: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Service {
    Pronote { device_uuid: String },
    Alise,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Pronote { url: String, username: String, token: String },
    Alise { host: String, session: String },
    Cancelled,
    Failed(String),
}

impl std::fmt::Debug for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Outcome::Pronote { .. } => "Pronote(…)",
            Outcome::Alise { .. } => "Alise(…)",
            Outcome::Cancelled => "Cancelled",
            Outcome::Failed(_) => "Failed(…)",
        })
    }
}

pub struct EntWindow {
    child: Child,
    output: BufReader<ChildStdout>,
}

/// Ferme la fenêtre quand il est détruit, même si l'appli s'arrête brutalement.
pub struct Closer(#[allow(dead_code)] ChildStdin);

impl EntWindow {
    pub fn open(program: &Path, request: &Request) -> io::Result<(Self, Closer)> {
        let mut command = Command::new(program);
        command.arg(ARGUMENT);
        Self::start(command, request)
    }

    fn start(mut command: Command, request: &Request) -> io::Result<(Self, Closer)> {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let missing = || io::Error::other("fenêtre sans entrée ni sortie");
        let mut input = child.stdin.take().ok_or_else(missing)?;
        let output = BufReader::new(child.stdout.take().ok_or_else(missing)?);
        // Une fenêtre morte avant d'avoir lu sa demande se voit dans `wait`
        let _ = writeln!(input, "{}", serde_json::to_string(request)?);
        Ok((Self { child, output }, Closer(input)))
    }

    /// Attend la fin de la connexion. À appeler hors du fil de l'interface.
    pub fn wait(mut self) -> Outcome {
        // La vue web peut écrire ses propres messages : seule la dernière ligne lisible compte
        let lines = self.output.by_ref().lines().map_while(Result::ok);
        let outcome = lines.filter_map(|line| serde_json::from_str(&line).ok()).last();
        let status = self.child.wait();
        outcome.unwrap_or_else(|| match status {
            Ok(status) if status.success() => Outcome::Cancelled,
            _ => Outcome::Failed("La fenêtre de connexion s'est arrêtée toute seule.".into()),
        })
    }
}

use io::Read as _;

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request { service: Service::Pronote { device_uuid: "u".into() }, start: ENT_AURA.into(), keep_session: None }
    }

    #[test]
    fn rien_de_secret_dans_les_journaux() {
        let outcome = Outcome::Pronote { url: "https://a.fr".into(), username: "moi".into(), token: "JETON".into() };
        assert_eq!(format!("{outcome:?}"), "Pronote(…)");
        assert_eq!(format!("{:?}", Outcome::Alise { host: "h".into(), session: "S".into() }), "Alise(…)");
        assert_eq!(serde_json::from_str::<Outcome>(&serde_json::to_string(&outcome).unwrap()).unwrap(), outcome);
    }

    #[cfg(unix)]
    fn run(script: &str) -> Outcome {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        let (window, _closer) = EntWindow::start(command, &request()).unwrap();
        window.wait()
    }

    #[test]
    #[cfg(unix)]
    fn resultat_de_la_fenetre() {
        assert_eq!(run(r#"read r; echo bruit; echo '{"Failed":"x"}'; echo fin"#), Outcome::Failed("x".into()));
        assert_eq!(run("read r"), Outcome::Cancelled);
        assert!(matches!(run("exit 3"), Outcome::Failed(_)));
        assert!(matches!(run("kill -9 $$"), Outcome::Failed(_)));
    }

    #[test]
    #[cfg(unix)]
    fn fermer_arrete_la_fenetre() {
        let mut command = Command::new("sh");
        command.args(["-c", "cat > /dev/null"]);
        let (window, closer) = EntWindow::start(command, &request()).unwrap();
        drop(closer);
        assert_eq!(window.wait(), Outcome::Cancelled);
    }
}
