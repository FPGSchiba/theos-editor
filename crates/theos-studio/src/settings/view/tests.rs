use theos_content::rules::{GUARDRAILS, RuleClass};

use super::{FolderState, RowView, RuleRow, SecretState, SettingRow, SettingsView, view};
use crate::settings::resolve::{Layered, load};
use crate::settings::{Layer, PAGES};

struct Fake(Option<bool>);

impl SecretState for Fake {
    fn is_set(&self, _key: &str) -> Option<bool> {
        self.0
    }
}

fn build(user: &str, project: &str) -> (tempfile::TempDir, Layered) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("proj/.theos")).unwrap();
    std::fs::write(dir.path().join("settings.toml"), user).unwrap();
    std::fs::write(dir.path().join("proj/.theos/settings.toml"), project).unwrap();
    let l = load(Some(dir.path()), Some(&dir.path().join("proj"))).unwrap();
    (dir, l)
}

fn all_parts() -> Vec<String> {
    PAGES
        .iter()
        .filter_map(|p| p.part.map(str::to_string))
        .collect()
}

fn rules(v: &SettingsView) -> Vec<&RuleRow> {
    v.pages
        .iter()
        .flat_map(|p| &p.rows)
        .filter_map(|r| match r {
            RowView::Rule(r) => Some(r),
            _ => None,
        })
        .collect()
}

// AC: CE-39.2
#[test]
fn guardrails_have_no_choices() {
    let (_d, l) = build("", "");
    let v = view(&l, &all_parts(), &Fake(None));
    let rows = rules(&v);
    assert_ne!(rows.len(), 0);
    for row in &rows {
        assert!(!row.choices.iter().any(|c| c == "off"), "{}", row.id);
        if GUARDRAILS.contains(&row.id.as_str()) {
            assert!(row.choices.is_empty(), "{}", row.id);
            assert_eq!(
                (row.class.as_str(), row.severity.as_str()),
                ("guardrail", "error")
            );
        }
    }
    let guards = rows
        .iter()
        .filter(|r| GUARDRAILS.contains(&r.id.as_str()))
        .count();
    assert_eq!(guards, GUARDRAILS.len());
    assert!(
        rows.iter()
            .any(|r| r.class == RuleClass::Configurable.as_str()
                && r.choices == ["error", "warning"])
    );
}

// AC: CE-39.2
#[test]
fn hand_lowered_guardrail_shows_its_problem() {
    let (_d, l) = build(
        "",
        "[validate.severity]\n\"lore/never-confirm\" = \"warning\"\n",
    );
    let v = view(&l, &all_parts(), &Fake(None));
    let rows = rules(&v);
    let row = rows.iter().find(|r| r.id == "lore/never-confirm").unwrap();
    assert_eq!(row.severity, "error");
    assert_eq!(row.layer, Layer::Default);
    assert_eq!(row.problems.len(), 1, "{:?}", row.problems);
    assert!(row.problems[0].contains("guardrail"));
    let other = rows.iter().find(|r| r.id == "lore/no-overshoot").unwrap();
    assert_eq!(other.problems, Vec::<String>::new());
}

#[test]
fn configured_rule_shows_project_layer() {
    let rule = {
        let (_d, l) = build("", "");
        let v = view(&l, &all_parts(), &Fake(None));
        let configurable = RuleClass::Configurable.as_str();
        rules(&v)
            .iter()
            .find(|r| r.class == configurable)
            .map(|r| r.id.clone())
            .unwrap()
    };
    let (_d, l) = build(
        "",
        &format!("[validate.severity]\n\"{rule}\" = \"warning\"\n"),
    );
    let v = view(&l, &all_parts(), &Fake(None));
    for row in rules(&v) {
        assert_eq!(row.layer == Layer::Project, row.id == rule, "{}", row.id);
    }
}

