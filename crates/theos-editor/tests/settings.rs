//! The settings commands, called end to end through Tauri's IPC on the mock runtime: the user and
//! the project file, the event after a write, the secrets (in the mock credential store) and the
//! refusals. Nothing here touches the real config folder or the real credential store.

mod support;

use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use support::{TestResult, app, app_with, call, copy_fixture, default_app};
use tauri::Listener;
use theos_editor::AppState;

type App = tauri::App<tauri::test::MockRuntime>;
type Window = tauri::WebviewWindow<tauri::test::MockRuntime>;

fn config_app(config: &std::path::Path) -> Result<(App, Window), Box<dyn std::error::Error>> {
    keyring_core::set_default_store(keyring_core::mock::Store::new()?);
    Ok(app_with(
        AppState::new(None).with_config_folder(Some(config.to_path_buf())),
    )?)
}

fn row<'a>(view: &'a Value, key: &str) -> Option<&'a Value> {
    view["pages"].as_array()?.iter().find_map(|page| {
        page["rows"]
            .as_array()?
            .iter()
            .find(|row| row["key"] == key)
    })
}

// AC: CE-39.2
#[test]
fn a_write_reaches_the_file_and_the_event() -> TestResult {
    let config = tempfile::tempdir()?;
    let (app, window) = config_app(config.path())?;
    let (sender, receiver) = mpsc::channel();
    app.listen("settings-changed", move |event| {
        let _ = sender.send(event.payload().to_owned());
    });
    call(
        &window,
        "settings_set",
        json!({ "scope": "user", "key": "appearance.theme", "value": "grid-light" }),
    )
    .map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(config.path().join("settings.toml"))?;
    assert!(text.contains("theme = \"grid-light\""), "{text}");
    let payload = receiver.recv_timeout(Duration::from_secs(5))?;
    let view: Value = serde_json::from_str(&payload)?;
    assert_eq!(
        row(&view, "appearance.theme").map(|r| &r["value"]),
        Some(&json!("grid-light"))
    );

    call(
        &window,
        "settings_reset",
        json!({ "scope": "user", "key": "appearance.theme" }),
    )
    .map_err(|e| e.to_string())?;
    let view = call(&window, "settings_view", json!({})).map_err(|e| e.to_string())?;
    assert_eq!(
        row(&view, "appearance.theme").map(|r| &r["layer"]),
        Some(&json!("default"))
    );
    Ok(())
}

// AC: CE-39.2
#[test]
fn a_project_write_needs_a_project_and_goes_to_its_file() -> TestResult {
    let config = tempfile::tempdir()?;
    let (_app, window) = config_app(config.path())?;
    let error = call(
        &window,
        "settings_rule",
        json!({ "rule": "x", "severity": "warning" }),
    )
    .err()
    .ok_or("a rule was set without a project")?;
    assert_eq!(error["kind"], "no_project");
    let error = call(&window, "settings_open_file", json!({ "scope": "project" }))
        .err()
        .ok_or("a project file opened without a project")?;
    assert_eq!(error["kind"], "no_project");

    let project = tempfile::tempdir()?;
    copy_fixture("editor-codex", project.path())?;
    call(&window, "project_open", json!({ "path": project.path() })).map_err(|e| e.to_string())?;
    let view = call(&window, "settings_view", json!({})).map_err(|e| e.to_string())?;
    let rule = view["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|page| page["rows"].as_array().into_iter().flatten())
        .find(|row| row["kind"] == "rule" && row["class"] == "configurable")
        .and_then(|row| row["id"].as_str().map(str::to_owned))
        .ok_or("no configurable rule")?;
    call(
        &window,
        "settings_rule",
        json!({ "rule": rule, "severity": "warning" }),
    )
    .map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(project.path().join(".theos/settings.toml"))?;
    assert!(text.contains("warning"), "{text}");
    Ok(())
}

// AC: CE-39.3
#[test]
fn a_secret_is_stored_outside_the_files_and_never_shown() -> TestResult {
    let config = tempfile::tempdir()?;
    let (_app, window) = config_app(config.path())?;
    call(
        &window,
        "secret_set",
        json!({ "key": "llm.api_key", "value": "sk-synthetic" }),
    )
    .map_err(|e| e.to_string())?;
    let view = call(&window, "settings_view", json!({})).map_err(|e| e.to_string())?;
    let entry = row(&view, "llm.api_key").ok_or("no llm.api_key row")?;
    assert_eq!(entry["secret_set"], true);
    assert_eq!(entry["value"], Value::Null);
    assert!(!view.to_string().contains("sk-synthetic"));
    assert!(!config.path().join("settings.toml").exists());

    call(&window, "secret_clear", json!({ "key": "llm.api_key" })).map_err(|e| e.to_string())?;
    let view = call(&window, "settings_view", json!({})).map_err(|e| e.to_string())?;
    assert_eq!(
        row(&view, "llm.api_key").map(|r| &r["secret_set"]),
        Some(&json!(false))
    );
    let error = call(
        &window,
        "secret_set",
        json!({ "key": "appearance.theme", "value": "x" }),
    )
    .err()
    .ok_or("a setting that is no secret was stored")?;
    assert_eq!(error["kind"], "setting");
    Ok(())
}

// AC: CE-39.2
#[test]
fn the_project_scope_without_a_project_is_refused_before_any_file_is_read() -> TestResult {
    for (_app, window) in [app()?, default_app()?] {
        for (cmd, args) in [
            (
                "settings_set",
                json!({ "scope": "project", "key": "llm.endpoint", "value": "x" }),
            ),
            (
                "settings_reset",
                json!({ "scope": "project", "key": "llm.endpoint" }),
            ),
            ("settings_open_file", json!({ "scope": "project" })),
        ] {
            let error = call(&window, cmd, args).err().ok_or("it was not refused")?;
            assert_eq!(error["kind"], "no_project", "{cmd}");
        }
    }
    Ok(())
}

// AC: CE-39.5
#[test]
fn settings_theme_answers_the_user_choice_without_the_view() -> TestResult {
    let config = tempfile::tempdir()?;
    let (_app, window) = config_app(config.path())?;
    let theme = call(&window, "settings_theme", json!({})).map_err(|e| e.to_string())?;
    assert_eq!(theme, json!("system"));
    std::fs::write(
        config.path().join("settings.toml"),
        "[appearance]\ntheme = \"grid-light\"\n",
    )?;
    let theme = call(&window, "settings_theme", json!({})).map_err(|e| e.to_string())?;
    assert_eq!(theme, json!("grid-light"));
    Ok(())
}
