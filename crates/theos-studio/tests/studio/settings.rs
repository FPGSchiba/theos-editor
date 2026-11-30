//! Writing a setting: the checks before the write, the user file, the project file through the
//! command layer, and the verdict on a hand-written file (CE-39.2, CE-39.3, CE-39.4).

use serde_json::json;
use theos_content::Severity;
use theos_studio::settings::write::{Target, reset, reset_rule, set, set_rule};
use theos_studio::settings::{Layer, SettingsError};
use theos_studio::{CommandError, Scope, Workspace, Write};

use crate::common::{Error, TempProject, TestResult, base_of, files, holds, open};

const SETTINGS: &str = ".theos/settings.toml";
const USER_TEXT: &str = "# my settings\n[appearance]\ntheme = \"system\" # follows the OS\n";

fn user_dir(text: Option<&str>) -> Result<tempfile::TempDir, Error> {
    let dir = tempfile::tempdir()?;
    if let Some(text) = text {
        std::fs::write(dir.path().join("settings.toml"), text)?;
    }
    Ok(dir)
}

fn user_text(dir: &tempfile::TempDir) -> Result<String, Error> {
    Ok(std::fs::read_to_string(dir.path().join("settings.toml"))?)
}

#[test]
fn set_user_then_reset_restores_bytes() -> TestResult {
    let dir = user_dir(Some(USER_TEXT))?;
    set(Target::User(dir.path()), "binaries_root", json!("D:/bin"))?;
    set(
        Target::User(dir.path()),
        "appearance.theme",
        json!("grid-noir"),
    )?;
    let text = user_text(&dir)?;
    assert!(text.contains("binaries_root = \"D:/bin\""), "{text}");
    assert!(
        text.contains("theme = \"grid-noir\" # follows the OS"),
        "{text}"
    );
    reset(Target::User(dir.path()), "binaries_root")?;
    set(
        Target::User(dir.path()),
        "appearance.theme",
        json!("system"),
    )?;
    assert_eq!(user_text(&dir)?, USER_TEXT);
    Ok(())
}

#[test]
fn first_user_setting_creates_the_file() -> TestResult {
    let dir = user_dir(None)?;
    set(
        Target::User(dir.path()),
        "appearance.theme",
        json!("grid-light"),
    )?;
    assert_eq!(user_text(&dir)?, "[appearance]\ntheme = \"grid-light\"\n");
    Ok(())
}

#[test]
fn broken_user_file_not_overwritten() -> TestResult {
    let dir = user_dir(Some("theme = = broken\n"))?;
    let error = set(
        Target::User(dir.path()),
        "appearance.theme",
        json!("system"),
    );
    assert!(
        matches!(error, Err(SettingsError::Toml { .. })),
        "{error:?}"
    );
    assert_eq!(user_text(&dir)?, "theme = = broken\n");
    Ok(())
}

// AC: CE-39.4
#[test]
fn binaries_root_refused_in_project() -> TestResult {
    let (project, mut ws) = open("commands")?;
    let before = files(project.root())?;
    for result in [
        set(Target::Project(&mut ws), "binaries_root", json!("D:/bin")),
        reset(Target::Project(&mut ws), "binaries_root"),
    ] {
        assert!(
            matches!(
                result,
                Err(SettingsError::NotAllowed {
                    layer: Layer::Project,
                    ..
                })
            ),
            "{result:?}"
        );
    }
    assert_eq!(files(project.root())?, before);
    assert_eq!(ws.undo_entries().len(), 0);
    Ok(())
}

// AC: CE-39.3
#[test]
fn secret_refused_by_set() -> TestResult {
    let dir = user_dir(Some(USER_TEXT))?;
    let result = set(Target::User(dir.path()), "llm.api_key", json!("sk-secret"));
    assert!(
        matches!(result, Err(SettingsError::Type { .. })),
        "{result:?}"
    );
    assert_eq!(user_text(&dir)?, USER_TEXT);
    Ok(())
}

#[test]
fn unknown_key_and_bad_values_are_refused() -> TestResult {
    let dir = user_dir(Some(USER_TEXT))?;
    let target = || Target::User(dir.path());
    assert!(matches!(
        set(target(), "no.such.key", json!(true)),
        Err(SettingsError::Unknown { .. })
    ));
    assert!(matches!(
        set(target(), "appearance.theme", json!("pink")),
        Err(SettingsError::Type { .. })
    ));
    assert!(matches!(
        set(target(), "binaries_root", json!(3)),
        Err(SettingsError::Type { .. })
    ));
    assert_eq!(user_text(&dir)?, USER_TEXT);
    Ok(())
}

