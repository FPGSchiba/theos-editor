//! The manuscript editor's commands, called end to end through Tauri's IPC on the mock runtime.

mod support;

use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use support::{TestResult, app, call, copy_fixture, default_app};
use tauri::Listener;
use tauri::WebviewWindow;
use tauri::test::MockRuntime;
use theos_editor::ipc::record::draft_unless_busy;
use theos_studio::Workspace;

type Window = WebviewWindow<MockRuntime>;

const FLOOR: &str = "world/hearth/f04-choir-hall.md";
const SCRIPT: &str = "story/scripts/S-004.md";

/// The fixture copied to a temporary folder and opened in the app.
fn opened()
-> Result<(tempfile::TempDir, tauri::App<MockRuntime>, Window), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    copy_fixture("editor-codex", temp.path())?;
    let (app, window) = app()?;
    call(&window, "project_open", json!({ "path": temp.path() }))
        .map_err(|error| format!("the project does not open: {error}"))?;
    Ok((temp, app, window))
}

/// A call that must succeed: the answer, or the error as text.
fn ok(window: &Window, cmd: &str, args: Value) -> Result<Value, String> {
    call(window, cmd, args).map_err(|error| format!("{cmd} failed: {error}"))
}

fn text_of(value: &Value, key: &str) -> Result<String, String> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("no `{key}` in {value}"))
}

fn open_record(window: &Window, path: &str) -> Result<(String, String), String> {
    let opened = ok(window, "record_open", json!({ "path": path }))?;
    Ok((text_of(&opened, "text")?, text_of(&opened, "base")?))
}

/// The floor with one word added inside its first paragraph.
fn floor_with_a_word(text: &str) -> String {
    text.replacen("have turned", "have quietly turned", 1)
}

// AC: CE-34.1
// AC: CE-34.3
#[test]
fn record_save_then_undo_round_trips_bytes() -> TestResult {
    let (temp, _app, window) = opened()?;
    let file = temp.path().join(FLOOR);
    let before = std::fs::read(&file)?;
    let (text, base) = open_record(&window, FLOOR)?;
    let changed = floor_with_a_word(&text);
    assert_ne!(changed, text);

    let saved = ok(
        &window,
        "record_save",
        json!({ "path": FLOOR, "base": base, "text": changed }),
    )?;
    assert_eq!(std::fs::read_to_string(&file)?, changed);
    assert_ne!(text_of(&saved, "base")?, base);
    assert!(saved["findings"].is_array() && saved["introduced"].is_array());

    let undone = ok(&window, "record_undo", json!({ "path": FLOOR }))?;
    assert_eq!(undone["text"], json!(text));
    assert_eq!(std::fs::read(&file)?, before, "undo restores the bytes");
    assert_eq!(text_of(&undone, "base")?, base);

    let redone = ok(&window, "record_redo", json!({ "path": FLOOR }))?;
    assert_eq!(redone["text"], json!(changed));
    assert_eq!(std::fs::read_to_string(&file)?, changed);
    Ok(())
}

// AC: CE-35.2
#[test]
fn record_draft_reports_a_dangling_link() -> TestResult {
    let (_temp, _app, window) = opened()?;
    let (text, _) = open_record(&window, FLOOR)?;
    let draft = ok(
        &window,
        "record_draft",
        json!({ "path": FLOOR, "text": text.replacen("have turned", "have [[nowhere]] turned", 1) }),
    )?;
    let links = draft["links"].as_array().ok_or("no links")?;
    let dangling = links
        .iter()
        .find(|link| link["id"] == "nowhere")
        .ok_or("the link is missing")?;
    assert!(dangling["target"].is_null(), "{dangling}");
    let findings = draft["findings"].as_array().ok_or("no findings")?;
    assert!(
        findings.iter().any(|f| f["severity"] == "error"
            && f["message"].as_str().is_some_and(|m| m.contains("nowhere"))),
        "{findings:?}"
    );
    Ok(())
}

