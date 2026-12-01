//! What the settings commands need from the app without naming its runtime: sending the changed
//! settings to every window. tauri-specta commands cannot be generic, so the commands reach the
//! app through this managed state, as `menu_set` does through `menu::Sink`.

use tauri::{Emitter, Runtime};

use crate::ipc::settings::{CHANGED, SettingsView};

/// The app, as far as the settings commands reach it.
pub struct Host {
    broadcast: Box<dyn Fn(&SettingsView) + Send + Sync>,
}

impl Host {
    /// The host of `app`.
    #[must_use]
    pub fn new<R: Runtime>(app: tauri::AppHandle<R>) -> Host {
        Host {
            broadcast: Box::new(move |view| {
                if let Err(error) = app.emit(CHANGED, view) {
                    tracing::warn!(%error, "cannot send {CHANGED}");
                }
            }),
        }
    }

    /// Sends `view` to every window as the event `settings-changed`.
    pub fn broadcast(&self, view: &SettingsView) {
        (self.broadcast)(view);
    }
}

/// The plugin that manages the [`Host`], so the settings commands reach the app.
#[must_use]
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("theos-settings")
        .setup(|app, _api| {
            tauri::Manager::manage(app, Host::new(app.clone()));
            Ok(())
        })
        .build()
}
