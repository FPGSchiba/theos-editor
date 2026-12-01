//! The settings: the view the screen shows, writes to the user and the project file, the secrets
//! in the OS credential store, and opening a settings file in the OS (P14 §5.2, §5.4, §5.5).
//!
//! The view types mirror those of `theos_studio::settings::view`, which only serialise; the
//! mirrors add the bindings type. Every successful write sends the new view to every window in
//! the event [`CHANGED`].

use std::path::PathBuf;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::State;
use theos_studio::settings::generators::{GeneratorRow, GeneratorStatus};
use theos_studio::settings::os_store::Secrets;
use theos_studio::settings::view::{self as studio, ChoiceView, FolderState, PageView, RowView};
use theos_studio::settings::write::{self, Target};
use theos_studio::settings::{Layer, Layers, PROJECT_FILE, SettingsError, USER_FILE, resolve};

use super::error::IpcError;
use super::logged;
use crate::app_state::{AppState, lock};
use crate::os_store::Presence;
use crate::settings_host::Host;

/// The app event every window gets after a successful write, with the new [`SettingsView`].
pub const CHANGED: &str = "settings-changed";

/// Which settings file a command works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// The user's file in the config folder.
    User,
    /// The open project's `.theos/settings.toml`.
    Project,
}

/// A layer a value can come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LayerView {
    /// The part default.
    Default,
    /// The user's file.
    User,
    /// The project's file.
    Project,
}

impl From<Layer> for LayerView {
    fn from(layer: Layer) -> Self {
        match layer {
            Layer::Default => Self::Default,
            Layer::User => Self::User,
            Layer::Project => Self::Project,
        }
    }
}

/// The layers a setting may be set in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LayersView {
    /// Only the user file.
    UserOnly,
    /// Only the project file.
    ProjectOnly,
    /// Either file.
    Both,
}

impl From<Layers> for LayersView {
    fn from(layers: Layers) -> Self {
        match layers {
            Layers::UserOnly => Self::UserOnly,
            Layers::ProjectOnly => Self::ProjectOnly,
            Layers::Both => Self::Both,
        }
    }
}

/// Everything the settings screen shows.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct SettingsView {
    /// The pages of the enabled parts, in display order.
    pub pages: Vec<SettingsPage>,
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

impl From<studio::SettingsView> for SettingsView {
    fn from(view: studio::SettingsView) -> Self {
        SettingsView {
            pages: view.pages.into_iter().map(SettingsPage::from).collect(),
            user_path: view.user_path,
            project_path: view.project_path,
            user_problem: view.user_problem,
            project_problem: view.project_problem,
            raw_user: view.raw_user,
            raw_project: view.raw_project,
            changed: view.changed,
        }
    }
}

/// One page.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct SettingsPage {
    /// The page id.
    pub id: String,
    /// The group in the page list.
    pub group: String,
    /// The title.
    pub title: String,
    /// The entries.
    pub rows: Vec<SettingsRow>,
    /// Entries that differ from their default.
    pub changed: u32,
    /// Problems that belong to the page, not to one row.
    pub problems: Vec<String>,
}

impl From<PageView> for SettingsPage {
    fn from(page: PageView) -> Self {
        SettingsPage {
            id: page.id,
            group: page.group,
            title: page.title,
            rows: page.rows.into_iter().map(SettingsRow::from).collect(),
            changed: page.changed,
            problems: page.problems,
        }
    }
}

/// One entry of a page.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SettingsRow {
    /// A setting.
    Setting(SettingEntry),
    /// A validation rule.
    Rule(RuleEntry),
    /// A generator.
    Generator(GeneratorEntry),
    /// A line of the About page.
    About(AboutEntry),
}

impl From<RowView> for SettingsRow {
    fn from(row: RowView) -> Self {
        match row {
            RowView::Setting(row) => Self::Setting(row.into()),
            RowView::Rule(row) => Self::Rule(row.into()),
            RowView::Generator(row) => Self::Generator(row.into()),
            RowView::About(row) => Self::About(AboutEntry {
                label: row.label,
                value: row.value,
            }),
        }
    }
}

/// The value of a setting: a switch, text or a number. It serialises as the bare JSON value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(untagged)]
pub enum SettingValue {
    /// A switch.
    Bool(bool),
    /// Text, a folder or the stored value of a choice.
    Text(String),
    /// A number.
    Number(f64),
}

