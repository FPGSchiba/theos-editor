//! The Windows 11 snap-layout flyout (P51 §5.3). A custom HTML maximize button gets no flyout:
//! Windows needs `HTMAXBUTTON` from `WM_NCHITTEST`. `tauri-plugin-snap-layout` puts a transparent
//! child window over the element with [`BUTTON_ID`] and answers it, measuring the element in the
//! page, so the title bar only has to give its maximize button that id and keep its place.
//!
//! The plugin does nothing before Windows 11 (build 22000), and its unsafe code stays in its own
//! crate. This module is `cfg(windows)`: other systems have no flyout.

use tauri::Runtime;
use tauri::plugin::TauriPlugin;

/// The DOM id the title bar gives its maximize button.
pub const BUTTON_ID: &str = "window-maximize";

/// The width of a window control, in CSS pixels.
pub const BUTTON_WIDTH: u32 = 46;

/// The maximize button is the second control from the right: minimize, maximize, close.
const SLOT_FROM_RIGHT: u32 = 2;

/// A rectangle in CSS pixels, relative to the window's top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Distance from the left edge.
    pub x: u32,
    /// Distance from the top edge.
    pub y: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

/// Where the maximize button sits in a window `window_width` wide whose title-bar row is
/// `row_height` high: the second [`BUTTON_WIDTH`] slot from the right edge, the full row height.
/// In a window narrower than two slots it sits at the left edge.
#[must_use]
pub fn button_rect(window_width: u32, row_height: u32) -> Rect {
    Rect {
        x: window_width.saturating_sub(SLOT_FROM_RIGHT * BUTTON_WIDTH),
        y: 0,
        width: BUTTON_WIDTH,
        height: row_height,
    }
}

/// The plugin, pointed at [`BUTTON_ID`]. The cursor stays the arrow, as on a native button.
#[must_use]
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    tracing::debug!(button = BUTTON_ID, "snap-layout flyout");
    tauri_plugin_snap_layout::init()
        .button_id(BUTTON_ID)
        .build()
}
