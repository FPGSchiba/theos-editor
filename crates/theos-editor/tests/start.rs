//! The Start commands: recent and pinned projects, the machine, and closing, called end to end
//! through Tauri's IPC on the mock runtime.

mod support;

use serde_json::{Value, json};
use support::{TestResult, app, app_with, call, copy_fixture, default_app};
use theos_editor::AppState;

/// A synthetic project folder of `kind`, with just a `theos.toml`.
fn synthetic(folder: &std::path::Path, kind: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(
        folder.join("theos.toml"),
        format!("[project]\nname = \"Synthetic\"\nkind = \"{kind}\"\nschema_version = 1\n"),
    )
}

fn rows<'a>(view: &'a Value, list: &str) -> &'a [Value] {
    view[list].as_array().map_or(&[], Vec::as_slice)
}

// AC: CE-38.1
#[test]
fn missing_folder_is_a_missing_row() -> TestResult {
    let data = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let project = temp.path().join("project");
    copy_fixture("editor-codex", &project)?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    call(&window, "project_open", json!({ "path": project }))
        .map_err(|error| format!("{error}"))?;
    call(&window, "project_close", json!({})).map_err(|error| format!("{error}"))?;
    let view = call(&window, "start_view", json!({})).map_err(|error| format!("{error}"))?;
    let recent = rows(&view, "recent");
    assert_eq!(recent.len(), 1, "{view}");
    assert_eq!(recent[0]["state"], "openable");
    assert_eq!(recent[0]["records"], 22);

    // The folder goes away: the row stays, as Missing, and is never removed on its own.
    std::fs::remove_dir_all(&project)?;
    let view = call(&window, "start_view", json!({})).map_err(|error| format!("{error}"))?;
    assert_eq!(rows(&view, "recent")[0]["state"], "missing", "{view}");

    // A folder without theos.toml is missing too; Remove takes the row off.
    std::fs::create_dir_all(&project)?;
    let view = call(&window, "start_view", json!({})).map_err(|error| format!("{error}"))?;
    assert_eq!(rows(&view, "recent")[0]["state"], "missing", "{view}");
    call(&window, "recent_remove", json!({ "path": project })).map_err(|e| format!("{e}"))?;
    let view = call(&window, "start_view", json!({})).map_err(|error| format!("{error}"))?;
    assert!(rows(&view, "recent").is_empty(), "{view}");
    Ok(())
}

// AC: CE-38.4
#[test]
fn game_and_tool_need_the_engine() -> TestResult {
    let data = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    for kind in ["game", "tool"] {
        let folder = temp.path().join(kind);
        synthetic(&folder, kind)?;
        let error = call(&window, "project_open", json!({ "path": folder }))
            .err()
            .ok_or("a game or tool project opened")?;
        assert_eq!(error["kind"], "needs_engine", "{error}");
        assert!(error["message"].as_str().unwrap_or("").contains(kind));
        call(&window, "project_pin", json!({ "path": folder })).map_err(|e| format!("{e}"))?;
    }
    let view = call(&window, "start_view", json!({})).map_err(|error| format!("{error}"))?;
    let pinned = rows(&view, "pinned");
    assert_eq!(pinned.len(), 2, "{view}");
    assert!(
        pinned.iter().all(|row| row["state"] == "needs_engine"),
        "{view}"
    );
    assert_eq!(view["machine"]["engine"], false);
    Ok(())
}

#[test]
fn pin_unpin_and_clear_keep_the_pinned_rows() -> TestResult {
    let data = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let folder = temp.path().join("project");
    synthetic(&folder, "content")?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    call(&window, "project_pin", json!({ "path": folder })).map_err(|e| format!("{e}"))?;
    call(&window, "recent_clear", json!({})).map_err(|e| format!("{e}"))?;
    let view = call(&window, "start_view", json!({})).map_err(|e| format!("{e}"))?;
    assert_eq!(rows(&view, "pinned").len(), 1, "{view}");
    assert_eq!(rows(&view, "pinned")[0]["state"], "openable");
    call(&window, "project_unpin", json!({ "path": folder })).map_err(|e| format!("{e}"))?;
    let view = call(&window, "start_view", json!({})).map_err(|e| format!("{e}"))?;
    assert!(rows(&view, "pinned").is_empty(), "{view}");
    Ok(())
}

#[test]
fn opening_records_the_project_and_last_project_follows() -> TestResult {
    let data = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let project = temp.path().join("project");
    copy_fixture("editor-codex", &project)?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    call(&window, "project_open", json!({ "path": project })).map_err(|e| format!("{e}"))?;
    let last = call(&window, "project_last", json!({})).map_err(|e| format!("{e}"))?;
    let view = call(&window, "start_view", json!({})).map_err(|e| format!("{e}"))?;
    assert_eq!(rows(&view, "recent")[0]["path"], last, "{view}");
    Ok(())
}

#[test]
fn closing_without_a_project_is_fine_and_drops_the_workspace() -> TestResult {
    // The default app keeps its state file in the real data folder: close touches no file.
    let (_default, window) = default_app()?;
    call(&window, "project_close", json!({})).map_err(|e| format!("{e}"))?;
    let (_app, window) = app()?;
    call(&window, "project_close", json!({})).map_err(|e| format!("{e}"))?;
    let error = call(&window, "project_sync", json!({ "reason": "reload" }))
        .err()
        .ok_or("synced without a project")?;
    assert_eq!(error["kind"], "no_project");
    Ok(())
}

