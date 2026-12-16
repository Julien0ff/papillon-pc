//! Mises à jour de l'appli, publiées dans les releases GitHub du projet.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const LATEST: &str = "https://api.github.com/repos/Julien0ff/papillon-pc/releases/latest";
/// Seules adresses acceptées pour télécharger et pour ouvrir la page d'une version.
const RELEASES: &str = "https://github.com/Julien0ff/papillon-pc/releases/";
const MAX_FILE: u64 = 300 << 20;

/// Façon dont l'appli a été installée : elle décide de ce que le bouton peut faire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    /// Par l'installateur Windows.
    Windows,
    /// Par `installer.sh`, dans le dossier de l'utilisateur.
    Archive,
    /// Paquet du système, macOS ou compilation : l'appli prévient seulement.
    Manual,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    /// Fichier que l'appli sait installer elle-même.
    pub asset: Option<Asset>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    New(Release),
    UpToDate,
    /// Aucune version publiée que tout le monde peut lire.
    Nothing,
}

/// Accès au réseau, remplacé dans les essais. `None` : la page n'existe pas.
pub trait Web: Send + Sync {
    fn get(&self, url: &str) -> Result<Option<Vec<u8>>, String>;
}

struct Network;

impl Web for Network {
    fn get(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(900)))
            .user_agent("Papillon-PC")
            .build()
            .into();
        match agent.get(url).call() {
            Ok(mut response) => {
                let body = response.body_mut().with_config().limit(MAX_FILE).read_to_vec();
                body.map(Some).map_err(|_| "Le téléchargement s'est interrompu.".into())
            }
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(ureq::Error::StatusCode(code)) => Err(format!("GitHub répond par une erreur ({code}).")),
            Err(_) => Err("Impossible de joindre GitHub. Vérifie ta connexion internet.".into()),
        }
    }
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<AnswerAsset>,
}

#[derive(Deserialize)]
struct AnswerAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

/// `v1.2.3` en nombres. Les versions d'essai, comme `1.2.3-beta`, sont ignorées.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

pub struct Updater {
    web: Box<dyn Web>,
    current: String,
    install: Install,
    program: PathBuf,
    home: PathBuf,
}

impl Updater {
    pub fn new(web: impl Web + 'static, current: &str, program: PathBuf, home: PathBuf) -> Self {
        let install = if cfg!(windows) && program.with_file_name("unins000.exe").is_file() {
            Install::Windows
        } else if cfg!(target_os = "linux") && program == home.join(".local/bin/papillon-pc") {
            Install::Archive
        } else {
            Install::Manual
        };
        Self { web: Box::new(web), current: current.into(), install, program, home }
    }

    /// À créer dès le lancement : le chemin du programme change quand il est remplacé.
    pub fn real(current: &str) -> Option<Self> {
        Some(Self::new(Network, current, std::env::current_exe().ok()?, std::env::home_dir()?))
    }

    pub fn install(&self) -> Install {
        self.install
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn check(&self) -> Result<Found, String> {
        let Some(body) = self.web.get(LATEST)? else { return Ok(Found::Nothing) };
        let answer: Answer = serde_json::from_slice(&body).map_err(|_| "Réponse de GitHub illisible.".to_owned())?;
        let (Some(latest), Some(current)) = (numbers(&answer.tag_name), numbers(&self.current)) else {
            return Ok(Found::UpToDate);
        };
        if latest <= current || !answer.html_url.starts_with(RELEASES) {
            return Ok(Found::UpToDate);
        }
        let wanted = match self.install {
            Install::Windows => Some("-Windows.exe"),
            Install::Archive => Some("-linux-x86_64.tar.gz"),
            Install::Manual => None,
        };
        let asset = answer.assets.into_iter().find(|a| wanted.is_some_and(|end| a.name.ends_with(end)));
        let asset = asset.filter(|a| a.browser_download_url.starts_with(RELEASES)).and_then(|a| {
            let sha256 = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
            Some(Asset { url: a.browser_download_url, sha256 })
        });
        let [a, b, c] = latest;
        Ok(Found::New(Release { version: format!("{a}.{b}.{c}"), page: answer.html_url, asset }))
    }

    /// Télécharge le fichier dans `folder`, vidé d'abord, et vérifie son empreinte.
    pub fn download(&self, asset: &Asset, folder: &Path) -> Result<PathBuf, String> {
        let bytes = self.web.get(&asset.url)?.ok_or("Cette version n'est plus en ligne.")?;
        let found: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if found != asset.sha256 {
            return Err("Le fichier reçu est abîmé : il n'a pas été installé.".into());
        }
        let write = || {
            if folder.exists() {
                std::fs::remove_dir_all(folder)?;
            }
            std::fs::create_dir_all(folder)?;
            let name = if self.install == Install::Windows { "installateur.exe" } else { "papillon-pc.tar.gz" };
            let path = folder.join(name);
            std::fs::write(&path, bytes)?;
            Ok(path)
        };
        write().map_err(|e: std::io::Error| format!("Mise à jour non enregistrée. {e}"))
    }

    /// Remplace le programme, là où c'est possible pendant qu'il tourne.
    pub fn prepare(&self, file: &Path) -> Result<(), String> {
        if self.install != Install::Archive {
            return Ok(());
        }
        let folder = file.with_file_name("contenu");
        let run = |command: &mut Command| match command.output() {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) => {
                let detail = String::from_utf8_lossy(&output.stderr);
                Err(format!("L'installation a échoué. {}", detail.lines().last().unwrap_or_default()))
            }
            Err(error) => Err(format!("L'installation a échoué. {error}")),
        };
        std::fs::create_dir_all(&folder).map_err(|e| format!("L'installation a échoué. {e}"))?;
        run(Command::new("tar").arg("-xzf").arg(file).arg("-C").arg(&folder).arg("--strip-components=1"))?;
        run(Command::new("sh").arg(folder.join("installer.sh")).env("HOME", &self.home))
    }

