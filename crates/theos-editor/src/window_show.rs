//! Shows the main window once the window-state plugin has restored it.
//!
//! The window starts hidden (P51 §5.6) so it never flashes at the config's place. Tauri runs the
//! `on_window_ready` hooks in the order the plugins are registered, so a plugin registered after
//! [`crate::window_state::plugin`] runs after the restore. The state plugin's own `VISIBLE` flag
//! is off ([`crate::window_state::flags`]): a window saved minimized or hidden (macOS) would
//! otherwise never show again, and an error inside the restore would leave it hidden.

use tauri::Runtime;
use tauri::plugin::{Builder, TauriPlugin};

/// The label of the window the app shows.
pub const MAIN: &str = "main";

/// The plugin: shows the window [`MAIN`] when it is ready, and logs a failure.
#[must_use]
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("theos-window-show")
        .on_window_ready(|window| {
            if window.label() == MAIN
                && let Err(error) = window.show()
            {
                tracing::error!(%error, "the main window could not be shown");
            }
        })
        .build()
}
