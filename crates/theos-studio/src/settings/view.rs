//! The plain view of the settings the UI shows (P14 §5.5). Serialize-only; the editor mirrors it.

use std::path::PathBuf;

use serde::Serialize;
use toml_edit::Value;

use super::generators::{self, GeneratorRow};
use super::layers::LayerFile;
use super::mask::mask;
use super::pages::PAGES;
use super::resolve::{Layered, resolve};
use super::{Layer, Layers, Setting, Source, ValueType, rules_page};

/// Whether a secret is stored; implemented over the OS credential store.
pub trait SecretState {
    /// `Some(is_set)`, or `None` when there is no credential store.
    fn is_set(&self, key: &str) -> Option<bool>;
}

/// Everything the settings screen shows.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SettingsView {
    /// The pages of the enabled parts, in display order.
    pub pages: Vec<PageView>,
    /// The user file's path.
    pub user_path: Option<String>,
    /// The project file's path.
    pub project_path: Option<String>,
    /// Why the user file is not used.
    pub user_problem: Option<String>,
    /// Why the project file is not used.
    pub project_problem: Option<String>,
    /// The user file's text, secret lines hidden.
    pub raw_user: Option<String>,
    /// The project file's text, secret lines hidden.
    pub raw_project: Option<String>,
    /// Entries that differ from their default, over all pages.
    pub changed: u32,
}

/// One page.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PageView {
    /// The page id.
    pub id: String,
    /// The group in the page list.
    pub group: String,
    /// The title.
    pub title: String,
    /// The entries.
    pub rows: Vec<RowView>,
    /// Entries that differ from their default.
    pub changed: u32,
    /// Problems that belong to the page, not to one row.
    pub problems: Vec<String>,
}

/// One entry of a page.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RowView {
    /// A setting.
    Setting(SettingRow),
    /// A validation rule.
    Rule(RuleRow),
    /// A generator.
    Generator(GeneratorRow),
    /// A line of the About page.
    About(AboutRow),
}

/// A choice of a choice setting.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChoiceView {
    /// The stored value.
    pub value: String,
    /// The label.
    pub label: String,
}

/// [`ValueType`] as plain data.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ValueTypeView {
    /// A switch.
    Bool,
    /// Free text.
    Text,
    /// A folder.
    Folder,
    /// One of the choices.
    Choice(Vec<ChoiceView>),
    /// A secret.
    Secret,
}

impl From<ValueType> for ValueTypeView {
    fn from(value: ValueType) -> Self {
        match value {
            ValueType::Bool => Self::Bool,
            ValueType::Text => Self::Text,
            ValueType::Folder => Self::Folder,
            ValueType::Secret => Self::Secret,
            ValueType::Choice(choices) => Self::Choice(
                choices
                    .iter()
                    .map(|c| ChoiceView {
                        value: c.value.to_string(),
                        label: c.label.to_string(),
                    })
                    .collect(),
            ),
        }
    }
}

/// A setting with its resolved value.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SettingRow {
    /// The key.
    pub key: String,
    /// The label.
    pub label: String,
    /// The help text.
    pub help: String,
    /// The value type.
    pub value_type: ValueTypeView,
    /// The winning value; always `None` for a secret.
    pub value: Option<serde_json::Value>,
    /// The layer of the winning value.
    pub layer: Layer,
    /// Every value that has effect, lowest layer first.
    pub per_layer: Vec<(Layer, serde_json::Value)>,
    /// Where the setting may be set.
    pub layers: Layers,
    /// Whether the value differs from the default.
    pub changed: bool,
    /// What is wrong with the entry.
    pub problems: Vec<String>,
    /// For a secret: whether it is stored; `None` without a store or for other settings.
    pub secret_set: Option<bool>,
}

/// A validation rule.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RuleRow {
    /// The rule id.
    pub id: String,
    /// The group.
    pub group: String,
    /// `guardrail`, `configurable` or `fixed`.
    pub class: String,
    /// The severity in effect.
    pub severity: String,
    /// The layer of the severity.
    pub layer: Layer,
    /// The severities the user may pick; empty for guardrails and fixed rules.
    pub choices: Vec<String>,
    /// What is wrong with the rule's entry in the project file.
    pub problems: Vec<String>,
}

/// A line of the About page.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AboutRow {
    /// The label.
    pub label: String,
    /// The value.
    pub value: String,
}

