//! Watching the project folder for changes other programs make. The watcher of the open project
//! lives in the [`AppState`](crate::AppState); a change of a record file emits [`FilesChanged`],
//! on which the UI syncs the project like a focus sync does (spec section 5.9).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::Runtime;
use tauri_specta::Event;
use theos_studio::{StudioError, Watcher};

/// How long the watcher waits for a burst of changes to end.
pub const DEBOUNCE: Duration = Duration::from_millis(200);

/// Record files of the open project changed on disk. The event is named `files-changed`.
#[derive(Clone, Debug, Serialize, specta::Type, Event)]
pub struct FilesChanged;

/// Emits [`FilesChanged`] on the app; the plugin manages one so `project_open` reaches the app
/// without being generic over the runtime.
#[derive(Clone)]
pub struct Notifier(Arc<dyn Fn() + Send + Sync>);

impl Notifier {
    /// A notifier that emits on `app`.
    #[must_use]
    pub fn new<R: Runtime>(app: tauri::AppHandle<R>) -> Notifier {
        Notifier(Arc::new(move || {
            if let Err(error) = FilesChanged.emit(&app) {
                tracing::warn!(%error, "cannot emit files-changed");
            }
        }))
    }

    /// Emits the event.
    pub fn notify(&self) {
        (self.0)();
    }
}

/// Starts watching `root`; each debounced batch of changes calls `notifier`.
///
/// # Errors
///
/// [`StudioError::Watch`] when the folder cannot be watched.
pub fn start(root: &Path, notifier: &Notifier) -> Result<Watcher, StudioError> {
    let notifier = notifier.clone();
    Watcher::start(root, DEBOUNCE, move || notifier.notify())
}

/// The plugin that mounts the event and manages the [`Notifier`]. A plugin and not
/// `Builder::setup`, which a later call replaces (as in [`crate::menu::plugin`]).
#[must_use]
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("theos-watching")
        .setup(|app, _api| {
            crate::specta_builder::<R>().mount_events(app);
            tauri::Manager::manage(app, Notifier::new(app.clone()));
            Ok(())
        })
        .build()
}