impl From<serde_json::Value> for SettingValue {
    fn from(value: serde_json::Value) -> Self {
        match value {
            serde_json::Value::Bool(flag) => Self::Bool(flag),
            serde_json::Value::String(text) => Self::Text(text),
            serde_json::Value::Number(number) => Self::Number(number.as_f64().unwrap_or(f64::NAN)),
            other => Self::Text(other.to_string()),
        }
    }
}

impl From<SettingValue> for serde_json::Value {
    fn from(value: SettingValue) -> Self {
        match value {
            SettingValue::Bool(flag) => serde_json::Value::Bool(flag),
            SettingValue::Text(text) => serde_json::Value::String(text),
            SettingValue::Number(number) => serde_json::Number::from_f64(number)
                .map_or(serde_json::Value::Null, serde_json::Value::Number),
        }
    }
}

/// A choice of a choice setting.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct Choice {
    /// The stored value.
    pub value: String,
    /// The label.
    pub label: String,
}

impl From<ChoiceView> for Choice {
    fn from(choice: ChoiceView) -> Self {
        Choice {
            value: choice.value,
            label: choice.label,
        }
    }
}

/// The type of a setting's value.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SettingType {
    /// A switch.
    Bool,
    /// Free text.
    Text,
    /// A folder.
    Folder,
    /// One of the choices.
    Choice(Vec<Choice>),
    /// A secret.
    Secret,
}

impl From<studio::ValueTypeView> for SettingType {
    fn from(kind: studio::ValueTypeView) -> Self {
        match kind {
            studio::ValueTypeView::Bool => Self::Bool,
            studio::ValueTypeView::Text => Self::Text,
            studio::ValueTypeView::Folder => Self::Folder,
            studio::ValueTypeView::Secret => Self::Secret,
            studio::ValueTypeView::Choice(choices) => {
                Self::Choice(choices.into_iter().map(Choice::from).collect())
            }
        }
    }
}

/// A setting with its resolved value.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct SettingEntry {
    /// The key.
    pub key: String,
    /// The label.
    pub label: String,
    /// The help text.
    pub help: String,
    /// The value type.
    pub value_type: SettingType,
    /// The winning value; always `null` for a secret.
    pub value: Option<SettingValue>,
    /// The layer of the winning value.
    pub layer: LayerView,
    /// Every value that has effect, lowest layer first.
    pub per_layer: Vec<(LayerView, SettingValue)>,
    /// Where the setting may be set.
    pub layers: LayersView,
    /// Whether the value differs from the default.
    pub changed: bool,
    /// What is wrong with the entry.
    pub problems: Vec<String>,
    /// For a secret: whether it is stored; `null` without a store or for other settings.
    pub secret_set: Option<bool>,
    /// For a folder: whether it exists here, is missing or is not set; `null` for other settings.
    pub folder: Option<FolderView>,
}

/// What the folder of a folder setting is on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum FolderView {
    /// The value names a folder that exists.
    Exists,
    /// The value names something that is not a folder here.
    Missing,
    /// There is no value.
    NotSet,
}

impl From<FolderState> for FolderView {
    fn from(state: FolderState) -> Self {
        match state {
            FolderState::Exists => Self::Exists,
            FolderState::Missing => Self::Missing,
            FolderState::NotSet => Self::NotSet,
        }
    }
}

impl From<studio::SettingRow> for SettingEntry {
    fn from(row: studio::SettingRow) -> Self {
        SettingEntry {
            key: row.key,
            label: row.label,
            help: row.help,
            value_type: row.value_type.into(),
            value: row.value.map(SettingValue::from),
            layer: row.layer.into(),
            per_layer: row
                .per_layer
                .into_iter()
                .map(|(layer, value)| (layer.into(), value.into()))
                .collect(),
            layers: row.layers.into(),
            changed: row.changed,
            problems: row.problems,
            secret_set: row.secret_set,
            folder: row.folder.map(FolderView::from),
        }
    }
}

