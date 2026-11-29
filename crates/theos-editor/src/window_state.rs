//! The window's place between starts: size, position and maximized state, saved when the window
//! closes and restored before it shows, by `tauri-plugin-window-state`.
//!
//! The window's decorations are not part of it: the config decides them per OS (P51 §5.2), and a
//! state file from an older build must never bring the OS title bar back.

use tauri::Runtime;
use tauri::plugin::TauriPlugin;
use tauri_plugin_window_state::{Builder, StateFlags};

/// What the state keeps: everything the plugin knows except the decorations and the visibility
/// (the app shows the window itself, see [`crate::window_show`]).
#[must_use]
pub fn flags() -> StateFlags {
    StateFlags::all() - StateFlags::DECORATIONS - StateFlags::VISIBLE
}

/// The plugin with [`flags`] and the plugin's default state file.
#[must_use]
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new().with_state_flags(flags()).build()
}
