//! Accès à PRONOTE par l'espace mobile des élèves.
//!
//! Le chiffrement vient de `libellule` (Jules Jung) et les échanges de `pawnote-lts`, la bibliothèque
//! de Papillon. Les deux sont sous licence GPL-3.0-or-later.

mod codec;
mod data;
mod error;
mod login;
mod messages;
mod session;
mod value;

pub use codec::{Cipher, deflate, inflate};
pub use data::{Loaded, subject_id};
pub use error::PronoteError;
pub use login::{Auth, Challenge, Client, Login, Student, base_url, login_password, login_token};
pub use session::{Http, Web};
