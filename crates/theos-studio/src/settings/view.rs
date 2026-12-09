//! The plain view of the settings the UI shows (P14 §5.5). Serialize-only; the editor mirrors it.

use std::path::{Path, PathBuf};

use serde::Serialize;
use toml_edit::Value;

use super::generators::{self, GeneratorRow};
use super::layers::LayerFile;
use super::mask::masked_text;
use super::os_store::{IN_FILE, secret_lines};
use super::pages::PAGES;
use super::resolve::{Layered, resolve};
use super::{DefaultValue, Layer, Layers, Setting, Source, ValueType, rules_page};
use crate::generate::{Registry, catalogue};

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

/// What the folder of a folder setting is on this computer.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FolderState {
    /// The value names a folder that exists.
    Exists,
    /// The value names something that is not a folder here.
    Missing,
    /// There is no value.
    NotSet,
}

impl FolderState {
    /// The state of a folder setting with this value.
    #[must_use]
    pub fn of(value: Option<&serde_json::Value>) -> Self {
        match value.and_then(serde_json::Value::as_str) {
            None => Self::NotSet,
            Some(path) if path.trim().is_empty() => Self::NotSet,
            Some(path) if Path::new(path).is_absolute() && Path::new(path).is_dir() => Self::Exists,
            Some(_) => Self::Missing,
        }
    }
}

/// The problem of a folder given relative: it would depend on the app's working directory.
const RELATIVE_FOLDER: &str = "use an absolute folder";

fn is_relative_folder(value: &serde_json::Value) -> bool {
    value
        .as_str()
        .is_some_and(|path| !path.trim().is_empty() && !Path::new(path).is_absolute())
}

/// Whether the resolved `value` differs from the default of `setting`; no value is the default.
fn differs_from_default(setting: &Setting, value: Option<&serde_json::Value>) -> bool {
    let Some(value) = value else {
        return false;
    };
    // An empty or blank text or folder is no value.
    let free_text = matches!(setting.value, ValueType::Text | ValueType::Folder);
    if free_text && value.as_str().is_some_and(|text| text.trim().is_empty()) {
        return false;
    }
    match setting.default {
        DefaultValue::None => true,
        DefaultValue::Bool(default) => value.as_bool() != Some(default),
        DefaultValue::Text(default) => value.as_str() != Some(default),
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
    /// Whether the value differs from the default. A value set equal to its default is not
    /// changed; its `layer` is still not `default`, so the row offers a reset.
    pub changed: bool,
    /// What is wrong with the entry.
    pub problems: Vec<String>,
    /// For a secret: whether it is stored; `None` without a store or for other settings.
    pub secret_set: Option<bool>,
    /// For a folder: whether it exists here, is missing or is not set; `None` for other settings.
    pub folder: Option<FolderState>,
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
    /// The layer of the severity. A severity set equal to its default still has the Project
    /// layer, so the user can remove the line.
    pub layer: Layer,
    /// Whether the severity differs from the default.
    pub changed: bool,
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
    let raw = |file: &Option<LayerFile>| file.as_ref().map(masked_text);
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

/// Fills `detail` of the Generators page's rows from each generator's `describe` (P09 §5.5).
/// Process generators are started to describe themselves, so this is separate from [`view`] and
/// meant for the request of the Generators page only. Without a project nothing is described.
pub fn describe_generators(view: &mut SettingsView, layered: &Layered, enabled_parts: &[String]) {
    let Some(root) = project_root(layered) else {
        return;
    };
    let registry = Registry::load(layered, enabled_parts, &root);
    let entries = catalogue(&registry);
    for page in &mut view.pages {
        for row in &mut page.rows {
            let RowView::Generator(row) = row else {
                continue;
            };
            let Some(entry) = entries.iter().find(|e| e.id == row.id) else {
                continue;
            };
            row.detail = Some(match &entry.describe {
                Ok(d) => {
                    let n = d.recipes.len();
                    let noun = if n == 1 { "recipe" } else { "recipes" };
                    format!("{}@{} · {n} {noun}", d.name, d.version)
                }
                Err(error) => error.clone(),
            });
        }
    }
}

fn is_changed(row: &RowView) -> bool {
    match row {
        RowView::Setting(s) => s.changed,
        RowView::Rule(r) => r.changed,
        RowView::Generator(_) | RowView::About(_) => false,
    }
}

fn setting_row(layered: &Layered, setting: &Setting, secrets: &dyn SecretState) -> SettingRow {
    let resolved = resolve(layered, setting);
    let secret = setting.value == ValueType::Secret;
    let mut problems = resolved.problems;
    if secret && secret_lines(layered).iter().any(|(_, k)| k == setting.key) {
        problems.push(IN_FILE.to_string());
    }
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
    let folder = (setting.value == ValueType::Folder).then(|| FolderState::of(value.as_ref()));
    let changed = !secret && differs_from_default(setting, value.as_ref());
    if folder.is_some() && value.as_ref().is_some_and(is_relative_folder) {
        problems.push(RELATIVE_FOLDER.to_string());
    }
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
        changed,
        problems,
        secret_set: if secret {
            secrets.is_set(setting.key)
        } else {
            None
        },
        folder,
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