/// A validation rule.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct RuleEntry {
    /// The rule id.
    pub id: String,
    /// The group.
    pub group: String,
    /// `guardrail`, `configurable` or `fixed`.
    pub class: String,
    /// The severity in effect.
    pub severity: String,
    /// The layer of the severity; a severity equal to its default still has the project layer, so
    /// the row can offer a reset.
    pub layer: LayerView,
    /// Whether the severity differs from the default.
    pub changed: bool,
    /// The severities the user may pick; empty for guardrails and fixed rules.
    pub choices: Vec<String>,
    /// What is wrong with the rule's entry in the project file.
    pub problems: Vec<String>,
}

impl From<studio::RuleRow> for RuleEntry {
    fn from(row: studio::RuleRow) -> Self {
        RuleEntry {
            id: row.id,
            group: row.group,
            class: row.class,
            severity: row.severity,
            layer: row.layer.into(),
            changed: row.changed,
            choices: row.choices,
            problems: row.problems,
        }
    }
}

/// What is known about a generator without running it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum GeneratorState {
    /// A builtin generator linked into this build.
    BuiltIn,
    /// A builtin generator this build does not contain.
    UnknownBuiltin,
    /// A process generator whose command was found.
    Ready,
    /// A process generator whose command was not found; the command.
    CommandNotFound(String),
    /// A `ComfyUI` generator; nothing is requested until it is used.
    Configured,
    /// The entry is wrong; why.
    Invalid(String),
}

impl From<GeneratorStatus> for GeneratorState {
    fn from(status: GeneratorStatus) -> Self {
        match status {
            GeneratorStatus::BuiltIn => Self::BuiltIn,
            GeneratorStatus::UnknownBuiltin => Self::UnknownBuiltin,
            GeneratorStatus::Ready => Self::Ready,
            GeneratorStatus::CommandNotFound(command) => Self::CommandNotFound(command),
            GeneratorStatus::Configured => Self::Configured,
            GeneratorStatus::Invalid(why) => Self::Invalid(why),
        }
    }
}

/// One generator of the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct GeneratorEntry {
    /// The id, the table name.
    pub id: String,
    /// The adapter, empty when missing.
    pub adapter: String,
    /// What it produces.
    pub produces: Vec<String>,
    /// `default` for a part default, else `project`.
    pub layer: LayerView,
    /// The status.
    pub status: GeneratorState,
    /// What the generator itself reports; not filled yet.
    pub detail: Option<String>,
}

impl From<GeneratorRow> for GeneratorEntry {
    fn from(row: GeneratorRow) -> Self {
        GeneratorEntry {
            id: row.id,
            adapter: row.adapter,
            produces: row.produces,
            layer: row.layer.into(),
            status: row.status.into(),
            detail: row.detail,
        }
    }
}

/// A line of the About page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct AboutEntry {
    /// The label.
    pub label: String,
    /// The value.
    pub value: String,
}

/// The settings as the screen shows them: both layers, the open project's parts and the state of
/// the secrets.
fn current(state: &AppState) -> Result<SettingsView, IpcError> {
    let (root, parts) = {
        let guard = lock(&state.workspace);
        match guard.as_ref() {
            Some(workspace) => {
                let project = workspace.project();
                (
                    Some(project.root().to_path_buf()),
                    project.enabled_parts().to_vec(),
                )
            }
            None => (None, Vec::new()),
        }
    };
    let layered = resolve::load(state.config_folder.as_deref(), root.as_deref())?;
    Ok(studio::view(&layered, &parts, &Presence).into())
}

/// The folder of the user file, or why there is none.
fn user_folder(state: &AppState) -> Result<PathBuf, IpcError> {
    state
        .config_folder
        .clone()
        .ok_or_else(|| IpcError::Setting {
            key: String::new(),
            message: "this computer has no config folder for the user settings".to_owned(),
        })
}

/// Runs `change` on the file of `scope`.
fn write_scope(
    state: &AppState,
    scope: Scope,
    change: impl FnOnce(Target<'_>) -> Result<(), SettingsError>,
) -> Result<(), IpcError> {
    match scope {
        Scope::User => change(Target::User(&user_folder(state)?))?,
        Scope::Project => {
            let mut guard = lock(&state.workspace);
            let workspace = guard.as_mut().ok_or(IpcError::NoProject)?;
            change(Target::Project(workspace))?;
        }
    }
    Ok(())
}

/// Sends the new view to every window.
fn announce(host: &Host, state: &AppState) -> Result<(), IpcError> {
    host.broadcast(&current(state)?);
    Ok(())
}

/// The settings with the value of each layer and what is wrong with a file.
///
/// # Errors
///
/// When a settings file exists but cannot be read.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn settings_view(state: State<'_, AppState>) -> Result<SettingsView, IpcError> {
    let started = Instant::now();
    logged("settings_view", started, current(&state))
}

