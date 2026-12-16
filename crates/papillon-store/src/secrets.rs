//! Jetons et sessions, gardés dans le trousseau du système et nulle part ailleurs.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard},
};

const APP: &str = "papillon-pc";

#[derive(Debug, thiserror::Error)]
#[error("Le trousseau de ton système est inaccessible : tu devras te reconnecter au prochain lancement.")]
pub struct SecretError;

/// Range un secret par identifiant de service.
#[derive(Default)]
pub struct Secrets {
    /// Valeurs de cette session. Elles servent aussi de secours si le trousseau refuse d'écrire.
    memory: Mutex<HashMap<String, String>>,
    system: bool,
}

impl Secrets {
    /// Trousseau du système.
    pub fn system() -> Self {
        Self { system: true, ..Self::default() }
    }

    fn memory(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.memory.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn entry(key: &str) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(APP, key).map_err(|_| SecretError)
    }

    /// `Ok(None)` : rien n'est rangé sous ce nom.
    pub fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        if let Some(value) = self.memory().get(key) {
            return Ok(Some(value.clone()));
        }
        if !self.system {
            return Ok(None);
        }
        match Self::entry(key)?.get_password() {
            Ok(value) => {
                self.memory().insert(key.into(), value.clone());
                Ok(Some(value))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(SecretError),
        }
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.memory().insert(key.into(), value.into());
        if self.system { Self::entry(key)?.set_password(value).map_err(|_| SecretError) } else { Ok(()) }
    }

    pub fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.memory().remove(key);
        if !self.system {
            return Ok(());
        }
        match Self::entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(SecretError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cycle(secrets: &Secrets) {
        let key = "essai-papillon-pc";
        assert_eq!(secrets.get(key).unwrap(), None);
        secrets.set(key, "un").unwrap();
        secrets.set(key, "deux").unwrap();
        secrets.memory().clear();
        let expected = secrets.system.then(|| "deux".to_owned());
        assert_eq!(secrets.get(key).unwrap(), expected);
        secrets.delete(key).unwrap();
        secrets.delete(key).unwrap();
        assert_eq!(secrets.get(key).unwrap(), None);
    }

    #[test]
    fn en_memoire() {
        cycle(&Secrets::default());
    }

    #[test]
    #[ignore = "utilise le trousseau du système"]
    fn dans_le_trousseau() {
        cycle(&Secrets::system());
    }
}
