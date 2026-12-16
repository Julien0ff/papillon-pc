//! Ouverture des liens et des pièces jointes.

use crate::shell::Shell;
use gpui::{AppContext, Context};
use papillon_core::{
    account::ServiceKind,
    links,
    model::{File, Origin},
};
use std::{
    io,
    path::{Path, PathBuf},
};

/// Documents qu'on peut ouvrir sans risque. Les autres fichiers sont seulement montrés dans leur dossier.
const DOCUMENTS: [&str; 24] = [
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "txt", "csv", "odt", "ods", "odp", "odg", "docx", "xlsx",
    "pptx", "doc", "xls", "ppt", "mp3", "m4a", "ogg", "mp4", "epub",
];

/// Nom sans dossier ni caractère refusé par un système.
fn clean_name(name: &str) -> String {
    let safe = |c: char| {
        if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }
    };
    let name: String = name.chars().map(safe).collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let (stem, extension) = name.rsplit_once('.').map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    let stem: String = stem.chars().take(100).collect();
    let extension: String = extension.chars().take(12).collect();
    if stem.is_empty() { format!("Pièce jointe{extension}") } else { stem + &extension }
}

/// Enregistre sans jamais remplacer un autre fichier. Le même déjà téléchargé est réutilisé.
pub fn save(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let name = clean_name(name);
    let (stem, extension) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(s, e)| (s, format!(".{e}")));
    for n in 1..1000 {
        let path = folder.join(if n == 1 { name.clone() } else { format!("{stem} ({n}){extension}") });
        match std::fs::File::create_new(&path) {
            Ok(mut file) => return io::Write::write_all(&mut file, bytes).map(|()| path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if std::fs::read(&path).is_ok_and(|old| old == bytes) {
                    return Ok(path);
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn is_document(path: &Path) -> bool {
    let extension = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    extension.is_some_and(|e| DOCUMENTS.contains(&e.as_str()))
}

impl Shell {
    /// Ouvre un lien dans le navigateur, ou télécharge puis ouvre une pièce jointe.
    pub fn open_file(&mut self, origin: Origin, index: usize, file: &File, cx: &mut Context<Self>) {
        if let Some(url) = &file.url {
            // Les données enregistrées sont revérifiées : seul un site peut être ouvert
            if let Some(url) = links::web_url(url) {
                cx.open_url(&url);
            }
            return;
        }
        let Some(service) = self.state.service(ServiceKind::Pronote).map(|s| s.id.clone()) else {
            self.notice = Some("C'est un compte d'exemple : ce fichier n'existe pas vraiment.".into());
            return cx.notify();
        };
        let Some(folder) = self.downloads.clone() else { return };
        let (name, today) = (file.name.clone(), self.state.today());
        let waiting = format!("Téléchargement de « {name} »…");
        self.notice = Some(waiting.clone().into());
        let (scope, wanted) = (service.clone(), name.clone());
        let action =
            move |client: &mut papillon_services::Client| client.file(&origin, (index, &wanted), &scope, today);
        self.act(&service, cx, action, move |this, result, cx| {
            let bytes = match result {
                Ok(bytes) => bytes,
                Err(problem) => {
                    this.notice = Some(format!("« {name} » n'a pas pu être ouvert. {problem}").into());
                    return;
                }
            };
            let task = cx.background_spawn(async move { save(&folder, &name, &bytes) });
            cx.spawn(async move |this, cx| {
                let saved = task.await;
                this.update(cx, |this, cx| {
                    let done = this.notice.as_ref().is_some_and(|n| *n == waiting);
                    match saved {
                        Ok(path) if is_document(&path) => {
                            if done {
                                this.notice = None;
                            }
                            cx.open_with_system(&path);
                        }
                        Ok(path) => {
                            this.notice = Some("Fichier enregistré. Vérifie d'où il vient avant de l'ouvrir.".into());
                            cx.reveal_path(&path);
                        }
                        Err(error) => {
                            this.notice = Some(format!("Ce fichier n'a pas pu être enregistré. {error}").into())
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{clean_name, is_document, save};
    use std::path::Path;

    #[test]
    fn noms_sans_danger() {
        assert_eq!(clean_name("../../.bashrc"), "-..-.bashrc");
        assert_eq!(clean_name("C:\\a?.pdf"), "C--a-.pdf");
        assert_eq!(clean_name(" .. "), "Pièce jointe");
        assert!(clean_name(&format!("{}.pdf", "é".repeat(400))).len() < 250);
        assert!(
            is_document(Path::new("a.PDF")) && !is_document(Path::new("a.pdf.exe")) && !is_document(Path::new("a"))
        );
    }

    #[test]
    fn aucun_fichier_remplace() {
        let dir = tempfile::tempdir().unwrap();
        let first = save(dir.path(), "cours.pdf", b"un").unwrap();
        assert_eq!(save(dir.path(), "cours.pdf", b"un").unwrap(), first);
        let second = save(dir.path(), "cours.pdf", b"deux").unwrap();
        assert_eq!(second.file_name().unwrap(), "cours (2).pdf");
        assert_eq!(std::fs::read(first).unwrap(), b"un");
    }
}