// AC: CE-35.1
#[test]
fn record_suggest_by_slot() -> TestResult {
    let (_temp, _app, window) = opened()?;
    let (text, _) = open_record(&window, SCRIPT)?;
    let at = text.replacen("at:: [[f04-choir-hall]]", "at:: [[f0", 1);
    let offset = at
        .find("[[f0")
        .map(|byte| at[..byte + 4].encode_utf16().count())
        .ok_or("no link")?;
    let suggested = ok(
        &window,
        "record_suggest",
        json!({ "path": SCRIPT, "text": at, "offset": offset, "query": "f0" }),
    )?;
    assert!(
        suggested["slot"].as_str().is_some_and(|s| s.contains("at")),
        "{suggested}"
    );
    assert!(
        suggested["kinds"]
            .as_array()
            .is_some_and(|kinds| kinds.contains(&json!("floor"))),
        "{suggested}"
    );
    let hits = suggested["hits"].as_array().ok_or("no hits")?;
    assert!(hits.iter().any(|h| h["id"] == "f04-choir-hall"), "{hits:?}");

    let (floor, _) = open_record(&window, FLOOR)?;
    let prose = floor.replacen("have turned", "have [[f0 turned", 1);
    let offset = prose
        .find("[[f0")
        .map(|byte| prose[..byte + 4].encode_utf16().count())
        .ok_or("no link")?;
    let anywhere = ok(
        &window,
        "record_suggest",
        json!({ "path": FLOOR, "text": prose, "offset": offset, "query": "f0" }),
    )?;
    let kinds = anywhere["kinds"].as_array().ok_or("no kinds")?;
    assert!(kinds.len() > 1, "a prose link may name any kind: {kinds:?}");
    Ok(())
}

#[test]
fn record_save_stale_and_rejected_errors_have_their_kinds() -> TestResult {
    let (temp, _app, window) = opened()?;
    let (text, base) = open_record(&window, FLOOR)?;

    let rejected = call(
        &window,
        "record_save",
        json!({ "path": FLOOR, "base": base,
                "text": text.replacen("Hum with me", "Hum with the playtest me", 1) }),
    )
    .err()
    .ok_or("a developer word in a voice block was saved")?;
    assert_eq!(rejected["kind"], "rejected", "{rejected}");
    let findings = rejected["findings"].as_array().ok_or("no findings")?;
    assert!(!findings.is_empty(), "{rejected}");

    let stale = call(
        &window,
        "record_save",
        json!({ "path": FLOOR, "base": "0".repeat(64), "text": floor_with_a_word(&text) }),
    )
    .err()
    .ok_or("a stale save went through")?;
    assert_eq!(stale["kind"], "stale", "{stale}");
    assert!(stale["findings"].is_null());

    let nothing = call(&window, "record_undo", json!({ "path": FLOOR }))
        .err()
        .ok_or("nothing to undo, yet it undid")?;
    assert_eq!(nothing["kind"], "nothing_to_undo", "{nothing}");

    std::fs::remove_file(temp.path().join(FLOOR))?;
    let gone = call(
        &window,
        "record_save",
        json!({ "path": FLOOR, "base": base, "text": text }),
    )
    .err()
    .ok_or("a save of a deleted file went through")?;
    assert_eq!(gone["kind"], "deleted", "{gone}");
    Ok(())
}