#[test]
fn changed_counts_per_page() {
    let (_d, l) = build(
        "binaries_root = \"D:/b\"\n[appearance]\ntheme = \"grid-noir\"\n",
        "",
    );
    let v = view(&l, &all_parts(), &Fake(Some(false)));
    let changed = |id: &str| v.pages.iter().find(|p| p.id == id).unwrap().changed;
    assert_eq!(changed("appearance"), 1);
    assert_eq!(changed("storage"), 1);
    assert_eq!(changed("about"), 0);
    assert_eq!(v.changed, v.pages.iter().map(|p| p.changed).sum::<u32>());
}

#[test]
fn raw_text_hides_secret_lines_and_broken_user_file_is_reported() {
    let (_d, l) = build("[llm]\nendpoint = \"x\"\napi_key = \"sk-123\"\n", "");
    let v = view(&l, &all_parts(), &Fake(Some(true)));
    let raw = v.raw_user.unwrap();
    assert!(!raw.contains("sk-123"), "{raw}");
    assert!(raw.contains("api_key = «hidden»") && raw.contains("endpoint = \"x\""));
    let (_d, l) = build("= =\n", "");
    let v = view(&l, &all_parts(), &Fake(None));
    assert!(v.user_problem.is_some() && v.raw_user.is_none());
}

// AC: CE-39.2
#[test]
fn invalid_rule_value_is_not_a_project_value() {
    let (_d, l) = build(
        "",
        "[validate.severity]
\"lore/never-confirm\" = \"warning\"
\"settings/x\" = \"off\"
",
    );
    let (_d2, bad) = {
        let v = view(&l, &all_parts(), &Fake(None));
        let configurable = RuleClass::Configurable.as_str();
        let id = rules(&v)
            .iter()
            .find(|r| r.class == configurable)
            .map(|r| r.id.clone())
            .unwrap();
        build(
            "",
            &format!(
                "[validate.severity]
\"{id}\" = \"off\"
"
            ),
        )
    };
    let v = view(&bad, &all_parts(), &Fake(None));
    let row = rules(&v)
        .into_iter()
        .find(|r| r.problems.len() == 1)
        .unwrap()
        .clone();
    assert_eq!(row.layer, Layer::Default);
    let page = v.pages.iter().find(|p| p.id == "validation").unwrap();
    assert_eq!(page.changed, 0);
    let guard = view(&l, &all_parts(), &Fake(None));
    assert_eq!(
        guard
            .pages
            .iter()
            .find(|p| p.id == "validation")
            .unwrap()
            .changed,
        0
    );
}

#[test]
fn broken_project_file_is_on_the_view() {
    let (_d, l) = build(
        "", "= =
",
    );
    let v = view(&l, &all_parts(), &Fake(None));
    let problem = v.project_problem.unwrap();
    assert!(problem.contains("settings.toml"), "{problem}");
    assert!(v.raw_project.is_none());
}

#[test]
fn secret_in_project_file_is_masked() {
    let (_d, l) = build(
        "",
        "[llm]
api_key = \"sk-999\"
",
    );
    let v = view(&l, &all_parts(), &Fake(None));
    let raw = v.raw_project.unwrap();
    assert!(!raw.contains("sk-999"), "{raw}");
    assert!(raw.contains("api_key = «hidden»"));
}

// AC: CE-39.3
#[test]
fn broken_file_with_a_secret_keeps_it_out_of_the_view() {
    let (_d, l) = build("[llm]\napi_key = \"sk-abc", "llm.api_key = \"sk-abc");
    let v = view(&l, &all_parts(), &Fake(None));
    assert!(v.user_problem.is_some() && v.project_problem.is_some());
    assert!(!serde_json::to_string(&v).unwrap().contains("sk-abc"));
}

fn setting_of<'a>(v: &'a SettingsView, key: &str) -> &'a SettingRow {
    v.pages
        .iter()
        .flat_map(|p| &p.rows)
        .find_map(|r| match r {
            RowView::Setting(s) if s.key == key => Some(s),
            _ => None,
        })
        .unwrap()
}