/// Builds the view. Pages of a part that is not in `enabled_parts` are left out.
#[must_use]
pub fn view(
    layered: &Layered,
    enabled_parts: &[String],
    secrets: &dyn SecretState,
) -> SettingsView {
    let pages: Vec<PageView> = PAGES
        .iter()
        .filter(|page| {
            page.part
                .is_none_or(|p| enabled_parts.iter().any(|e| e == p))
        })
        .map(|page| {
            let (rows, problems) = match page.source {
                Source::Static(settings) => (
                    settings
                        .iter()
                        .map(|s| RowView::Setting(setting_row(layered, s, secrets)))
                        .collect(),
                    Vec::new(),
                ),
                Source::Rules => {
                    let rules = rules_page::page(layered);
                    (
                        rules.rows.into_iter().map(RowView::Rule).collect(),
                        rules.problems,
                    )
                }
                Source::Generators => (
                    generators::rows(layered, enabled_parts, project_root(layered).as_deref())
                        .into_iter()
                        .map(RowView::Generator)
                        .collect(),
                    Vec::new(),
                ),
                Source::About => (about_rows(layered), Vec::new()),
            };
            let changed = rows.iter().filter(|row| is_changed(row)).count();
            PageView {
                id: page.id.to_string(),
                group: page.group.to_string(),
                title: page.title.to_string(),
                rows,
                changed: u32::try_from(changed).unwrap_or(u32::MAX),
                problems,
            }
        })
        .collect();
    let secret_keys = secret_keys();
    let raw = |file: &Option<LayerFile>| file.as_ref().map(|f| mask(&f.render(), &secret_keys));
    SettingsView {
        changed: pages.iter().map(|p| p.changed).sum(),
        user_path: layered.user_path.as_ref().map(|p| p.display().to_string()),
        project_path: layered
            .project_path
            .as_ref()
            .map(|p| p.display().to_string()),
        user_problem: layered.user_problem.clone(),
        project_problem: layered.project_problem.clone(),
        raw_user: raw(&layered.user),
        raw_project: raw(&layered.project),
        pages,
    }
}

/// The project root, from the project file's path (`<root>/.theos/settings.toml`).
fn project_root(layered: &Layered) -> Option<PathBuf> {
    let root = layered.project_path.as_deref()?.parent()?.parent()?;
    Some(root.to_path_buf())
}

fn is_changed(row: &RowView) -> bool {
    match row {
        RowView::Setting(s) => s.changed,
        RowView::Rule(r) => r.layer != Layer::Default,
        RowView::Generator(_) | RowView::About(_) => false,
    }
}

/// The keys of every secret setting.
fn secret_keys() -> Vec<&'static str> {
    PAGES
        .iter()
        .filter_map(|page| match page.source {
            Source::Static(settings) => Some(settings),
            _ => None,
        })
        .flat_map(|settings| settings.iter())
        .filter(|s| s.value == ValueType::Secret)
        .map(|s| s.key)
        .collect()
}

fn setting_row(layered: &Layered, setting: &Setting, secrets: &dyn SecretState) -> SettingRow {
    let resolved = resolve(layered, setting);
    let secret = setting.value == ValueType::Secret;
    let mut problems = resolved.problems;
    // A secret's file value is never shown.
    let (value, per_layer) = if secret {
        (None, Vec::new())
    } else {
        let value = resolved.value.as_ref().and_then(to_json);
        if resolved.value.is_some() && value.is_none() {
            problems.push(format!(
                "`{}` holds a value of an unsupported type",
                setting.key
            ));
        }
        let per_layer = resolved
            .per_layer
            .iter()
            .filter_map(|(layer, v)| to_json(v).map(|v| (*layer, v)))
            .collect();
        (value, per_layer)
    };
    SettingRow {
        key: setting.key.to_string(),
        label: setting.label.to_string(),
        help: setting.help.to_string(),
        value_type: setting.value.into(),
        value,
        layer: if secret {
            Layer::Default
        } else {
            resolved.layer
        },
        per_layer,
        layers: setting.layers,
        changed: !secret && resolved.layer != Layer::Default,
        problems,
        secret_set: if secret {
            secrets.is_set(setting.key)
        } else {
            None
        },
    }
}

/// Strings, switches, integers and floats; nothing else is a setting value.
fn to_json(value: &Value) -> Option<serde_json::Value> {
    match value {
        Value::String(s) => Some(serde_json::Value::from(s.value().as_str())),
        Value::Boolean(b) => Some(serde_json::Value::from(*b.value())),
        Value::Integer(i) => Some(serde_json::Value::from(*i.value())),
        Value::Float(f) => serde_json::Number::from_f64(*f.value()).map(serde_json::Value::Number),
        _ => None,
    }
}

fn about_rows(layered: &Layered) -> Vec<RowView> {
    let path = |p: &Option<PathBuf>| {
        p.as_ref()
            .map_or_else(|| "none".to_string(), |p| p.display().to_string())
    };
    let row = |label: &str, value: String| {
        RowView::About(AboutRow {
            label: label.to_string(),
            value,
        })
    };
    vec![
        row("Version", env!("CARGO_PKG_VERSION").to_string()),
        row("User settings file", path(&layered.user_path)),
        row("Project settings file", path(&layered.project_path)),
    ]
}

#[cfg(test)]
mod tests;