/// The saved theme: the choice of the user layer, `system` when there is none. The app reads it
/// once at start; it touches no project and no credential store.
///
/// # Errors
///
/// Never fails; the result type is the one every command has.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn settings_theme(state: State<'_, AppState>) -> Result<String, IpcError> {
    let started = Instant::now();
    let theme = crate::theme::current_in(state.config_folder.as_deref());
    logged("settings_theme", started, Ok(theme))
}

/// Sets `key` to `value` in the file of `scope`.
///
/// # Errors
///
/// [`IpcError::NoProject`] for the project scope without a project; [`IpcError::Setting`] when
/// the key, the layer or the value is refused or the file is broken.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn settings_set(
    host: State<'_, Host>,
    state: State<'_, AppState>,
    scope: Scope,
    key: String,
    value: SettingValue,
) -> Result<(), IpcError> {
    let started = Instant::now();
    let result = write_scope(&state, scope, |target| {
        write::set(target, &key, value.into())
    })
    .and_then(|()| announce(&host, &state));
    logged("settings_set", started, result)
}

/// Removes `key` from the file of `scope`, so a lower layer shows again.
///
/// # Errors
///
/// As [`settings_set`].
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn settings_reset(
    host: State<'_, Host>,
    state: State<'_, AppState>,
    scope: Scope,
    key: String,
) -> Result<(), IpcError> {
    let started = Instant::now();
    let result = write_scope(&state, scope, |target| write::reset(target, &key))
        .and_then(|()| announce(&host, &state));
    logged("settings_reset", started, result)
}

/// Sets the severity of a configurable rule in the project file.
///
/// # Errors
///
/// [`IpcError::NoProject`] without a project; [`IpcError::Setting`] for a guardrail, a fixed or
/// an unknown rule or a severity that is none.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn settings_rule(
    host: State<'_, Host>,
    state: State<'_, AppState>,
    rule: String,
    severity: String,
) -> Result<(), IpcError> {
    let started = Instant::now();
    let result = write_scope(&state, Scope::Project, |target| match target {
        Target::Project(workspace) => write::set_rule(workspace, &rule, &severity),
        Target::User(_) => Ok(()),
    })
    .and_then(|()| announce(&host, &state));
    logged("settings_rule", started, result)
}

/// Removes the severity of a configurable rule from the project file, so its default shows again.
///
/// # Errors
///
/// [`IpcError::NoProject`] without a project; [`IpcError::Setting`] for a guardrail, a fixed or
/// an unknown rule.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn settings_rule_reset(
    host: State<'_, Host>,
    state: State<'_, AppState>,
    rule: String,
) -> Result<(), IpcError> {
    let started = Instant::now();
    let result = write_scope(&state, Scope::Project, |target| match target {
        Target::Project(workspace) => write::reset_rule(workspace, &rule),
        Target::User(_) => Ok(()),
    })
    .and_then(|()| announce(&host, &state));
    logged("settings_rule_reset", started, result)
}

/// Stores the secret `key` in the OS credential store. The value is never logged and never in a
/// file.
///
/// # Errors
///
/// [`IpcError::Setting`] for a key that is no secret; [`IpcError::Secret`] when the store fails.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn secret_set(
    host: State<'_, Host>,
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), IpcError> {
    let started = Instant::now();
    let result = Secrets::set(&key, &value)
        .map_err(IpcError::from)
        .and_then(|()| announce(&host, &state));
    logged("secret_set", started, result)
}

/// Removes the secret `key` from the OS credential store; one that is not stored is fine.
///
/// # Errors
///
/// As [`secret_set`].
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn secret_clear(
    host: State<'_, Host>,
    state: State<'_, AppState>,
    key: String,
) -> Result<(), IpcError> {
    let started = Instant::now();
    let result = Secrets::clear(&key)
        .map_err(IpcError::from)
        .and_then(|()| announce(&host, &state));
    logged("secret_clear", started, result)
}

