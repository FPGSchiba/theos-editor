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

// AC: CE-39.2
#[test]
fn without_a_config_folder_the_user_file_is_refused() -> TestResult {
    let (_app, window) = app_with(AppState::new(None).with_config_folder(None))?;
    for (cmd, args) in [
        (
            "settings_set",
            json!({ "scope": "user", "key": "appearance.theme", "value": "grid-light" }),
        ),
        ("settings_open_file", json!({ "scope": "user" })),
    ] {
        let error = call(&window, cmd, args).err().ok_or("it was not refused")?;
        assert_eq!(error["kind"], "setting", "{cmd}: {error}");
    }
    Ok(())
}

// AC: CE-39.2
#[test]
fn a_user_file_that_cannot_be_made_is_an_io_error_and_nothing_is_opened() -> TestResult {
    let blocker = tempfile::tempdir()?;
    // The config "folder" is a file, so the user file cannot be created below it.
    let config = blocker.path().join("config");
    std::fs::write(&config, "")?;
    let (_app, window) = config_app(&config)?;
    let error = call(&window, "settings_open_file", json!({ "scope": "user" }))
        .err()
        .ok_or("a file below a file was created")?;
    assert_eq!(error["kind"], "io", "{error}");
    Ok(())
}

// AC: CE-39.3
#[test]
fn a_secret_without_a_credential_store_is_a_secret_error() -> TestResult {
    let config = tempfile::tempdir()?;
    let (_app, window) =
        app_with(AppState::new(None).with_config_folder(Some(config.path().to_path_buf())))?;
    keyring_core::unset_default_store();
    for (cmd, args) in [
        ("secret_set", json!({ "key": "llm.api_key", "value": "x" })),
        ("secret_clear", json!({ "key": "llm.api_key" })),
    ] {
        let error = call(&window, cmd, args).err().ok_or("it was not refused")?;
        assert_eq!(error["kind"], "secret", "{cmd}: {error}");
    }
    let view = call(&window, "settings_view", json!({})).map_err(|e| e.to_string())?;
    assert_eq!(
        row(&view, "llm.api_key").map(|r| &r["secret_set"]),
        Some(&Value::Null)
    );
    Ok(())
}

// AC: CE-39.2
#[test]
fn a_rule_severity_is_set_reset_and_a_guardrail_is_refused() -> TestResult {
    let config = tempfile::tempdir()?;
    let (_app, window) = config_app(config.path())?;
    let error = call(&window, "settings_rule_reset", json!({ "rule": "x" }))
        .err()
        .ok_or("a rule was reset without a project")?;
    assert_eq!(error["kind"], "no_project");

    let project = tempfile::tempdir()?;
    copy_fixture("editor-codex", project.path())?;
    call(&window, "project_open", json!({ "path": project.path() })).map_err(|e| e.to_string())?;
    let view = call(&window, "settings_view", json!({})).map_err(|e| e.to_string())?;
    let rule_of = |class: &str| {
        view["pages"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|page| page["rows"].as_array().into_iter().flatten())
            .find(|row| row["kind"] == "rule" && row["class"] == class)
            .and_then(|row| row["id"].as_str().map(str::to_owned))
    };
    let configurable = rule_of("configurable").ok_or("no configurable rule")?;
    let guardrail = rule_of("guardrail").ok_or("no guardrail")?;
    call(
        &window,
        "settings_rule",
        json!({ "rule": configurable, "severity": "warning" }),
    )
    .map_err(|e| e.to_string())?;
    call(
        &window,
        "settings_rule_reset",
        json!({ "rule": configurable }),
    )
    .map_err(|e| e.to_string())?;
    let error = call(&window, "settings_rule_reset", json!({ "rule": guardrail }))
        .err()
        .ok_or("a guardrail was reset")?;
    assert_eq!(error["kind"], "setting", "{error}");
    Ok(())
}

// AC: CE-39.1
#[test]
fn the_view_shows_every_kind_of_generator_state() -> TestResult {
    let config = tempfile::tempdir()?;
    let (_app, window) = config_app(config.path())?;
    let project = tempfile::tempdir()?;
    copy_fixture("editor-codex", project.path())?;
    std::fs::create_dir_all(project.path().join(".theos"))?;
    std::fs::write(
        project.path().join(".theos/settings.toml"),
        r#"[generators.a]
adapter = "builtin"
generator = "no-such-builtin"
produces = ["image"]
[generators.b]
adapter = "process"
command = ["no-such-program-theos"]
produces = ["image"]
[generators.c]
adapter = "comfyui"
url = "http://127.0.0.1:8188"
produces = ["image"]
[generators.d]
adapter = "nope"
"#,
    )?;
    call(&window, "project_open", json!({ "path": project.path() })).map_err(|e| e.to_string())?;
    let view = call(&window, "settings_view", json!({})).map_err(|e| e.to_string())?;
    let text = view.to_string();
    for state in [
        "unknown_builtin",
        "command_not_found",
        "configured",
        "invalid",
    ] {
        assert!(text.contains(state), "{state} missing in {text}");
    }
    Ok(())
}
