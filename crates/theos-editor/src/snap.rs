//! The Windows 11 snap-layout flyout (P51 §5.3). A custom HTML maximize button gets no flyout:
//! Windows needs `HTMAXBUTTON` from `WM_NCHITTEST`. `tauri-plugin-snap-layout` puts a transparent
//! child window over the element with [`BUTTON_ID`] and answers it, measuring the element in the
//! page, so the title bar only has to give its maximize button that id.
//!
//! The plugin does nothing before Windows 11 (build 22000), and its unsafe code stays in its own
//! crate. This module is `cfg(windows)`: other systems have no flyout.

use tauri::Runtime;
use tauri::plugin::TauriPlugin;

/// The DOM id the title bar's maximize button must carry.
pub const BUTTON_ID: &str = "window-maximize";

/// The plugin, pointed at [`BUTTON_ID`]. The cursor stays the arrow, as on a native button.
#[must_use]
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_snap_layout::init()
        .button_id(BUTTON_ID)
        .build()
}
