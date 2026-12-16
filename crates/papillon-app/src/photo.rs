//! Photo de profil : recadrée en carré, puis copiée dans le dossier de l'appli.

use crate::shell::Shell;
use gpui::{AppContext, Context, PathPromptOptions};
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use std::path::{Path, PathBuf};

const SIZE: u32 = 320;
const KNOWN: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// Carré central, dans le bon sens même si le téléphone a noté une rotation.
pub fn square(source: &Path, target: &Path) -> anyhow::Result<()> {
    let mut reader = ImageReader::open(source)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)?;
    }
    picture.resize_to_fill(SIZE, SIZE, FilterType::Triangle).save(target)?;
    Ok(())
}

impl Shell {
    /// Ouvre le sélecteur de fichiers et rend l'image choisie à `then`.
    pub fn pick_image(
        &self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
    ) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choisir cette image".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = chosen.await;
            this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.into_iter().next() else { return };
                    let extension = path.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
                    if extension.is_some_and(|e| KNOWN.contains(&e.as_str())) {
                        then(this, path, cx);
                    } else {
                        this.notice = Some("Ce fichier n'est pas une image PNG, JPEG, WebP, GIF ou BMP.".into());
                        cx.notify();
                    }
                }
                Ok(Err(error)) => {
                    this.notice = Some(format!("Le sélecteur de fichiers n'a pas pu s'ouvrir. {error}").into());
                    cx.notify();
                }
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    pub fn choose_photo(&mut self, cx: &mut Context<Self>) {
        let account = self.state.account().id.clone();
        self.pick_image(cx, move |this, path, cx| this.set_photo(account, path, cx));
    }

    /// Copie la photo en arrière-plan : la version d'origine peut ensuite être déplacée ou effacée.
    pub fn set_photo(&mut self, account: String, source: PathBuf, cx: &mut Context<Self>) {
        let Some(folder) = &self.folder else { return };
        // Un nom différent à chaque fois, sinon l'ancienne image resterait affichée
        let target = folder.join("photos").join(format!("{}.png", papillon_services::sync::new_id()));
        let saved = target.clone();
        let task = cx.background_spawn(async move { square(&source, &saved) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                // Le compte a pu être retiré pendant la copie
                let known = this.state.accounts.iter().any(|a| a.id == account);
                match result {
                    Ok(()) if known => this.replace_photo(&account, Some(target), cx),
                    Ok(()) => drop(std::fs::remove_file(target)),
                    Err(error) => {
                        this.notice = Some(format!("Cette photo n'a pas pu être lue. {error}").into());
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn replace_photo(&mut self, account: &str, photo: Option<PathBuf>, cx: &mut Context<Self>) {
        let mut old = None;
        self.change(cx, |s| old = std::mem::replace(&mut s.settings.account_mut(account).photo, photo));
        if let Some(old) = old {
            let _ = std::fs::remove_file(old);
        }
    }
}
