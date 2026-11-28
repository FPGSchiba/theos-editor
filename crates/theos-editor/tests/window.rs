//! The window of the editor: the chrome per OS, the minimum size, the capabilities and the window
//! state. The parts that need a real window (frameless, restored place) are checked by hand on
//! Windows 11 (P51 §5.7).

use std::path::Path;

use serde_json::Value;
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
    // Tauri merges a platform file as a JSON merge patch (RFC 7396): the windows array is
    // replaced, so each file repeats the base keys.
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
