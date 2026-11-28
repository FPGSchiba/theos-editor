//! The window of the editor: the chrome per OS, the minimum size, the capabilities and the window
//! state. The parts that need a real window (frameless, restored place) are checked by hand on
//! Windows 11 (P51 §5.7).

use std::path::{Path, PathBuf};

use serde_json::Value;
use tauri::test::{mock_builder, mock_context, noop_assets};
use tauri::{WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_window_state::StateFlags;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A JSON file of the crate, parsed.
fn crate_json(name: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

/// The window `main` of a config file.
fn window_of(name: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let config = crate_json(name)?;
    let windows = config["app"]["windows"]
        .as_array()
        .ok_or("the config has no windows")?;
    let [window] = windows.as_slice() else {
        return Err("the config does not hold exactly one window".into());
    };
    Ok(window.clone())
}

// AC: CE-84.1
#[test]
fn platform_configs_hold_the_chrome() -> TestResult {
    for file in ["tauri.windows.conf.json", "tauri.linux.conf.json"] {
        let window = window_of(file)?;
        assert_eq!(window["decorations"], false, "{file}: decorations");
        assert_eq!(window["shadow"], true, "{file}: shadow");
    }
    let mac = window_of("tauri.macos.conf.json")?;
    assert_eq!(mac["decorations"], true);
    assert_eq!(mac["titleBarStyle"], "Overlay");
    assert_eq!(mac["hiddenTitle"], true);
    assert!(mac["trafficLightPosition"]["x"].is_number());
    assert!(mac["trafficLightPosition"]["y"].is_number());
    Ok(())
}

// AC: CE-84.1
#[test]
fn a_platform_file_replaces_the_windows_array_so_it_holds_the_whole_window() -> TestResult {
    // Tauri merges the platform file over `tauri.conf.json` as a JSON merge patch (RFC 7396):
    // an array is replaced, not merged.
    let base = window_of("tauri.conf.json")?;
    for file in [
        "tauri.windows.conf.json",
        "tauri.linux.conf.json",
        "tauri.macos.conf.json",
    ] {
        let window = window_of(file)?;
        for key in ["label", "title", "width", "height", "minWidth", "minHeight"] {
            assert_eq!(window[key], base[key], "{file}: {key}");
        }
    }
    Ok(())
}

// AC: CE-84.4
#[test]
fn minimum_size_is_1024_by_640() -> TestResult {
    let window = window_of("tauri.conf.json")?;
    assert_eq!(window["minWidth"], 1024);
    assert_eq!(window["minHeight"], 640);
    assert_eq!(window["width"], 1440);
    assert_eq!(window["height"], 900);
    Ok(())
}

// AC: CE-84.1
#[test]
fn capabilities_are_exactly_the_listed_ones() -> TestResult {
    let capability = crate_json("capabilities/main.json")?;
    let mut granted: Vec<&str> = capability["permissions"]
        .as_array()
        .ok_or("no permissions")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    granted.sort_unstable();
    // The resize and maximize events of the restore glyph (`tauri://resize`) are listened to
    // through `core:event:allow-listen`; Tauri has no permission of its own for them.
    let mut listed = vec![
        "dialog:allow-open",
        "core:event:allow-listen",
        "core:event:allow-unlisten",
        "core:window:allow-start-dragging",
        "core:window:allow-minimize",
        "core:window:allow-toggle-maximize",
        "core:window:allow-close",
        "core:window:allow-is-maximized",
        "core:window:allow-internal-toggle-maximize",
        "snap-layout:default",
    ];
    listed.sort_unstable();
    assert_eq!(granted, listed);
    Ok(())
}

// AC: CE-84.4
#[test]
fn window_state_never_restores_decorations() {
    let flags = theos_editor::window_state::flags();
    assert!(!flags.contains(StateFlags::DECORATIONS));
    for kept in [
        StateFlags::SIZE,
        StateFlags::POSITION,
        StateFlags::MAXIMIZED,
    ] {
        assert!(flags.contains(kept), "{kept:?} is not kept");
    }
}

/// A state file in the app's config folder that is removed again when it goes out of scope.
struct StateFile(PathBuf);

impl Drop for StateFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Builds the app with the window-state plugin reading `content` from a state file, and a window
/// that starts undecorated like the config makes it. The window's decorations afterwards.
fn decorated_after_restoring(
    name: &str,
    content: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    let folder = tauri::Manager::path(&mock_builder().build(mock_context(noop_assets()))?)
        .app_config_dir()?;
    std::fs::create_dir_all(&folder)?;
    let file = StateFile(folder.join(name));
    std::fs::write(&file.0, content)?;
    let app = mock_builder()
        .plugin(theos_editor::window_state::builder(name).build())
        .build(mock_context(noop_assets()))?;
    let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .decorations(false)
        .build()?;
    Ok(window.is_decorated()?)
}

// AC: CE-84.4
#[test]
fn a_corrupt_or_old_state_file_starts_cleanly() -> TestResult {
    let old = r#"{"main":{"width":900,"height":700,"x":10,"y":10,"prev_x":0,"prev_y":0,
        "maximized":false,"visible":true,"decorated":true,"fullscreen":false}}"#;
    assert!(!decorated_after_restoring(
        "theos-test-old-state.json",
        old
    )?);
    assert!(!decorated_after_restoring(
        "theos-test-garbage-state.json",
        "{ not json"
    )?);
    Ok(())
}
