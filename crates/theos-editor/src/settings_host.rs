//! What the settings commands need from the app without naming its runtime: sending the changed
//! settings to every window and opening a file with the OS. tauri-specta commands cannot be
//! generic, so the commands reach the app through this managed state, as `menu_set` does through
//! `menu::Sink`.

use std::path::Path;

use tauri::{Emitter, Runtime};
use tauri_plugin_opener::OpenerExt;

use crate::ipc::settings::{CHANGED, SettingsView};

/// Opens a file with the OS; the error is the opener's message.
type Opener = Box<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

/// The app, as far as the settings commands reach it.
pub struct Host {
    broadcast: Box<dyn Fn(&SettingsView) + Send + Sync>,
    open: Opener,
}

impl Host {
    /// The host of `app`.
    #[must_use]
    pub fn new<R: Runtime>(app: tauri::AppHandle<R>) -> Host {
        let sender = app.clone();
        Host {
            broadcast: Box::new(move |view| {
                if let Err(error) = sender.emit(CHANGED, view) {
                    tracing::warn!(%error, "cannot send {CHANGED}");
                }
            }),
            open: Box::new(move |path| {
                app.opener()
                    .open_path(path.display().to_string(), None::<&str>)
                    .map_err(|error| error.to_string())
            }),
        }
    }

    /// Sends `view` to every window as the event `settings-changed`.
    pub fn broadcast(&self, view: &SettingsView) {
        (self.broadcast)(view);
    }

    /// Opens `path` with the OS's default app.
    ///
    /// # Errors
    ///
    /// The opener's message.
    pub fn open(&self, path: &Path) -> Result<(), String> {
        (self.open)(path)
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