/// Opens the settings file of `scope` with the OS's default app. A missing user file is created
/// empty first, with its folder.
///
/// # Errors
///
/// [`IpcError::NoProject`] for the project scope without a project; [`IpcError::Io`] when the
/// file cannot be created or the OS cannot open it.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn settings_open_file(state: State<'_, AppState>, scope: Scope) -> Result<(), IpcError> {
    let started = Instant::now();
    let result = file_of(&state, scope).and_then(|path| {
        let io = |message: String| IpcError::Io {
            path: path.display().to_string(),
            message,
        };
        if scope == Scope::User && !path.exists() {
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder).map_err(|e| io(e.to_string()))?;
            }
            std::fs::write(&path, "").map_err(|e| io(e.to_string()))?;
        }
        open::that_detached(&path).map_err(|e| io(e.to_string()))
    });
    logged("settings_open_file", started, result)
}

/// The path of the settings file of `scope`.
fn file_of(state: &AppState, scope: Scope) -> Result<PathBuf, IpcError> {
    match scope {
        Scope::User => Ok(user_folder(state)?.join(USER_FILE)),
        Scope::Project => {
            let guard = lock(&state.workspace);
            let workspace = guard.as_ref().ok_or(IpcError::NoProject)?;
            Ok(workspace.project().root().join(PROJECT_FILE))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC: CE-39.1
    #[test]
    fn layers_map_one_to_one() {
        assert_eq!(LayersView::from(Layers::UserOnly), LayersView::UserOnly);
        assert_eq!(
            LayersView::from(Layers::ProjectOnly),
            LayersView::ProjectOnly
        );
        assert_eq!(LayersView::from(Layers::Both), LayersView::Both);
        assert_eq!(LayerView::from(Layer::Default), LayerView::Default);
        assert_eq!(LayerView::from(Layer::User), LayerView::User);
        assert_eq!(LayerView::from(Layer::Project), LayerView::Project);
    }

    // AC: CE-39.1
    #[test]
    fn values_cross_the_wire_as_bare_json() {
        use serde_json::Value;
        assert_eq!(
            SettingValue::from(Value::Bool(true)),
            SettingValue::Bool(true)
        );
        assert_eq!(
            SettingValue::from(Value::String("x".to_owned())),
            SettingValue::Text("x".to_owned())
        );
        assert_eq!(
            SettingValue::from(serde_json::json!(2.5)),
            SettingValue::Number(2.5)
        );
        assert_eq!(
            SettingValue::from(Value::Null),
            SettingValue::Text("null".to_owned())
        );
        assert_eq!(Value::from(SettingValue::Bool(false)), Value::Bool(false));
        assert_eq!(
            Value::from(SettingValue::Text("x".to_owned())),
            Value::String("x".to_owned())
        );
        assert_eq!(
            Value::from(SettingValue::Number(2.5)),
            serde_json::json!(2.5)
        );
        assert_eq!(Value::from(SettingValue::Number(f64::NAN)), Value::Null);
    }

    // AC: CE-39.1
    #[test]
    fn value_types_and_folder_states_map_one_to_one() {
        assert_eq!(
            SettingType::from(studio::ValueTypeView::Bool),
            SettingType::Bool
        );
        assert_eq!(FolderView::from(FolderState::Exists), FolderView::Exists);
        assert_eq!(FolderView::from(FolderState::Missing), FolderView::Missing);
        assert_eq!(FolderView::from(FolderState::NotSet), FolderView::NotSet);
    }

    // AC: CE-39.1
    #[test]
    fn generator_states_map_one_to_one() {
        use GeneratorStatus as Status;
        assert_eq!(
            GeneratorState::from(Status::UnknownBuiltin),
            GeneratorState::UnknownBuiltin
        );
        assert_eq!(GeneratorState::from(Status::Ready), GeneratorState::Ready);
        assert_eq!(
            GeneratorState::from(Status::CommandNotFound("sd".to_owned())),
            GeneratorState::CommandNotFound("sd".to_owned())
        );
        assert_eq!(
            GeneratorState::from(Status::Configured),
            GeneratorState::Configured
        );
        assert_eq!(
            GeneratorState::from(Status::Invalid("why".to_owned())),
            GeneratorState::Invalid("why".to_owned())
        );
    }
}
