use theos_content::rules::{GUARDRAILS, RuleClass};

use super::{RowView, RuleRow, SecretState, SettingsView, view};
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
