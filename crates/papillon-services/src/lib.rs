//! Accès aux services scolaires, et leur mise à jour.

pub mod demo;
pub mod groq;
pub mod menu;
pub mod sync;
pub mod update;

pub use papillon_alise::{AliseError, Pages};
pub use papillon_ent as ent;
pub use papillon_pronote::{Auth, Challenge, Client, PronoteError};

use chrono::NaiveDate;
use papillon_core::{
    account::{Account, ServiceKind},
    model::{SchoolData, Section},
};

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("{0} n'est pas encore disponible dans Papillon PC.")]
    Unsupported(&'static str),
}

pub trait SchoolService {
    fn kind(&self) -> ServiceKind;
    /// Rubriques que ce service sait remplir.
    fn sections(&self) -> &[Section];
    fn load(&self, today: NaiveDate) -> Result<SchoolData, ServiceError>;
}

/// Données de tous les services d'un compte, et rubriques à afficher. `cached` rend celles des vrais services.
pub fn load_account<'a>(
    account: &Account,
    today: NaiveDate,
    cached: impl Fn(&str) -> Option<&'a sync::Cached>,
) -> Result<(SchoolData, Vec<Section>), ServiceError> {
    let mut data = SchoolData::default();
    let mut available = vec![Section::Home];
    for link in &account.services {
        let demo: Option<Box<dyn SchoolService>> = match link.kind {
            ServiceKind::Demo => Some(Box::new(demo::DemoSchool::new(&link.id))),
            ServiceKind::DemoCanteen => Some(Box::new(demo::DemoCanteen)),
            ServiceKind::Pronote | ServiceKind::Alise => None,
            other => return Err(ServiceError::Unsupported(other.label())),
        };
        let (loaded, sections) = match demo {
            Some(service) => (service.load(today)?, service.sections().to_vec()),
            // Service lié mais pas encore lu : le compte s'ouvre quand même
            None => cached(&link.id).map(|c| (c.data.clone(), c.sections.clone())).unwrap_or_default(),
        };
        data.subjects.extend(loaded.subjects);
        data.courses.extend(loaded.courses);
        data.homework.extend(loaded.homework);
        data.grades.extend(loaded.grades);
        data.entries.extend(loaded.entries);
        data.absences.extend(loaded.absences);
        data.average = data.average.or(loaded.average);
        data.courses_known = data.courses_known.or(loaded.courses_known);
        available.extend(sections);
    }
    Ok((data, Section::ALL.into_iter().filter(|s| available.contains(s)).collect()))
}
