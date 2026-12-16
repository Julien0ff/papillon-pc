//! Lecture prudente du HTML : le texte et les liens, jamais les scripts.

use crate::{links, model::File};

/// Texte lisible d'un contenu HTML : aucune balise, aucun script.
pub fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tag = &rest[start + 1..];
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_lowercase();
        if name.is_empty() && !tag.starts_with('!') {
            // « a < b » : ce n'est pas une balise
            out.push('<');
            rest = tag;
            continue;
        }
        let Some(end) = tag.find('>') else {
            rest = "";
            break;
        };
        rest = &tag[end + 1..];
        if matches!(name.as_str(), "script" | "style") && !tag.starts_with('/') {
            let close = format!("</{name}");
            rest = rest.to_ascii_lowercase().find(&close).map_or("", |i| &rest[i..]);
        }
        match name.as_str() {
            "br" | "p" | "div" | "li" | "tr" | "ul" | "ol" => out.push('\n'),
            "td" => out.push(' '),
            _ => {}
        }
    }
    out.push_str(rest);
    let text = entities(&out);
    let lines = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
    lines.filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Liens `<a href>` d'un contenu HTML : leur texte, et leur adresse telle qu'elle est écrite.
pub fn anchors(html: &str) -> Vec<(String, String)> {
    // Les lettres accentuées gardent leur taille : les positions restent les mêmes dans les deux textes
    let lower = html.to_ascii_lowercase();
    let mut found = Vec::new();
    for (start, _) in lower.match_indices("<a") {
        if !lower[start + 2..].starts_with(char::is_whitespace) {
            continue;
        }
        let Some(end) = lower[start..].find('>').map(|i| start + i) else { break };
        let value = attribute(&html[start..end], "href");
        let label = lower[end..].find("</a").map(|i| plain(&html[end + 1..end + i])).unwrap_or_default();
        found.extend(value.map(|v| (label, v)));
    }
    found
}

/// Valeur d'un attribut dans une balise ouvrante.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let after = lower.match_indices(name).map(|(i, _)| i).find_map(|i| {
        // « data-src » n'est pas « src »
        let alone = lower[..i].ends_with(char::is_whitespace);
        let rest = tag[i + name.len()..].trim_start();
        alone.then(|| rest.strip_prefix('=')).flatten()
    })?;
    let value = after.trim_start();
    let value = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next(),
        _ => value.split_whitespace().next(),
    };
    value.map(entities)
}

/// Adresses des images `<img>` assez grandes pour être un document, d'après la taille écrite dans la page.
pub fn pictures(html: &str, smallest: u32) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let tags = lower.match_indices("<img").filter_map(|(start, _)| {
        let end = lower[start..].find('>')?;
        Some(&html[start..start + end])
    });
    let large = |tag: &&str| {
        ["width", "height"]
            .iter()
            .all(|side| attribute(tag, side).and_then(|v| v.parse::<u32>().ok()).is_some_and(|v| v >= smallest))
    };
    tags.filter(large).filter_map(|tag| attribute(tag, "src")).collect()
}

/// Sites vers lesquels pointe un contenu HTML, quand l'adresse n'est pas déjà écrite dans le texte.
pub fn hidden_links(html: &str) -> Vec<File> {
    let shown = plain(html);
    let mut found: Vec<File> = Vec::new();
    for (label, address) in anchors(html) {
        let Some(url) = links::web_url(&address) else { continue };
        if !shown.contains(&url) && !found.iter().any(|f| f.url.as_ref() == Some(&url)) {
            found.push(File { name: if label.is_empty() { url.clone() } else { label }, url: Some(url) });
        }
    }
    found
}

fn entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let decoded = rest.find(';').filter(|end| *end <= 10).and_then(|end| Some((entity(&rest[1..end])?, end)));
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn entity(name: &str) -> Option<char> {
    if let Some(code) = name.strip_prefix('#') {
        let hex = code.strip_prefix(['x', 'X']);
        return char::from_u32(hex.map_or_else(|| code.parse(), |h| u32::from_str_radix(h, 16)).ok()?);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" | "rsquo" | "lsquo" => '’',
        "nbsp" => ' ',
        "eacute" => 'é',
        "egrave" => 'è',
        "ecirc" => 'ê',
        "agrave" => 'à',
        "acirc" => 'â',
        "ccedil" => 'ç',
        "ocirc" => 'ô',
        "ucirc" => 'û',
        "ugrave" => 'ù',
        "icirc" => 'î',
        "iuml" => 'ï',
        "euml" => 'ë',
        "oelig" => 'œ',
        "laquo" => '«',
        "raquo" => '»',
        "ldquo" => '“',
        "rdquo" => '”',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        "euro" => '€',
        "deg" => '°',
        "times" => '×',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_en_texte() {
        assert_eq!(
            plain("<div>Lire<br/>le&nbsp;chapitre&#160;6 &amp; 7</div><p>Fin</p>"),
            "Lire\nle chapitre 6 & 7\nFin"
        );
        assert_eq!(plain("a<script>alert('<b>x</b>')</script>b"), "ab");
        assert_eq!(plain("si x < 3 et y > 2"), "si x < 3 et y > 2");
        assert_eq!(plain("R&D ; 10 & 20"), "R&D ; 10 & 20");
        assert_eq!(plain("coupé <a href='"), "coupé");
        assert_eq!(plain("<SCRIPT>É"), "");
    }

    #[test]
    fn liens_caches_derriere_un_mot() {
        let seen = |html: &str| hidden_links(html).into_iter().map(|f| (f.name, f.url.unwrap())).collect::<Vec<_>>();
        assert_eq!(
            seen("É <a class='x' HREF='https://a.fr/?b=1&amp;c=2'><b>la vidéo</b></a>"),
            [("la vidéo".into(), "https://a.fr/?b=1&c=2".into())]
        );
        assert_eq!(seen("<a href=\"https://a.fr\">https://a.fr</a>"), [], "déjà lisible dans le texte");
        assert_eq!(seen("<a href='javascript:x()'>clic</a><a name=x>b</a><a href="), []);
    }
}
