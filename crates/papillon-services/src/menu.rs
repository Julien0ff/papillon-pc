//! Menu de la cantine publié en PDF sur le site d'un établissement.

use papillon_core::{html, links, model::File};
use std::time::Duration;

const MAX_PAGE: u64 = 8 << 20;
/// Mots qui annoncent un menu, dans le nom du lien ou du fichier.
const HINTS: [&str; 5] = ["menu", "restauration", "cantine", "self", "repas"];

fn is_pdf(url: &str) -> bool {
    url.split(['?', '#']).next().is_some_and(|path| path.to_ascii_lowercase().ends_with(".pdf"))
}

/// PDF de la page, dans leur ordre. S'il y en a qui parlent de menu, seulement ceux-là.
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
    }
    found
}

/// Menus trouvés sur cette page. `page` peut aussi être directement l'adresse d'un PDF.
pub fn find(page: &str) -> Result<Vec<File>, String> {
    if is_pdf(page) {
        return Ok(vec![File { name: "Menu de la cantine".into(), url: Some(page.to_owned()) }]);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into();
    let mut response = agent.get(page).call().map_err(|error| match error {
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
        assert_eq!(find("https://a.fr/menu.pdf").unwrap()[0].url.as_deref(), Some("https://a.fr/menu.pdf"));
    }
}
