//! Mise à jour de l'appli : recherche au lancement, bouton, et installation.

use crate::shell::Shell;
use gpui::{prelude::*, *};
use papillon_services::update::{Found, Install, Release};
use papillon_ui::{MEDIUM, Theme, pill, text};
use std::time::Duration;

/// Dernière version installée toute seule, pour ne jamais tourner en rond.
const TRIED: &str = "maj-essayee";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Progress {
    #[default]
    Idle,
    Checking,
    /// Recherche finie, avec ce qu'il faut en dire dans les réglages.
    Checked(SharedString),
    Working(&'static str),
    Failed(SharedString),
}

impl Shell {
    /// Cherche une version plus récente. `asked` : demandé depuis les réglages.
    pub fn check_update(&mut self, asked: bool, cx: &mut Context<Self>) {
        let Some(updater) = self.updater.clone() else { return };
        if matches!(self.progress, Progress::Checking | Progress::Working(_)) {
            return;
        }
        self.progress = Progress::Checking;
        let task = cx.background_spawn(async move { updater.check() });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                let (release, progress) = match found {
                    Ok(Found::New(release)) => {
                        let text = format!("La version {} est disponible.", release.version);
                        (Some(release), Progress::Checked(text.into()))
                    }
                    Ok(Found::UpToDate) => (None, Progress::Checked("Tu as la dernière version.".into())),
                    Ok(Found::Nothing) => {
                        (None, Progress::Checked("Aucune version n'est publiée pour l'instant.".into()))
                    }
                    // Sans réseau au lancement, inutile de déranger : les réglages le diront
                    Err(error) => (None, Progress::Failed(error.into())),
                };
                (this.release, this.progress) = (release, progress);
                if !asked && this.state.settings.auto_update {
                    this.auto_update(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn auto_update(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.release.clone().filter(|r| r.asset.is_some()) else { return };
        let Some(store) = &self.store else { return };
        // Une version qui ne s'installe pas ne doit pas relancer l'appli sans fin
        if store.load::<String>(TRIED).as_ref() == Some(&release.version) {
            return;
        }
        if store.save(TRIED, &release.version).is_ok() {
            self.update_now(true, cx);
        }
    }

    /// Installe la version trouvée, ou ouvre sa page si l'appli ne peut pas le faire elle-même.
    pub fn update_now(&mut self, auto: bool, cx: &mut Context<Self>) {
        let (Some(updater), Some(release)) = (self.updater.clone(), self.release.clone()) else { return };
        let (Some(asset), Some(folder)) = (release.asset, self.folder.as_ref().map(|f| f.join("maj"))) else {
            return cx.open_url(&release.page);
        };
        if matches!(self.progress, Progress::Working(_)) {
            return;
        }
        self.progress = Progress::Working("Téléchargement de la mise à jour…");
        let worker = updater.clone();
        let task = cx.background_spawn(async move {
            let file = worker.download(&asset, &folder)?;
            worker.prepare(&file)?;
            Ok::<_, String>(file)
        });
        cx.spawn(async move |this, cx| {
            let mut file = task.await;
            // Un jeton de connexion ou un message en route doit être arrivé avant de fermer
            loop {
                let ready = this.update(cx, |this, cx| {
                    let Ok(path) = &file else { return true };
                    if this.busy() {
                        this.progress = Progress::Working("Fin des échanges en cours…");
                        cx.notify();
                        return false;
                    }
                    if auto && this.writing(cx) {
                        let text = "La mise à jour attend que tu aies fini d'écrire.";
                        this.progress = Progress::Working(text);
                        cx.notify();
                        return false;
                    }
                    if updater.install() == Install::Windows {
                        match updater.hand_over(path) {
                            Ok(()) => cx.quit(),
                            Err(error) => file = Err(error),
                        }
                    } else {
                        cx.set_restart_path(updater.program().to_owned());
                        cx.restart();
                    }
                    true
                });
                match ready {
                    Ok(false) => cx.background_executor().timer(Duration::from_millis(500)).await,
                    _ => break,
                }
            }
            if let Err(error) = file {
                this.update(cx, |this, cx| {
                    this.notice = Some(format!("Mise à jour impossible. {error}").into());
                    this.progress = Progress::Failed(error.into());
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn busy(&self) -> bool {
        self.syncing() || !self.pushing.is_empty() || self.sync.as_ref().is_some_and(|s| !s.idle())
    }

    /// Un texte ou une connexion serait perdu en fermant l'appli.
    fn writing(&self, cx: &App) -> bool {
        let fields = [&self.reply, &self.letter, &self.subject, &self.task_text];
        self.connection.as_ref().is_some_and(|_| !self.state.accounts.is_empty())
            || fields.into_iter().any(|f| !f.read(cx).text().trim().is_empty())
    }

    /// Bouton affiché dès qu'une version plus récente existe.
    pub(crate) fn update_button(&self, id: &'static str, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Progress::Working(step) = self.progress {
            return Some(text(14.0, MEDIUM).text_color(t.secondary).child(step).into_any_element());
        }
        let Release { version, asset, .. } = self.release.as_ref()?;
        let label = match asset {
            Some(_) => "Mettre à jour".to_owned(),
            None => format!("Télécharger la {version}"),
        };
        let button = pill(id, Some("sparkles"), label, true, t);
        Some(button.on_click(cx.listener(|this, _, _, cx| this.update_now(false, cx))).into_any_element())
    }
}
