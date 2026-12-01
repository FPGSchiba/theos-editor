//! The OS credential store behind the settings secrets (P14 §5.4). [`install`] makes the store of
//! this OS the default store of `keyring-core`; `theos_studio::settings::os_store::Secrets` reads
//! and writes through it. The per-OS functions are the only code that differs.

use std::sync::Arc;

use keyring_core::CredentialStore;
use theos_studio::settings::os_store::SERVICE;
use theos_studio::settings::view::SecretState;

/// Windows Credential Manager.
#[cfg(windows)]
fn native() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

/// The macOS login keychain.
#[cfg(target_os = "macos")]
fn native() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

/// The Secret Service over D-Bus (GNOME Keyring, `KWallet`).
#[cfg(target_os = "linux")]
fn native() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(dbus_secret_service_keyring_store::Store::new()?)
}

/// Other systems have no credential store.
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn native() -> keyring_core::Result<Arc<CredentialStore>> {
    Err(keyring_core::Error::NotSupportedByStore(
        "no credential store on this OS".to_string(),
    ))
}

/// The vendor text of `apple-native-keyring-store`'s keychain store.
const KEYCHAIN_VENDOR: &str = "macOS Keychain Store";

/// Whether the credential `user` of `service` exists, without reading its secret. The macOS
/// keychain store leaves `get_attributes` to keyring-core's default, which reads the secret, so
/// for that store the check is a search, which loads attributes only. The Windows and Secret
/// Service stores (and the mock store of the tests) answer `get_attributes` from the attributes
/// alone. `None` when the store cannot tell.
fn exists(service: &str, user: &str) -> Option<bool> {
    let keychain = keyring_core::get_default_store()
        .is_some_and(|store| store.vendor().starts_with(KEYCHAIN_VENDOR));
    if keychain {
        let spec = std::collections::HashMap::from([("service", service), ("user", user)]);
        return keyring_core::Entry::search(&spec)
            .ok()
            .map(|found| !found.is_empty());
    }
    match keyring_core::Entry::new(service, user)
        .ok()?
        .get_attributes()
    {
        Ok(_) => Some(true),
        Err(keyring_core::Error::NoEntry) => Some(false),
        Err(_) => None,
    }
}

/// Which secrets are stored, asked of the OS store without fetching any secret.
#[derive(Debug, Clone, Copy, Default)]
pub struct Presence;

impl SecretState for Presence {
    fn is_set(&self, key: &str) -> Option<bool> {
        exists(SERVICE, key)
    }
}

/// Makes the store of this OS the default credential store. Whether it is set: `false`, with a
/// warning, when the OS has no usable store (the settings then show secrets as unavailable).
pub fn install() -> bool {
    match native() {
        Ok(store) => {
            keyring_core::set_default_store(store);
            true
        }
        Err(error) => {
            tracing::warn!(%error, "no credential store; secrets are unavailable");
            false
        }
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use keyring_core::{Entry, Error};

    // AC: CE-39.3
    #[test]
    fn real_store_round_trip() {
        assert!(super::install());
        let entry = Entry::new("theos-editor-test", "round-trip").unwrap();
        let present = || super::exists("theos-editor-test", "round-trip");
        assert_eq!(present(), Some(false));
        // Made at run time: a literal here reads as a leaked password to secret scanners.
        let value = format!("round-trip-{}", std::process::id());
        entry.set_password(&value).unwrap();
        assert_eq!(present(), Some(true));
        assert_eq!(entry.get_password().unwrap(), value);
        entry.delete_credential().unwrap();
        assert_eq!(present(), Some(false));
        assert!(matches!(entry.get_password(), Err(Error::NoEntry)));
    }
}
