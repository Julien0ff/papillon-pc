//! Lecture tolérante des valeurs de PRONOTE, presque toutes emballées dans `{"_T": …, "V": …}`.

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::Value;

/// Contenu d'un emballage, ou la valeur elle-même.
pub fn inner(v: &Value) -> &Value {
    v.get("V").unwrap_or(v)
}

pub fn list(v: &Value) -> &[Value] {
    inner(v).as_array().map_or(&[], Vec::as_slice)
}

pub fn text(v: &Value) -> Option<String> {
    inner(v).as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

/// `15/12/2026`, `15/12/2026 10:00:00` ou `15/12/26 10h00`.
pub fn date(v: &Value) -> Option<NaiveDateTime> {
    let s = inner(v).as_str()?.trim();
    NaiveDateTime::parse_from_str(s, "%d/%m/%Y %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%d/%m/%y %Hh%M"))
        .or_else(|_| NaiveDate::parse_from_str(s, "%d/%m/%Y").map(|d| d.and_time(Default::default())))
        .ok()
}

/// `[1,3..5]`
pub fn domain(v: &Value) -> Vec<u32> {
    let Some(s) = inner(v).as_str().and_then(|s| s.trim().strip_prefix('[')?.strip_suffix(']')) else {
        return Vec::new();
    };
    s.split(',')
        .filter_map(|part| match part.split_once("..") {
            Some((a, b)) => Some(a.trim().parse().ok()?..=b.trim().parse().ok()?),
            None => part.trim().parse().ok().map(|n| n..=n),
        })
        .flat_map(|range: std::ops::RangeInclusive<u32>| range.take(400))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dates_et_domaines() {
        let at = |s: &str| date(&json!({ "_T": 7, "V": s })).map(|d| d.to_string());
        assert_eq!(at("15/12/2026 10:30:00").as_deref(), Some("2026-12-15 10:30:00"));
        assert_eq!(at("15/12/2026").as_deref(), Some("2026-12-15 00:00:00"));
        assert_eq!(at("15/12/26 10h30").as_deref(), Some("2026-12-15 10:30:00"));
        assert_eq!(at("32/12/2026"), None);
        assert_eq!(domain(&json!({ "V": "[1,3..5]" })), [1, 3, 4, 5]);
        assert_eq!(domain(&json!("[]")), [] as [u32; 0]);
        assert!(domain(&json!("[0..4294967295]")).len() <= 400);
    }
}