    /// Sous Windows, lance l'installateur, qui rouvrira l'appli. Elle doit se fermer juste après.
    pub fn hand_over(&self, file: &Path) -> Result<(), String> {
        let arguments = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/RELANCE=1"];
        let started = Command::new(file).args(arguments).spawn();
        started.map(drop).map_err(|error| format!("L'installateur ne s'est pas lancé. {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Fake(HashMap<String, Vec<u8>>);

    impl Web for Fake {
        fn get(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
            Ok(self.0.get(url).cloned())
        }
    }

    fn updater(tag: &str, files: &[(&str, &str, &[u8], &str)], home: &Path) -> Updater {
        let mut pages = HashMap::new();
        let assets: Vec<_> = files
            .iter()
            .map(|(name, base, bytes, digest)| {
                let url = format!("{base}{name}");
                pages.insert(url.clone(), bytes.to_vec());
                serde_json::json!({ "name": name, "browser_download_url": url, "digest": digest })
            })
            .collect();
        let page = format!("{RELEASES}tag/{tag}");
        let answer = serde_json::json!({ "tag_name": tag, "html_url": page, "assets": assets });
        pages.insert(LATEST.into(), answer.to_string().into_bytes());
        Updater::new(Fake(pages), "0.2.0", home.join(".local/bin/papillon-pc"), home.into())
    }

    #[test]
    fn seules_les_versions_plus_recentes_comptent() {
        let home = Path::new("/maison");
        for old in ["v0.2.0", "v0.1.9", "0.2.0", "v0.3.0-beta", "v1", "rien", "v0.3.0.1"] {
            assert_eq!(updater(old, &[], home).check(), Ok(Found::UpToDate), "{old}");
        }
        for new in ["v0.2.1", "v0.10.0", "1.0.0"] {
            assert!(matches!(updater(new, &[], home).check(), Ok(Found::New(_))), "{new}");
        }
        let none = Updater::new(Fake(HashMap::new()), "0.2.0", "/usr/bin/papillon-pc".into(), home.into());
        assert_eq!((none.check(), none.install()), (Ok(Found::Nothing), Install::Manual));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn fichier_abime_ou_venu_d_ailleurs_refuse() {
        let dir = tempfile::tempdir().unwrap();
        let name = "papillon-pc-0.3.0-linux-x86_64.tar.gz";
        let base = format!("{RELEASES}download/v0.3.0/");
        let asset = |base: &str, digest: &str| {
            let updater = updater("v0.3.0", &[(name, base, b"abc", digest)], dir.path());
            let Ok(Found::New(release)) = updater.check() else { panic!("version attendue") };
            (updater, release.asset)
        };
        assert_eq!(asset("https://exemple.fr/", "sha256:00").1, None);
        assert_eq!(asset(&base, "").1, None, "sans empreinte, rien n'est installé");
        let folder = dir.path().join("maj");
        let (bad, found) = asset(&base, "sha256:00");
        assert!(bad.download(&found.unwrap(), &folder).unwrap_err().contains("abîmé"));
        assert!(!folder.exists());
        let abc = "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let (good, found) = asset(&base, abc);
        assert_eq!(std::fs::read(good.download(&found.unwrap(), &folder).unwrap()).unwrap(), b"abc");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn archive_installee_dans_le_dossier_personnel() {
        let dir = tempfile::tempdir().unwrap();
        let (home, source) = (dir.path().join("ma maison"), dir.path().join("papillon-pc-0.3.0"));
        std::fs::create_dir_all(&source).unwrap();
        let file = dir.path().join("papillon-pc.tar.gz");
        let pack = |script: &str| {
            std::fs::write(source.join("installer.sh"), script).unwrap();
            let mut tar = Command::new("tar");
            tar.arg("-czf").arg(&file).arg("-C").arg(dir.path()).arg("papillon-pc-0.3.0");
            assert!(tar.status().unwrap().success());
        };
        let updater = updater("v0.3.0", &[], &home);
        assert_eq!(updater.install(), Install::Archive);
        pack("mkdir -p \"$HOME/.local/bin\" && echo neuf > \"$HOME/.local/bin/papillon-pc\"");
        updater.prepare(&file).unwrap();
        assert_eq!(std::fs::read_to_string(updater.program()).unwrap(), "neuf\n");
        pack("echo 'disque plein' >&2; exit 1");
        assert!(updater.prepare(&file).unwrap_err().contains("disque plein"));
    }
}
