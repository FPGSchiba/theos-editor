//! The OS credential store behind the settings secrets (P14 §5.4). [`install`] makes the store of
//! this OS the default store of `keyring-core`; `theos_studio::settings::os_store::Secrets` reads
//! and writes through it. The per-OS functions are the only code that differs.

use std::sync::Arc;

use keyring_core::CredentialStore;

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

/// The Secret Service over D-Bus (GNOME Keyring, KWallet).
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
        entry.set_password("sk-test").unwrap();
        assert_eq!(entry.get_password().unwrap(), "sk-test");
        entry.delete_credential().unwrap();
        assert!(matches!(entry.get_password(), Err(Error::NoEntry)));
    }
}
