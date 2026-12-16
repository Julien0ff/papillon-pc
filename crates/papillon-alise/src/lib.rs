//! Accès à Alise, la cantine, avec une session ouverte par l'ENT.

use std::time::Duration;

/// Nom de domaine d'une adresse `https`, en minuscules. `None` pour tout le reste.
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#', '\\']).next()?;
    if authority.contains('@') {
        return None;
    }
    let host = authority.split(':').next()?.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Seuls les sites d'Alise peuvent recevoir la session d'Alise.
pub fn alise_host(url: &str) -> Option<String> {
    https_host(url).filter(|h| h.ends_with(".paiementdp.com"))
}

/// Solde affiché par Alise, dans sa présentation actuelle ou dans l'ancienne, que Papillon mobile lit encore.
pub fn balance(html: &str) -> Option<f64> {
    ["fam-convive__solde", "operations__solde"]
        .iter()
        .find_map(|class| current_balance(html, class))
        .or_else(|| amount(html, "<b>", " &#128; </b>"))
        .or_else(|| amount(html, "<td class='titre_montant'>", " &euro;</td>"))
}

fn current_balance(html: &str, class: &str) -> Option<f64> {
    let block = &html[html.find(&format!("{class} "))?..];
    let block = &block[..block.find("</p>")?];
    let strong = &block[block.find("<strong")?..];
    let text = &strong[strong.find('>')? + 1..strong.find("</strong>")?];
    let text = text.replace("&euro;", "").replace("&#128;", "").replace("&nbsp;", "").replace('\u{2212}', "-");
    let number: String = text.chars().filter(|c| c.is_ascii_digit() || matches!(c, '-' | ',' | '.')).collect();
    let value: f64 = number.replace(',', ".").parse().ok()?;
    // Le signe peut n'être donné que par la classe
    let negative = block.contains(&format!("{class}--negatif"));
    Some(if negative { -value.abs() } else { value })
}

fn amount(html: &str, start: &str, end: &str) -> Option<f64> {
    let before = &html[..html.find(end)?];
    let value = &before[before.rfind(start)? + start.len()..];
    value.trim().replace(',', ".").parse().ok()
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum AliseError {
    #[error("La session Alise est terminée. Rouvre Alise depuis ton ENT pour mettre le solde à jour.")]
    SessionExpired,
    #[error("Impossible de joindre Alise. Vérifie ta connexion internet.")]
    Offline,
    #[error("Alise est indisponible pour l'instant.")]
    Unavailable,
    #[error("Papillon n'a pas trouvé le solde sur la page d'Alise.")]
    UnknownPage,
    #[error("Cette adresse n'est pas celle d'Alise.")]
    WrongSite,
}

/// Lecture d'une page, remplacée dans les tests.
pub trait Pages: Send + Sync {
    fn page(&self, host: &str, name: &str, session: &str) -> Result<String, AliseError>;
}

pub struct Web;

impl Pages for Web {
    fn page(&self, host: &str, name: &str, session: &str) -> Result<String, AliseError> {
        if alise_host(&format!("https://{host}/")).as_deref() != Some(host) {
            return Err(AliseError::WrongSite);
        }
        let config = ureq::Agent::config_builder()
            .https_only(true)
            // Sans redirection : la session ne part jamais vers un autre site
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        let agent: ureq::Agent = config.into();
        let call = agent.get(format!("https://{host}/{name}")).header("Cookie", format!("PHPSESSID={session}")).call();
        let mut response = call.map_err(|_| AliseError::Offline)?;
        let status = response.status();
        if status.is_redirection() {
            return Err(AliseError::SessionExpired);
        }
        if !status.is_success() {
            return Err(AliseError::Unavailable);
        }
        // Les anciennes pages ne sont pas en UTF-8
        response.body_mut().with_config().lossy_utf8(true).read_to_string().map_err(|_| AliseError::Offline)
    }
}

/// Solde de la carte. Jamais de valeur par défaut : une page inconnue est une erreur.
pub fn read_balance(pages: &dyn Pages, host: &str, session: &str) -> Result<f64, AliseError> {
    if let Some(value) = balance(&pages.page(host, "aliInformations.php", session)?) {
        return Ok(value);
    }
    let page = pages.page(host, "aliOperationsFin.php", session)?;
    balance(&page).ok_or(if page.contains("txtMdp") { AliseError::SessionExpired } else { AliseError::UnknownPage })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seul_alise_est_reconnu() {
        assert_eq!(
            alise_host("https://webparent.paiementdp.com/aliInformations.php").as_deref(),
            Some("webparent.paiementdp.com")
        );
        for url in [
            "http://webparent.paiementdp.com/",
            "https://paiementdp.com.exemple.fr/",
            "https://fauxpaiementdp.com/",
            "https://webparent.paiementdp.com@exemple.fr/",
            "https://exemple.fr\\.paiementdp.com/",
            "https://exemple.fr/?u=https://webparent.paiementdp.com/",
        ] {
            assert_eq!(alise_host(url), None, "{url}");
        }
    }

    #[test]
    fn solde() {
        assert_eq!(balance("<b>Nom</b> x <b>14,20 &#128; </b>"), Some(14.2));
        assert_eq!(balance("<td class='titre_montant'>-3,50 &euro;</td>"), Some(-3.5));
        assert_eq!(balance("<b>Connexion</b>"), None);
        let current = |sign: &str, text: &str| {
            format!(
                r#"<p class="fam-convive__solde fam-convive__solde--{sign}">Solde au <time>15/12/2026</time> :
                <strong class="fam-convive__montant">{text}</strong></p>"#
            )
        };
        assert_eq!(balance(&current("positif", "14,20 €")), Some(14.2));
        assert_eq!(balance(&current("positif", "1 014,20&nbsp;&euro;")), Some(1014.2));
        assert_eq!(balance(&current("negatif", "3,50 €")), Some(-3.5));
        assert_eq!(balance(&current("negatif", "-3,50 €")), Some(-3.5));
        assert_eq!(balance(&current("positif", "indisponible")), None);
    }

    struct Fake(&'static str, &'static str);
    impl Pages for Fake {
        fn page(&self, _: &str, name: &str, _: &str) -> Result<String, AliseError> {
            Ok(if name == "aliInformations.php" { self.0 } else { self.1 }.into())
        }
    }

    #[test]
    fn solde_jamais_devine() {
        let old = "<b>Nom</b> <b>14,20 &#128; </b>";
        assert_eq!(read_balance(&Fake(old, ""), "h", "s"), Ok(14.2));
        assert_eq!(read_balance(&Fake("", old), "h", "s"), Ok(14.2));
        assert_eq!(read_balance(&Fake("", "<p>travaux</p>"), "h", "s"), Err(AliseError::UnknownPage));
        assert_eq!(read_balance(&Fake("", "<input name='txtMdp'>"), "h", "s"), Err(AliseError::SessionExpired));
    }

    #[test]
    fn session_jamais_envoyee_ailleurs() {
        for host in ["exemple.fr", "webparent.paiementdp.com.exemple.fr", "webparent.paiementdp.com@exemple.fr", ""] {
            assert_eq!(Web.page(host, "aliInformations.php", "secret"), Err(AliseError::WrongSite), "{host}");
        }
    }
}
