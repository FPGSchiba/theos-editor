//! The types that define a setting and a settings page.

use serde::Serialize;

/// A layer a value can come from; a higher layer wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// The part default.
    Default,
    /// The user's settings file.
    User,
    /// The project's `.theos/settings.toml`.
    Project,
}

/// The layers a setting may be set in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Layers {
    /// Only the user file.
    UserOnly,
    /// Only the project file.
    ProjectOnly,
    /// Either file.
    Both,
}

impl Layers {
    /// Whether a value may be written in `layer`; the default layer is never written.
    #[must_use]
    pub fn allows(self, layer: Layer) -> bool {
        matches!(
            (self, layer),
            (Self::UserOnly | Self::Both, Layer::User)
                | (Self::ProjectOnly | Self::Both, Layer::Project)
        )
    }
}

/// One choice of a [`ValueType::Choice`] setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Choice {
    /// The stored value.
    pub value: &'static str,
    /// The label shown to the user.
    pub label: &'static str,
}

/// The type of a setting's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueType {
    /// A switch.
    Bool,
    /// Free text.
    Text,
    /// A folder path.
    Folder,
    /// One of the listed choices.
    Choice(&'static [Choice]),
    /// A value kept in the OS credential store, never in a file.
    Secret,
}

/// The part default of a setting (layer 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultValue {
    /// No default.
    None,
    /// A switch default.
    Bool(bool),
    /// A text or choice default.
    Text(&'static str),
}

/// The definition of one setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Setting {
    /// The key in the settings files.
    pub key: &'static str,
    /// The label shown to the user.
    pub label: &'static str,
    /// The help text under the label.
    pub help: &'static str,
    /// The type of the value.
    pub value: ValueType,
    /// The part default.
    pub default: DefaultValue,
    /// The layers the setting may be set in.
    pub layers: Layers,
}

/// Where a page's entries come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A fixed list of settings.
    Static(&'static [Setting]),
    /// Generated from the validation rules.
    Rules,
    /// Generated from the merged generator tables.
    Generators,
    /// The About page: version and layer paths.
    About,
}

/// A settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// The page id, e.g. `appearance`.
    pub id: &'static str,
    /// The group in the page list, e.g. `Editor`.
    pub group: &'static str,
    /// The page title.
    pub title: &'static str,
    /// The part that must be enabled for the page to show; `None` means always.
    pub part: Option<&'static str>,
    /// Where the entries come from.
    pub source: Source,
}
