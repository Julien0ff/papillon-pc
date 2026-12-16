//! Menu de la cantine publié en PDF ou en image sur le site d'un établissement.

use papillon_core::{html, links, model::File};
use std::time::Duration;

const MAX_PAGE: u64 = 8 << 20;
const MAX_PICTURE: u64 = 12 << 20;
/// En pixels. Les logos et les icônes du site sont plus petits.
const SMALLEST_MENU: u32 = 400;
/// Mots qui annoncent un menu, dans le nom du lien ou du fichier.
const HINTS: [&str; 5] = ["menu", "restauration", "cantine", "self", "repas"];

fn ends_with(url: &str, extensions: &[&str]) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
    extensions.iter().any(|e| path.ends_with(e))
}

fn is_pdf(url: &str) -> bool {
    ends_with(url, &[".pdf"])
}

pub fn is_picture(url: &str) -> bool {
    ends_with(url, &[".png", ".jpg", ".jpeg", ".webp"])
}

/// Images de la page qui peuvent être un menu : celles qu'un clic agrandit, sinon les grandes.
fn pictures(base: &url::Url, html: &str) -> Vec<File> {
    let full = |addresses: Vec<String>| {
        let mut found: Vec<String> = Vec::new();
        for address in addresses {
            let Some(url) = base.join(address.trim()).ok().and_then(|u| links::web_url(u.as_str())) else { continue };
            if is_picture(&url) && !found.contains(&url) {
                found.push(url);
            }
        }
        found
    };
    let mut found = full(html::anchors(html).into_iter().map(|(_, address)| address).collect());
    if found.is_empty() {
        found = full(html::pictures(html, SMALLEST_MENU));
    }
    let several = found.len() > 1;
    let name = |i: usize| if several { format!("Image {} du menu", i + 1) } else { "Image du menu".into() };
    found.into_iter().enumerate().map(|(i, url)| File { name: name(i), url: Some(url) }).collect()
}

/// PDF de la page, dans leur ordre. S'il y en a qui parlent de menu, seulement ceux-là. Sinon, aussi ses images.
fn documents(page: &str, html: &str) -> Vec<File> {
    let Ok(base) = url::Url::parse(page) else { return Vec::new() };
    let mut found: Vec<File> = Vec::new();
    for (label, address) in html::anchors(html) {
        let Some(url) = base.join(address.trim()).ok().and_then(|u| links::web_url(u.as_str())) else { continue };
        if !is_pdf(&url) || found.iter().any(|f| f.url.as_ref() == Some(&url)) {
            continue;
        }
        let file = url.split(['?', '#']).next().and_then(|u| u.rsplit('/').next()).unwrap_or_default().to_owned();
        found.push(File { name: if label.is_empty() { file } else { label }, url: Some(url) });
    }
    let about_food = |f: &File| {
        let words = format!("{} {}", f.name, f.url.as_deref().unwrap_or_default()).to_lowercase();
        HINTS.iter().any(|hint| words.contains(hint))
    };
    if found.iter().any(about_food) {
        found.retain(about_food);
        return found;
    }
    let mut all = pictures(&base, html);
    all.append(&mut found);
    all
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into()
}

/// Télécharge une image du menu.
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    let failed = |_| "L'image du menu n'a pas pu être téléchargée.".to_owned();
    let mut response = agent().get(url).call().map_err(failed)?;
    response.body_mut().with_config().limit(MAX_PICTURE).read_to_vec().map_err(failed)
}

/// Menus trouvés sur cette page. `page` peut aussi être directement l'adresse d'un PDF ou d'une image.
pub fn find(page: &str) -> Result<Vec<File>, String> {
    if is_pdf(page) || is_picture(page) {
        return Ok(vec![File { name: "Menu de la cantine".into(), url: Some(page.to_owned()) }]);
    }
    let mut response = agent().get(page).call().map_err(|error| match error {
        ureq::Error::StatusCode(code) => format!("Le site répond par une erreur ({code}). Vérifie l'adresse."),
        _ => "Impossible de joindre ce site. Vérifie l'adresse et ta connexion internet.".to_owned(),
    })?;
    let base = ureq::ResponseExt::get_uri(&response).to_string();
    let text = response.body_mut().with_config().lossy_utf8(true).limit(MAX_PAGE).read_to_string();
    Ok(documents(&base, &text.map_err(|_| "Cette page n'a pas pu être lue.".to_owned())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_du_menu() {
        let page = "https://lycee.exemple.fr/vie/cantine.html";
        let html = r#"<a href="/docs/reglement.pdf">Règlement</a><a href='menu%20s51.PDF?v=2'>Semaine 51</a>
            <a href="/docs/Menu-s50.pdf"><img></a><a href="menu.html">Menu</a><a href="/docs/Menu-s50.pdf">encore</a>"#;
        let seen: Vec<_> = documents(page, html).into_iter().map(|f| (f.name, f.url.unwrap())).collect();
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            seen,
            [
                pair("Semaine 51", "https://lycee.exemple.fr/vie/menu%20s51.PDF?v=2"),
                pair("Menu-s50.pdf", "https://lycee.exemple.fr/docs/Menu-s50.pdf")
            ]
        );
        // Aucun lien ne parle de menu : tous les PDF sont proposés
        assert_eq!(documents("https://a.fr/", "<a href='semaine-51.pdf'>Semaine 51</a>").len(), 1);
        assert!(documents("https://a.fr/", "<a href='javascript:x.pdf'>a</a>").is_empty());
        assert_eq!(find("https://a.fr/menu.png").unwrap().len(), 1);
        assert_eq!(find("https://a.fr/menu.pdf").unwrap()[0].url.as_deref(), Some("https://a.fr/menu.pdf"));
    }
    #[test]
    fn images_du_menu() {
        let page = "https://lycee.exemple.fr/spip/spip.php?article7";
        let html = r#"<img src="logo.png" width="90" height="90"><img src='theme.svg' width=900 height=900>
            <a href="IMG/png/a_08.49.png" class="mediabox"><img src='IMG/png/a_08.49.png' width="1068" height="1284" alt='' /></a>
            <a href="IMG/b.JPG?1"><img src="mini.jpg" width="80" height="112"></a>
            <img data-src="non.png" src="IMG/logo/vieux.png" width="802" height="1126"><a href="reglement.pdf">Règlement</a>"#;
        let seen: Vec<_> = documents(page, html).into_iter().map(|f| (f.name, f.url.unwrap())).collect();
        let pair = |a: &str, b: &str| (a.to_owned(), format!("https://lycee.exemple.fr/spip/{b}"));
        assert_eq!(
            seen,
            [
                pair("Image 1 du menu", "IMG/png/a_08.49.png"),
                pair("Image 2 du menu", "IMG/b.JPG?1"),
                pair("Règlement", "reglement.pdf")
            ]
        );
        // Sans image à agrandir, les grandes de la page
        let seen = documents(page, &html.replace("<a ", "<b "));
        let seen: Vec<_> =
            seen.iter().filter_map(|f| f.url.as_deref()?.strip_prefix("https://lycee.exemple.fr/spip/IMG/")).collect();
        assert_eq!(seen, ["png/a_08.49.png", "logo/vieux.png"]);
        // Un PDF qui parle de menu suffit
        assert_eq!(documents(page, &format!("{html}<a href='menu.pdf'>Menu</a>")).len(), 1);
    }
}
