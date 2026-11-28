//! The Windows snap-layout flyout: the plugin is registered and the maximize button has the
//! place the plugin is pointed at. The flyout itself is checked by hand on Windows 11 (P51 §5.7).
#![cfg(windows)]

use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri_plugin_snap_layout::Snap;
use theos_editor::snap::{self, Rect};

// AC: CE-84.1
#[test]
fn the_app_registers_the_snap_layout_plugin() -> Result<(), Box<dyn std::error::Error>> {
    let app = theos_editor::builder(mock_builder(), None).build(mock_context(noop_assets()))?;
    assert!(
        app.try_state::<Snap<MockRuntime>>().is_some(),
        "the snap-layout plugin did not set up its state"
    );
    Ok(())
}

// AC: CE-84.1
#[test]
fn the_maximize_button_is_the_second_slot_from_the_right_at_full_row_height() {
    let rect = snap::button_rect(1440, 26);
    assert_eq!(
        rect,
        Rect {
            x: 1440 - 2 * 46,
            y: 0,
            width: 46,
            height: 26
        }
    );
    // Maximized, the row is taller; the slot stays 46px wide and second from the right.
    let rect = snap::button_rect(1024, 30);
    assert_eq!((rect.x, rect.width, rect.height), (1024 - 92, 46, 30));
}

// AC: CE-84.1
#[test]
fn the_button_id_is_the_one_the_title_bar_gives_the_maximize_button() {
    assert_eq!(snap::BUTTON_ID, "window-maximize");
}

// AC: CE-84.1
#[test]
fn a_window_narrower_than_two_slots_puts_the_button_at_the_left_edge() {
    assert_eq!(snap::button_rect(60, 26).x, 0);
}
