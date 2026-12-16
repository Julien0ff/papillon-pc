//! Moyennes estimées, portées de `utils/grades/algorithms` de Papillon 8.6.2.

use crate::model::Grade;
use std::collections::BTreeMap;

/// Moyenne sur 20 d'une matière, ou `None` si aucune note ne compte.
pub fn subject_average(grades: &[Grade]) -> Option<f64> {
    average(&grades.iter().collect::<Vec<_>>(), false)
}

fn average(grades: &[&Grade], nested: bool) -> Option<f64> {
    let (mut sum, mut total) = (0.0, 0.0);
    for (i, g) in grades.iter().enumerate() {
        let Some(value) = g.value.filter(|v| v.is_finite() && *v >= 0.0) else { continue };
        if g.coefficient == 0.0 || g.out_of <= 0.0 {
            continue;
        }
        if g.optional && !nested {
            let mut without = grades.to_vec();
            without.remove(i);
            // Une note facultative ne compte que si elle améliore la moyenne
            if average(&without, true) > average(grades, true) {
                continue;
            }
        }
        if g.bonus {
            let gain = value - g.out_of / 2.0;
            if gain >= 0.0 {
                sum += gain;
                total += 1.0;
            }
            continue;
        }
        let on_twenty = value > 20.0 || g.out_of > 20.0 || (g.coefficient < 1.0 && g.out_of >= 15.0);
        let (value, out_of) = if on_twenty { (value / g.out_of * 20.0, 20.0) } else { (value, g.out_of) };
        sum += value * g.coefficient;
        total += out_of * g.coefficient;
    }
    (total > 0.0).then(|| (sum / total * 20.0).min(20.0))
}

/// Moyenne de chaque matière, chacune comptant autant que les autres.
pub fn general_average(grades: &[Grade]) -> Option<f64> {
    general(grades.iter())
}

fn general<'a>(grades: impl Iterator<Item = &'a Grade>) -> Option<f64> {
    let mut by_subject: BTreeMap<&str, Vec<&Grade>> = BTreeMap::new();
    for g in grades {
        by_subject.entry(&g.subject_id).or_default().push(g);
    }
    let averages: Vec<f64> = by_subject.values().filter_map(|g| average(g, false)).collect();
    (!averages.is_empty()).then(|| averages.iter().sum::<f64>() / averages.len() as f64)
}

/// Évolution de la moyenne générale, une valeur par note.
pub fn history(grades: &[Grade]) -> Vec<(&Grade, f64)> {
    let mut sorted: Vec<&Grade> = grades.iter().collect();
    sorted.sort_by_key(|g| g.date);
    (1..=sorted.len()).filter_map(|n| Some((sorted[n - 1], general(sorted[..n].iter().copied())?))).collect()
}
