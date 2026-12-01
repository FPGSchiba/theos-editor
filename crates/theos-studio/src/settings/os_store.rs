//! Secrets live in the OS credential store, never in a settings file and never in the view
//! (P14 §5.4). The store is `keyring_core`'s default store, which the app installs at start.

use keyring_core::{Entry, Error};

use super::pages::PAGES;
use super::resolve::Layered;
use super::view::SecretState;
use super::{Layer, SettingsError, Source, ValueType, setting};

/// The service name every secret is stored under.
pub const SERVICE: &str = "theos-editor";

/// The credential store, through `keyring_core`'s default store.
#[derive(Debug, Clone, Copy, Default)]
pub struct Secrets;

impl Secrets {
    /// Whether a default credential store is set.
    #[must_use]
    pub fn available() -> bool {
        keyring_core::get_default_store().is_some()
    }

    /// Stores the secret `key`.
    ///
    /// # Errors
    /// [`SettingsError::Unknown`] for a key without a definition, [`SettingsError::Type`] for a
    /// setting that is not a secret, [`SettingsError::Store`] when the store fails.
    pub fn set(key: &str, value: &str) -> Result<(), SettingsError> {
        entry(key)?.set_password(value).map_err(|e| store_error(&e))
    }

    /// Removes the secret `key`; a secret that is not stored is fine.
    ///
    /// # Errors
    /// As [`Secrets::set`].
    pub fn clear(key: &str) -> Result<(), SettingsError> {
        match entry(key)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(store_error(&e)),
        }
    }
}

impl SecretState for Secrets {
    fn is_set(&self, key: &str) -> Option<bool> {
        // Generic: a store may answer from the attributes alone or read the secret to build them
        // (macOS). The app passes its own per-OS check to the view (`theos_editor::os_store`).
        match Entry::new(SERVICE, key).ok()?.get_attributes() {
            Ok(_) => Some(true),
            Err(Error::NoEntry) => Some(false),
            Err(_) => None,
        }
    }
}

/// The entry of a secret setting.
fn entry(key: &str) -> Result<Entry, SettingsError> {
    match setting(key) {
        None => Err(SettingsError::Unknown {
            key: key.to_string(),
        }),
        Some(s) if s.value != ValueType::Secret => Err(SettingsError::Type {
            key: key.to_string(),
            expected: "a value that is not a secret".to_string(),
        }),
        Some(_) => Entry::new(SERVICE, key).map_err(|e| store_error(&e)),
    }
}

fn store_error(error: &Error) -> SettingsError {
    SettingsError::Store {
        message: error.to_string(),
    }
}

/// The text of the problem on a secret that sits in a file.
pub(super) const IN_FILE: &str = "API keys live in the OS credential store; remove this line";

/// The keys of every secret setting.
pub(super) fn secret_keys() -> Vec<&'static str> {
    PAGES
        .iter()
        .filter_map(|page| match page.source {
            Source::Static(settings) => Some(settings),
            _ => None,
        })
        .flat_map(|settings| settings.iter())
        .filter(|s| s.value == ValueType::Secret)
        .map(|s| s.key)
        .collect()
}

/// Every secret key found in a settings file, with the layer of the file.
#[must_use]
pub fn secret_lines(layered: &Layered) -> Vec<(Layer, String)> {
    let mut found = Vec::new();
    for (layer, file) in [
        (Layer::User, &layered.user),
        (Layer::Project, &layered.project),
    ] {
        let Some(file) = file else { continue };
        for key in secret_keys() {
            if file.get(key).is_some() {
                found.push((layer, key.to_string()));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