#[test]
fn create_manifest_and_adopt_open_the_project() -> TestResult {
    let data = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    let spec = json!({ "name": "Fresh", "kind": "content", "parts": ["maps"],
        "start": "skeleton", "git": false, "remote": null });
    let text =
        call(&window, "project_manifest", json!({ "spec": spec })).map_err(|e| format!("{e}"))?;
    assert!(
        text.as_str().unwrap_or("").contains("name = \"Fresh\""),
        "{text}"
    );
    let created = call(
        &window,
        "project_create",
        json!({ "location": temp.path(), "spec": spec }),
    )
    .map_err(|e| format!("{e}"))?;
    assert_eq!(created["project"]["name"], "Fresh", "{created}");
    assert_eq!(created["hook_installed"], false);
    let on_disk = std::fs::read_to_string(temp.path().join("Fresh").join("theos.toml"))?;
    assert_eq!(text.as_str(), Some(on_disk.as_str()));

    // A refused form is a new_project error.
    let error = call(
        &window,
        "project_create",
        json!({ "location": temp.path(), "spec": { "name": "G", "kind": "game", "parts": [],
            "start": "empty", "git": false, "remote": null } }),
    )
    .err()
    .ok_or("a game project was created")?;
    assert_eq!(error["kind"], "new_project", "{error}");

    // Adopting a plain folder writes the manifest and opens it.
    let plain = temp.path().join("plain");
    std::fs::create_dir(&plain)?;
    std::fs::write(plain.join("keep.md"), "kept\n")?;
    let view = call(
        &window,
        "project_adopt",
        json!({ "folder": plain, "name": "Plain", "parts": [] }),
    )
    .map_err(|e| format!("{e}"))?;
    assert_eq!(view["name"], "Plain", "{view}");
    assert_eq!(std::fs::read_to_string(plain.join("keep.md"))?, "kept\n");
    Ok(())
}

// AC: CE-38.4
#[test]
fn refused_game_project_is_listed_as_needs_engine() -> TestResult {
    let data = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let content = temp.path().join("content");
    copy_fixture("editor-codex", &content)?;
    let game = temp.path().join("game");
    synthetic(&game, "game")?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    call(&window, "project_open", json!({ "path": content })).map_err(|e| format!("{e}"))?;
    let last = call(&window, "project_last", json!({})).map_err(|e| format!("{e}"))?;
    call(&window, "project_open", json!({ "path": game }))
        .err()
        .ok_or("game opened")?;
    assert_eq!(
        call(&window, "project_last", json!({})).map_err(|e| format!("{e}"))?,
        last
    );
    let view = call(&window, "start_view", json!({})).map_err(|e| format!("{e}"))?;
    let listed = rows(&view, "recent")
        .iter()
        .find(|row| row["kind"] == "game")
        .ok_or("the refused project is not listed")?;
    assert_eq!(listed["state"], "needs_engine", "{view}");
    Ok(())
}

#[test]
fn removed_project_is_not_auto_opened() -> TestResult {
    let data = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let project = temp.path().join("project");
    copy_fixture("editor-codex", &project)?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    call(&window, "project_open", json!({ "path": project })).map_err(|e| format!("{e}"))?;
    call(&window, "recent_remove", json!({ "path": project })).map_err(|e| format!("{e}"))?;
    let last = call(&window, "project_last", json!({})).map_err(|e| format!("{e}"))?;
    assert_eq!(last, Value::Null);
    Ok(())
}

// AC: CE-38.2
#[test]
fn start_view_lists_every_part_of_the_content_build_in_order() -> TestResult {
    let (_app, window) = default_app()?;
    let view = call(&window, "start_view", json!({})).map_err(|e| format!("{e}"))?;
    let served: Vec<(String, bool)> = rows(&view, "parts")
        .iter()
        .map(|part| {
            (
                part["id"].as_str().unwrap_or_default().to_owned(),
                part["always"].as_bool().unwrap_or_default(),
            )
        })
        .collect();
    let expected: Vec<(String, bool)> = theos_studio::parts::content()
        .iter()
        .map(|part| (part.id.to_owned(), part.always))
        .collect();
    assert_eq!(served, expected, "{view}");
    for part in rows(&view, "parts") {
        assert!(
            part["label"]
                .as_str()
                .is_some_and(|label| !label.is_empty()),
            "{part}"
        );
    }
    let mcp = rows(&view, "parts").iter().find(|part| part["id"] == "mcp");
    assert_eq!(mcp.map(|part| &part["label"]), Some(&json!("MCP server")));
    Ok(())
}

// AC: CE-38.1
#[test]
fn the_machine_names_the_comfyui_of_the_project_settings() -> TestResult {
    let config = tempfile::tempdir()?;
    let temp = tempfile::tempdir()?;
    let project = temp.path().join("project");
    copy_fixture("editor-codex", &project)?;
    std::fs::create_dir_all(project.join(".theos"))?;
    std::fs::write(
        project.join(".theos/settings.toml"),
        "[generators.local]\nadapter = \"comfyui\"\nurl = \"http://127.0.0.1:8188\"\nproduces = [\"image\"]\n",
    )?;
    let (_app, window) =
        app_with(AppState::new(None).with_config_folder(Some(config.path().to_path_buf())))?;
    call(&window, "project_open", json!({ "path": project })).map_err(|e| format!("{e}"))?;
    let view = call(&window, "start_view", json!({})).map_err(|e| format!("{e}"))?;
    assert_eq!(
        view["machine"]["comfyui"], "http://127.0.0.1:8188",
        "{view}"
    );
    Ok(())
}
