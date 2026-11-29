//! The Windows snap-layout flyout: the plugin is registered by the app's builder. The flyout
//! itself is checked by hand on Windows 11 (P51 §5.7).
#![cfg(windows)]

use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri_plugin_snap_layout::Snap;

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
