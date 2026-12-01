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
        for key in [
            "label",
            "title",
            "width",
            "height",
            "minWidth",
            "minHeight",
            "visible",
        ] {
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
        "core:window:allow-destroy",
        "core:window:allow-is-maximized",
        "core:window:allow-internal-toggle-maximize",
    ];
    listed.sort_unstable();
    assert_eq!(granted, listed);
    Ok(())
}

// AC: CE-84.1
#[test]
fn the_snap_layout_permission_is_a_windows_only_capability() -> TestResult {
    // The plugin is a Windows dependency: a capability naming its permission on another platform
    // fails that platform's build ("permission not found").
    let capability = crate_json("capabilities/snap-layout.json")?;
    assert_eq!(capability["platforms"], serde_json::json!(["windows"]));
    assert_eq!(capability["windows"], serde_json::json!(["main"]));
    assert_eq!(
        capability["permissions"],
        serde_json::json!(["snap-layout:default"])
    );
    Ok(())
}

// AC: CE-84.4
#[test]
fn the_window_starts_hidden_and_the_state_flags_leave_visibility_to_the_app() -> TestResult {
    for file in [
        "tauri.conf.json",
        "tauri.windows.conf.json",
        "tauri.linux.conf.json",
        "tauri.macos.conf.json",
    ] {
        assert_eq!(window_of(file)?["visible"], false, "{file}: visible");
    }
    assert!(!theos_editor::window_state::flags().contains(StateFlags::VISIBLE));
    Ok(())
}

// AC: CE-84.4
#[test]
fn the_app_registers_the_window_state_plugin() -> TestResult {
    use tauri::test::{mock_builder, mock_context, noop_assets};
    use tauri_plugin_window_state::AppHandleExt;

    let app = theos_editor::builder(mock_builder(), None).build(mock_context(noop_assets()))?;
    // The flags are tied through `builder_with` -> `window_state::plugin()` -> `flags()`; the
    // plugin's state is private, so the flags are tested on `flags()` itself.
    // `filename` reads the plugin's state and panics when the plugin is not registered.
    assert_ne!(app.handle().filename(), "");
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

// AC: CE-84.4
#[test]
fn the_ready_hooks_run_without_error_for_main_and_other_windows() -> TestResult {
    use tauri::test::{mock_builder, mock_context, noop_assets};
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    // Tauri's mock runtime has `show` as a no-op and `is_visible` always true, so the show itself
    // is checked by hand on Windows 11 (P51 §5.7); that manual check, not this test, is the proof
    // that the show follows the restore. This only proves the ready hooks run without error. It runs the real builder's ready hooks (the
    // state plugin's, then the show plugin's) for the main window and another one.
    let app = theos_editor::builder(mock_builder(), None).build(mock_context(noop_assets()))?;
    for label in [theos_editor::window_show::MAIN, "other"] {
        WebviewWindowBuilder::new(&app, label, WebviewUrl::default())
            .visible(false)
            .build()?;
    }
    Ok(())
}