// AC: CE-39.4
#[test]
fn folder_state_of_binaries_root() {
    let state = |user: &str| {
        let (_d, l) = build(user, "");
        let v = view(&l, &all_parts(), &Fake(None));
        setting_of(&v, "binaries_root").folder
    };
    assert_eq!(state(""), Some(FolderState::NotSet));

    let here = tempfile::tempdir().unwrap();
    let existing = here.path().display().to_string().replace('\\', "/");
    assert_eq!(
        state(&format!("binaries_root = \"{existing}\"\n")),
        Some(FolderState::Exists)
    );
    assert_eq!(
        state(&format!("binaries_root = \"{existing}/no-such-folder\"\n")),
        Some(FolderState::Missing)
    );

    // Only a folder setting has a state.
    let (_d, l) = build("", "");
    let v = view(&l, &all_parts(), &Fake(None));
    assert_eq!(setting_of(&v, "appearance.theme").folder, None);
}

// AC: CE-39.1
#[test]
fn explicit_default_is_not_changed() {
    let (_d, l) = build("[appearance]\ntheme = \"system\"\n", "");
    let v = view(&l, &all_parts(), &Fake(None));
    let row = setting_of(&v, "appearance.theme");
    // Set in the user file, equal to the default: not changed, but still removable.
    assert!(!row.changed);
    assert_eq!(row.layer, Layer::User);
    let (_d, l) = build("[appearance]\ntheme = \"grid-light\"\n", "");
    let v = view(&l, &all_parts(), &Fake(None));
    assert!(setting_of(&v, "appearance.theme").changed);
}

// AC: CE-39.2
#[test]
fn a_rule_at_its_default_severity_is_not_changed() {
    let (_d, l) = build("", "");
    let v = view(&l, &all_parts(), &Fake(None));
    let rule = rules(&v)
        .into_iter()
        .find(|r| r.class == "configurable")
        .unwrap()
        .clone();
    let write = |severity: &str| {
        build(
            "",
            &format!("[validate.severity]\n\"{}\" = \"{severity}\"\n", rule.id),
        )
    };
    let (_d, l) = write(&rule.severity);
    let v = view(&l, &all_parts(), &Fake(None));
    let row = rules(&v)
        .into_iter()
        .find(|r| r.id == rule.id)
        .unwrap()
        .clone();
    assert_eq!(row.layer, Layer::Project);
    assert!(!row.changed);
    let other = if rule.severity == "error" {
        "warning"
    } else {
        "error"
    };
    let (_d, l) = write(other);
    let v = view(&l, &all_parts(), &Fake(None));
    assert!(
        rules(&v)
            .into_iter()
            .find(|r| r.id == rule.id)
            .unwrap()
            .changed
    );
}

// AC: CE-39.4
#[test]
fn relative_folder_is_missing_with_a_problem() {
    let (_d, l) = build("binaries_root = \".\"\n", "");
    let v = view(&l, &all_parts(), &Fake(None));
    let row = setting_of(&v, "binaries_root");
    assert_eq!(row.folder, Some(FolderState::Missing));
    assert!(
        row.problems.iter().any(|p| p.contains("absolute folder")),
        "{:?}",
        row.problems
    );
}

// AC: CE-39.1
#[test]
fn empty_text_in_file_is_not_changed() {
    for text in ["", "   "] {
        let (_d, l) = build(&format!("[llm]\nendpoint = \"{text}\"\n"), "");
        let v = view(&l, &all_parts(), &Fake(None));
        assert!(!setting_of(&v, "llm.endpoint").changed, "{text:?}");
        let (_d, l) = build(&format!("binaries_root = \"{text}\"\n"), "");
        let v = view(&l, &all_parts(), &Fake(None));
        assert!(!setting_of(&v, "binaries_root").changed, "{text:?}");
    }
    let (_d, l) = build("[llm]\nendpoint = \"http://localhost:1234/v1\"\n", "");
    let v = view(&l, &all_parts(), &Fake(None));
    assert!(setting_of(&v, "llm.endpoint").changed);
}
