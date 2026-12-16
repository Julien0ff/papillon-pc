//! Stockage local dans une base SQLite.

mod secrets;

pub use secrets::{SecretError, Secrets};

use papillon_core::settings::Settings;
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("base locale : {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("données locales : {0}")]
    Json(#[from] serde_json::Error),
    #[error("dossier de données : {0}")]
    Io(#[from] std::io::Error),
}

pub struct Store {
    db: Connection,
}

const SETTINGS: &str = "settings";

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
            // Notes et absences : pour l'utilisateur seul
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        Self::init(Connection::open(path)?)
    }

    fn init(db: Connection) -> Result<Self, StoreError> {
        db.execute_batch("CREATE TABLE IF NOT EXISTS documents (key TEXT PRIMARY KEY, json TEXT NOT NULL)")?;
        Ok(Self { db })
    }

    /// Ouvre la base sans jamais échouer. Une base illisible est gardée à côté, et le booléen vaut `true`
    /// quand les réglages repartent de zéro.
    pub fn open_or_recover(path: &Path) -> (Self, bool) {
        let error = match Self::open(path) {
            Ok(store) => return (store, false),
            Err(error) => error,
        };
        // Un disque plein ou un dossier protégé ne dit rien du contenu : on ne déplace que les bases corrompues
        let corrupt = matches!(
            &error,
            StoreError::Sqlite(e) if matches!(
                e.sqlite_error_code(),
                Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
            )
        );
        let reopened = if corrupt {
            let mut aside = PathBuf::from(path).into_os_string();
            aside.push(".illisible");
            std::fs::rename(path, aside).ok().and_then(|()| Self::open(path).ok())
        } else {
            None
        };
        let store = reopened.unwrap_or_else(|| {
            Connection::open_in_memory()
                .map_err(StoreError::from)
                .and_then(Self::init)
                .expect("SQLite fonctionne en mémoire")
        });
        (store, true)
    }

    pub fn put(&self, key: &str, json: &str) -> Result<(), StoreError> {
        self.db.execute(
            "INSERT INTO documents (key, json) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET json = ?2",
            params![key, json],
        )?;
        Ok(())
    }

    fn get(&self, key: &str) -> Option<String> {
        let mut query = self.db.prepare("SELECT json FROM documents WHERE key = ?1").ok()?;
        query.query_row([key], |row| row.get(0)).optional().ok()?
    }

    /// Réglages enregistrés, ou réglages par défaut s'ils sont absents ou illisibles.
    pub fn load_settings(&self) -> Settings {
        self.get(SETTINGS).and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StoreError> {
        self.put(SETTINGS, &serde_json::to_string(settings)?)
    }

    pub fn save<T: Serialize>(&self, key: &str, value: &T) -> Result<(), StoreError> {
        self.put(key, &serde_json::to_string(value)?)
    }

    /// `None` si le document est absent ou illisible.
    pub fn load<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_str(&self.get(key)?).ok()
    }

    pub fn delete(&self, key: &str) -> Result<(), StoreError> {
        self.db.execute("DELETE FROM documents WHERE key = ?1", [key])?;
        Ok(())
    }
}
