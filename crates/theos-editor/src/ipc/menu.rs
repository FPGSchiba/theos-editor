//! The native menu: the UI sends the model it resolves, and on macOS Rust builds the menu from it.

use tauri::State;

use super::error::IpcError;
use super::timed;
use crate::menu::{MenuModel, Sink};

/// Sets the native menu from `model` (macOS; Windows and Linux have no native menu and build
/// nothing). A click on one of its items emits `menu://command` with the command's id.
///
/// # Errors
///
/// Never today: a menu that cannot be built is logged, as the build runs on the main thread after
/// the command has answered.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn menu_set(sink: State<'_, Sink>, model: MenuModel) -> Result<(), IpcError> {
    timed("menu_set", || sink.set(model));
    Ok(())
}
