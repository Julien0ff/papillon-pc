//! Comptes et services liés à chacun.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceKind {
    Demo,
    DemoCanteen,
    Pronote,
    EcoleDirecte,
    Skolengo,
    Turboself,
    Ard,
    Alise,
    Izly,
    Multi,
    Appscho,
}

impl ServiceKind {
    pub fn is_canteen(self) -> bool {
        use ServiceKind::*;
        matches!(self, DemoCanteen | Turboself | Ard | Alise | Izly)
    }

    pub fn label(self) -> &'static str {
        match self {
            ServiceKind::Demo => "École de démonstration",
            ServiceKind::DemoCanteen => "Cantine de démonstration",
            ServiceKind::Pronote => "PRONOTE",
            ServiceKind::EcoleDirecte => "EcoleDirecte",
            ServiceKind::Skolengo => "Skolengo",
            ServiceKind::Turboself => "Turboself",
            ServiceKind::Ard => "ARD",
            ServiceKind::Alise => "Alise",
            ServiceKind::Izly => "Izly",
            ServiceKind::Multi => "Multi",
            ServiceKind::Appscho => "Appscho",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceLink {
    pub id: String,
    pub kind: ServiceKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub class_name: String,
    pub school: String,
    pub services: Vec<ServiceLink>,
}
