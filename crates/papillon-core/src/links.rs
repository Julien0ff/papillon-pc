//! Adresses de sites cachées dans un texte.

use std::ops::Range;

/// Adresse prête à ouvrir dans le navigateur. `None` pour tout ce qui n'est pas un site (`file:`, `javascript:`…).
pub fn web_url(address: &str) -> Option<String> {
    let address = address.trim();
    let lower = address.to_ascii_lowercase();
    let full = if lower.starts_with("www.") { format!("https://{address}") } else { address.to_owned() };
    let lower = full.to_ascii_lowercase();
    let host =
        lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"))?.split(['/', '?', '#']).next()?;
    let clean = !full.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\'));
    (clean && host.contains('.') && !host.starts_with('.')).then_some(full)
}

/// Endroits du texte où se trouve une adresse, avec l'adresse à ouvrir.
pub fn find(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let start = ["https://", "http://", "www."].iter().filter_map(|s| rest.find(s)).min();
        let Some(start) = start.map(|s| s + at) else { break };
        let rest = &text[start..];
        let end =
            rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '«' | '»')).unwrap_or(rest.len());
        let mut address = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '’', '…']);
        // « (voir https://exemple.fr) » : la parenthèse appartient à la phrase
        while address.ends_with(')') && address.matches(')').count() > address.matches('(').count() {
            address = address[..address.len() - 1].trim_end_matches(['.', ',']);
        }
        let inside = text[..start].ends_with(|c: char| c.is_alphanumeric() || c == '.' || c == '@');
        if let Some(url) = web_url(address).filter(|_| !inside) {
            found.push((start..start + address.len(), url));
        }
        at = start + end.max(1);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_dans_un_texte() {
        let seen = |t: &str| find(t).into_iter().map(|(r, u)| (t[r].to_owned(), u)).collect::<Vec<_>>();
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            seen("É : voir https://exemple.fr/a_(b), puis (www.site.fr)."),
            [pair("https://exemple.fr/a_(b)", "https://exemple.fr/a_(b)"), pair("www.site.fr", "https://www.site.fr")]
        );
        assert_eq!(seen("rien, www. et https:// ni toto@www.fr"), []);
    }

    #[test]
    fn seulement_des_sites() {
        for bad in
            ["file:///etc/passwd", "javascript:alert(1)", "ftp://a.fr", "https://", "https://a.fr/\nb", "C:\\a.exe"]
        {
            assert_eq!(web_url(bad), None, "{bad}");
        }
        assert_eq!(web_url(" HTTPS://A.fr "), Some("HTTPS://A.fr".into()));
    }
}