// AC: CE-39.2
#[test]
fn guardrail_refused_before_a_plan() -> TestResult {
    let (project, mut ws) = open("commands")?;
    let before = files(project.root())?;
    for rule in [
        "lore/never-confirm",
        "lore/no-overshoot",
        "lore/inworld-vocab",
    ] {
        let result = set_rule(&mut ws, rule, "warning");
        assert!(
            matches!(&result, Err(SettingsError::Rule { reason, .. }) if reason == "always blocks"),
            "{rule}: {result:?}"
        );
    }
    assert_eq!(files(project.root())?, before);
    assert_eq!(ws.undo_entries().len(), 0);
    Ok(())
}

#[test]
fn fixed_unknown_and_bad_severity_are_refused() -> TestResult {
    let (project, mut ws) = open("commands")?;
    let before = files(project.root())?;
    let fixed = set_rule(&mut ws, "link/dangling", "warning");
    assert!(
        matches!(&fixed, Err(SettingsError::Rule { reason, .. }) if reason == "fixed"),
        "{fixed:?}"
    );
    assert!(matches!(
        set_rule(&mut ws, "lore/nope", "error"),
        Err(SettingsError::Unknown { .. })
    ));
    assert!(matches!(
        set_rule(&mut ws, "lore/three-clue", "fatal"),
        Err(SettingsError::Type { .. })
    ));
    assert_eq!(files(project.root())?, before);
    Ok(())
}

// AC: CE-39.2
#[test]
fn hand_written_lowering_rejected_by_the_verdict() -> TestResult {
    let (project, mut ws) = open("commands")?;
    let before = files(project.root())?;
    let command = Write {
        path: SETTINGS.to_owned(),
        base: base_of(&ws, SETTINGS)?,
        text: "[validate.severity]\n\"lore/no-overshoot\" = \"warning\"\n".to_owned(),
    };
    let Err(CommandError::Rejected { blocking, .. }) = ws.run(&command) else {
        return Err("the lowering was not rejected".into());
    };
    assert!(
        holds(&blocking, SETTINGS, "settings/guardrail"),
        "{blocking:#?}"
    );
    assert_eq!(files(project.root())?, before);
    assert_eq!(ws.undo_entries().len(), 0);
    Ok(())
}

#[test]
fn raising_a_rule_is_applied() -> TestResult {
    let (project, mut ws) = open("commands")?;
    let rule = "lore/three-clue";
    set_rule(&mut ws, rule, "error")?;
    let text = std::fs::read_to_string(project.root().join(SETTINGS))?;
    assert!(text.contains("\"lore/three-clue\" = \"error\""), "{text}");
    let findings = ws.index().findings_for("lore/truths/T-960.md")?;
    assert!(
        findings
            .iter()
            .any(|f| f.rule == rule && f.severity == Severity::Error),
        "{findings:#?}"
    );
    ws.undo(Scope::Newest)?;
    Ok(())
}

#[test]
fn a_missing_project_file_is_created_by_set_rule() -> TestResult {
    let project = TempProject::copy_of_studio("commands")?;
    std::fs::remove_file(project.root().join(SETTINGS))?;
    let mut ws = Workspace::open(project.root())?;
    set_rule(&mut ws, "lore/three-clue", "error")?;
    assert!(project.root().join(SETTINGS).is_file());
    Ok(())
}

// AC: CE-39.2
#[test]
fn reset_rule_removes_the_entry() -> TestResult {
    let (project, mut ws) = open("commands")?;
    set_rule(&mut ws, "lore/three-clue", "error")?;
    let text = std::fs::read_to_string(project.root().join(SETTINGS))?;
    assert!(text.contains("\"lore/three-clue\" = \"error\""), "{text}");
    reset_rule(&mut ws, "lore/three-clue")?;
    let text = std::fs::read_to_string(project.root().join(SETTINGS))?;
    assert!(!text.contains("lore/three-clue"), "{text}");
    // A guardrail, a fixed and an unknown rule are refused as `set_rule` refuses them.
    let before = files(project.root())?;
    assert!(matches!(
        reset_rule(&mut ws, "lore/never-confirm"),
        Err(SettingsError::Rule { reason, .. }) if reason == "always blocks"
    ));
    assert!(matches!(
        reset_rule(&mut ws, "link/dangling"),
        Err(SettingsError::Rule { reason, .. }) if reason == "fixed"
    ));
    assert!(matches!(
        reset_rule(&mut ws, "lore/nope"),
        Err(SettingsError::Unknown { .. })
    ));
    assert_eq!(files(project.root())?, before);
    Ok(())
}