// AC: CE-34.2
#[test]
fn record_merge_clean_and_conflicts() -> TestResult {
    let (_temp, _app, window) = opened()?;
    let clean = ok(
        &window,
        "record_merge",
        json!({ "base": "a\nb\nc\n", "mine": "A\nb\nc\n", "theirs": "a\nb\nC\n" }),
    )?;
    assert_eq!(clean, json!({ "kind": "clean", "text": "A\nb\nC\n" }));
    let conflicts = ok(
        &window,
        "record_merge",
        json!({ "base": "a\n", "mine": "x\n", "theirs": "y\n" }),
    )?;
    assert_eq!(conflicts["kind"], "conflicts");
    assert_eq!(conflicts["text"], "x\n");
    assert_eq!(conflicts["regions"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[test]
fn record_draft_skips_while_the_workspace_is_held() -> TestResult {
    let temp = tempfile::tempdir()?;
    copy_fixture("editor-codex", temp.path())?;
    let held = Mutex::new(Some(Workspace::open(temp.path())?));
    let text = std::fs::read_to_string(temp.path().join(FLOOR))?;
    {
        let _holder = held.lock().map_err(|e| e.to_string())?;
        assert!(draft_unless_busy(&held, FLOOR, &text)?.is_none());
    }
    assert!(draft_unless_busy(&held, FLOOR, &text)?.is_some());
    Ok(())
}

// AC: CE-34.2
#[test]
fn a_change_on_disk_emits_files_changed() -> TestResult {
    let (temp, app, _window) = opened()?;
    let (sender, receiver) = mpsc::channel();
    app.listen("files-changed", move |_| {
        let _ = sender.send(());
    });
    // Let the watcher settle, then change a record file.
    std::thread::sleep(Duration::from_millis(500));
    let file = temp.path().join(FLOOR);
    let text = std::fs::read_to_string(&file)? + "\nA synthetic line added by the test.\n";
    std::fs::write(&file, text)?;
    receiver
        .recv_timeout(Duration::from_secs(15))
        .map_err(|error| format!("no files-changed event: {error}"))?;
    Ok(())
}

#[test]
fn record_commands_need_a_project() -> TestResult {
    let (_app, window) = default_app()?;
    let refused = call(&window, "record_open", json!({ "path": FLOOR }))
        .err()
        .ok_or("a record opened without a project")?;
    assert_eq!(refused["kind"], "no_project", "{refused}");
    assert!(refused["findings"].is_null());
    Ok(())
}

/// Every record command refuses arguments of the wrong shape before it touches the project.
#[test]
fn record_commands_refuse_malformed_arguments() -> TestResult {
    let (_temp, _app, window) = opened()?;
    for cmd in [
        "record_open",
        "record_draft",
        "record_suggest",
        "record_patch",
        "record_save",
        "record_undo",
        "record_redo",
        "record_merge",
    ] {
        let refused = call(&window, cmd, json!({ "path": 7 }))
            .err()
            .ok_or_else(|| format!("{cmd} accepted malformed arguments"))?;
        assert!(refused.is_string(), "{cmd}: {refused}");
    }
    Ok(())
}

// AC: CE-34.1
#[test]
fn record_patch_applies_ops_and_refuses_a_bad_key() -> TestResult {
    let (_temp, _app, window) = opened()?;
    let (text, _) = open_record(&window, FLOOR)?;
    let patched = ok(
        &window,
        "record_patch",
        json!({ "path": FLOOR, "text": text,
                "ops": [{ "op": "set", "key": "status",
                          "value": { "type": "text", "value": "canon" } }] }),
    )?;
    let patched = patched.as_str().ok_or("the patched text is not a string")?;
    assert!(patched.contains("status: canon"), "{patched}");
    let tail = &text[text.len() - 100..];
    assert!(patched.ends_with(tail), "the body is untouched");

    let refused = call(
        &window,
        "record_patch",
        json!({ "path": FLOOR, "text": text, "ops": [{ "op": "remove", "key": "Bad Key" }] }),
    )
    .err()
    .ok_or("a bad key was patched")?;
    assert_eq!(refused["kind"], "patch", "{refused}");
    Ok(())
}

// AC: CE-34.3
#[test]
fn record_commands_without_a_project_refuse_each_with_no_project() -> TestResult {
    let (_app, window) = default_app()?;
    for (cmd, args) in [
        ("record_draft", json!({ "path": FLOOR, "text": "" })),
        (
            "record_suggest",
            json!({ "path": FLOOR, "text": "", "offset": 0, "query": "" }),
        ),
        (
            "record_patch",
            json!({ "path": FLOOR, "text": "", "ops": [] }),
        ),
        (
            "record_save",
            json!({ "path": FLOOR, "base": "0", "text": "" }),
        ),
        ("record_undo", json!({ "path": FLOOR })),
        ("record_redo", json!({ "path": FLOOR })),
    ] {
        let refused = call(&window, cmd, args)
            .err()
            .ok_or_else(|| format!("{cmd} worked without a project"))?;
        assert_eq!(refused["kind"], "no_project", "{cmd}: {refused}");
    }
    Ok(())
}

#[test]
fn a_draft_check_survives_a_poisoned_workspace_lock() {
    let workspace = std::sync::Arc::new(Mutex::new(None::<Workspace>));
    let held = std::sync::Arc::clone(&workspace);
    let _ = std::thread::spawn(move || {
        let _guard = held.lock();
        panic!("synthetic panic that poisons the lock");
    })
    .join();
    assert!(workspace.is_poisoned());
    let refused = draft_unless_busy(&workspace, FLOOR, "");
    assert_eq!(refused, Err(theos_editor::IpcError::NoProject));
}

// AC: CE-34.3
/// What the page cache can rely on after a save (P12 final review R1-1): P06's `Write` indexes the
/// file it wrote, so a sync after the save finds the file's hash already indexed and does not list
/// it as changed. The UI reloads a tab's page after its own save and command undo or redo itself.
#[test]
fn a_sync_after_record_save_does_not_list_the_saved_file() -> TestResult {
    let (_temp, _app, window) = opened()?;
    let (text, base) = open_record(&window, FLOOR)?;
    ok(
        &window,
        "record_save",
        json!({ "path": FLOOR, "base": base, "text": floor_with_a_word(&text) }),
    )?;
    let synced = ok(&window, "project_sync", json!({ "reason": "reload" }))?;
    let changed = synced["changed"].as_array().ok_or("no changed list")?;
    assert!(changed.iter().all(|file| file["path"] != FLOOR), "{synced}");
    assert_eq!(synced["removed"], json!([]), "{synced}");
    ok(&window, "record_undo", json!({ "path": FLOOR }))?;
    let synced = ok(&window, "project_sync", json!({ "reason": "reload" }))?;
    let changed = synced["changed"].as_array().ok_or("no changed list")?;
    assert!(
        changed.iter().all(|file| file["path"] != FLOOR),
        "a command undo is indexed by P06 too: {synced}"
    );
    Ok(())
}
