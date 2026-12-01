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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, MutexGuard};

    use keyring_core::api::CredentialStoreApi;
    use keyring_core::{CredentialStore, Entry, Error};

    /// The default store is process-wide; tests that set it take turns.
    static STORE: Mutex<()> = Mutex::new(());

    fn exclusive() -> MutexGuard<'static, ()> {
        STORE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A store that names itself as the macOS keychain store and answers searches: found or not.
    #[derive(Debug)]
    struct Keychain {
        inner: Arc<CredentialStore>,
        found: bool,
    }

    impl CredentialStoreApi for Keychain {
        fn vendor(&self) -> String {
            format!("{} (synthetic)", super::KEYCHAIN_VENDOR)
        }

        fn id(&self) -> String {
            "synthetic keychain".to_owned()
        }

        fn build(
            &self,
            service: &str,
            user: &str,
            modifiers: Option<&HashMap<&str, &str>>,
        ) -> keyring_core::Result<Entry> {
            self.inner.build(service, user, modifiers)
        }

        fn search(&self, _spec: &HashMap<&str, &str>) -> keyring_core::Result<Vec<Entry>> {
            let found = self
                .found
                .then(|| self.inner.build("service", "user", None));
            found.into_iter().collect()
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    // AC: CE-39.3
    #[test]
    fn presence_is_unknown_without_a_store() {
        let _turn = exclusive();
        keyring_core::unset_default_store();
        assert_eq!(super::exists("theos-editor-test", "none"), None);
    }

    // AC: CE-39.3
    #[test]
    fn presence_in_the_mock_store() -> Result<(), Box<dyn std::error::Error>> {
        let _turn = exclusive();
        keyring_core::set_default_store(keyring_core::mock::Store::new()?);
        let present = || super::exists("theos-editor-test", "mock");
        assert_eq!(present(), Some(false));
        let entry = keyring_core::Entry::new("theos-editor-test", "mock")?;
        entry.set_password("synthetic")?;
        assert_eq!(present(), Some(true));
        let credential = entry.get_credential()?;
        let mock = credential
            .as_any()
            .downcast_ref::<keyring_core::mock::Cred>()
            .ok_or("not a mock credential")?;
        mock.set_error(Error::PlatformFailure("synthetic".into()));
        assert_eq!(present(), None);
        Ok(())
    }

    // AC: CE-39.3
    #[test]
    fn the_keychain_store_is_asked_by_search() -> Result<(), Box<dyn std::error::Error>> {
        let _turn = exclusive();
        for found in [false, true] {
            keyring_core::set_default_store(Arc::new(Keychain {
                inner: keyring_core::mock::Store::new()?,
                found,
            }));
            assert_eq!(super::exists("theos-editor-test", "keychain"), Some(found));
        }
        let store = keyring_core::get_default_store().ok_or("no store")?;
        assert!(store.vendor().starts_with(super::KEYCHAIN_VENDOR));
        assert!(store.id().contains("keychain"));
        assert!(store.as_any().is::<Keychain>());
        keyring_core::Entry::new("theos-editor-test", "built")?;
        Ok(())
    }

    /// On every OS, with or without a usable store (Linux CI has no Secret Service): the answer
    /// says whether a default store is now set.
    #[test]
    fn install_reports_whether_a_store_was_set() {
        let _turn = exclusive();
        keyring_core::unset_default_store();
        let installed = super::install();
        assert_eq!(installed, keyring_core::get_default_store().is_some());
    }

    // AC: CE-39.3
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn real_store_round_trip() {
        let _turn = exclusive();
        assert!(super::install());
        let entry = keyring_core::Entry::new("theos-editor-test", "round-trip").unwrap();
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
