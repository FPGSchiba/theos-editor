//! Unit tests of the settings writes; the behaviour over the public API is in
//! `tests/studio/settings.rs`.

use serde_json::json;
use toml_edit::Value;

use super::*;
use crate::command::{CommandError, Scope};
use crate::settings::{DefaultValue, Layers};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A synthetic setting that both layers may hold.
const BOTH: Setting = Setting {
    key: "demo.flag",
    label: "Demo",
    help: "",
    value: ValueType::Bool,
    default: DefaultValue::Bool(false),
    layers: Layers::Both,
};

const OLD: &str = "# synthetic project settings\n[demo]\nother = 1 # keep\n";

/// A workspace on a synthetic content project; `settings` is the project file, if any.
fn workspace(settings: Option<&str>) -> Result<(tempfile::TempDir, Workspace), TestResult2> {
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("theos.toml"),
        "[project]\nname = \"synthetic\"\nkind = \"content\"\nschema_version = 1\n\n[parts]\nenabled = [\"codex\"]\n",
    )?;
    if let Some(text) = settings {
        std::fs::create_dir_all(dir.path().join(".theos"))?;
        std::fs::write(dir.path().join(PROJECT_FILE), text)?;
    }
    let ws = Workspace::open(dir.path())?;
    Ok((dir, ws))
}
type TestResult2 = Box<dyn std::error::Error>;

fn project_text(dir: &tempfile::TempDir) -> Result<String, TestResult2> {
    Ok(std::fs::read_to_string(dir.path().join(PROJECT_FILE))?)
}

#[test]
fn set_project_goes_through_write_and_is_undoable() -> TestResult {
    let (dir, mut ws) = workspace(Some(OLD))?;
    set_with(Target::Project(&mut ws), &BOTH, json!(true))?;
    let text = project_text(&dir)?;
    assert!(text.contains("flag = true"), "{text}");
    assert!(text.contains("other = 1 # keep"), "{text}");
    assert_eq!(ws.undo_entries().len(), 1);
    ws.undo(Scope::Newest)?;
    assert_eq!(project_text(&dir)?, OLD);
    Ok(())
}

#[test]
fn first_project_setting_creates_the_file() -> TestResult {
    let (dir, mut ws) = workspace(None)?;
    assert!(ws.read(PROJECT_FILE)?.is_none());
    set_with(Target::Project(&mut ws), &BOTH, json!(true))?;
    assert_eq!(project_text(&dir)?, "[demo]\nflag = true\n");
    Ok(())
}

#[test]
fn reset_project_removes_the_key() -> TestResult {
    let (dir, mut ws) = workspace(Some("[demo]\nflag = true\nother = 1\n"))?;
    let key = BOTH.key;
    let file = LayerFile::parse(&project_text(&dir)?)?;
    assert!(file.get(key).is_some());
    edit(Target::Project(&mut ws), |f| Ok(f.remove(key)))?;
    assert_eq!(project_text(&dir)?, "[demo]\nother = 1\n");
    Ok(())
}

#[test]
fn stale_base_is_reported() -> TestResult {
    let (dir, mut ws) = workspace(Some(OLD))?;
    let (mut file, base) = read_project(&ws)?;
    file.set(BOTH.key, Value::from(true))?;
    std::fs::write(dir.path().join(PROJECT_FILE), "[changed]\nbehind = 1\n")?;
    let error = commit(&mut ws, base, &file.render());
    assert!(
        matches!(
            error,
            Err(SettingsError::Command(CommandError::Stale { .. }))
        ),
        "{error:?}"
    );
    assert_eq!(project_text(&dir)?, "[changed]\nbehind = 1\n");
    Ok(())
}

#[test]
fn values_are_checked_against_the_type() {
    let theme = setting("appearance.theme").expect("defined");
    assert!(typed(theme, json!("system")).is_ok());
    for bad in [json!("pink"), json!(true), json!(1)] {
        assert!(
            matches!(typed(theme, bad.clone()), Err(SettingsError::Type { .. })),
            "{bad}"
        );
    }
    assert!(matches!(
        typed(&BOTH, json!("yes")),
        Err(SettingsError::Type { .. })
    ));
}

// AC: CE-39.4
#[test]
fn clearing_a_folder_resets_it() -> TestResult {
    let dir = tempfile::tempdir()?;
    set(
        Target::User(dir.path()),
        "binaries_root",
        json!("/some/folder"),
    )?;
    let path = dir.path().join(USER_FILE);
    assert!(std::fs::read_to_string(&path)?.contains("binaries_root"));
    set(Target::User(dir.path()), "binaries_root", json!(""))?;
    let text = std::fs::read_to_string(&path)?;
    assert!(!text.contains("binaries_root"), "{text}");
    Ok(())
}

// AC: CE-39.4
#[test]
fn whitespace_only_value_resets() -> TestResult {
    let dir = tempfile::tempdir()?;
    set(
        Target::User(dir.path()),
        "llm.endpoint",
        json!("http://localhost:1234/v1"),
    )?;
    let path = dir.path().join(USER_FILE);
    assert!(std::fs::read_to_string(&path)?.contains("endpoint"));
    set(Target::User(dir.path()), "llm.endpoint", json!("  \t"))?;
    let text = std::fs::read_to_string(&path)?;
    assert!(!text.contains("endpoint"), "{text}");
    Ok(())
}
