//! Loading the two settings files and resolving a setting over the three layers (P14 §5.2).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml_edit::Value;

use super::layers::LayerFile;
use super::{DefaultValue, Layer, Setting, SettingsError, setting};

/// The file name of the user settings and of the project settings.
const FILE: &str = "settings.toml";
/// Where the project file sits under the project root.
const PROJECT_DIR: &str = ".theos";

/// The user and project layers as read from disk.
#[derive(Debug, Clone, Default)]
pub struct Layered {
    /// The user file; `None` when it is missing or does not parse.
    pub user: Option<LayerFile>,
    /// Why the user file is not used; the user layer counts as absent then.
    pub user_problem: Option<String>,
    /// Where the user file is (or would be).
    pub user_path: Option<PathBuf>,
    /// The project file; `None` when no project is open, or the file is missing or broken.
    pub project: Option<LayerFile>,
    /// Why the project file is not used.
    pub project_problem: Option<String>,
    /// Where the project file is (or would be); `None` when no project is open.
    pub project_path: Option<PathBuf>,
}

/// What one setting resolves to.
#[derive(Debug, Clone)]
pub struct Resolved {
    /// The winning value; `None` when no layer has one.
    pub value: Option<Value>,
    /// The layer the value comes from.
    pub layer: Layer,
    /// Every value that has effect, lowest layer first.
    pub per_layer: Vec<(Layer, Value)>,
    /// Values in a layer the setting may not be set in.
    pub problems: Vec<String>,
}

/// Reads `<user_dir>/settings.toml` and `<project_root>/.theos/settings.toml`. A missing file is
/// an empty layer; a file that does not parse is reported, not an error.
///
/// # Errors
/// [`SettingsError::Io`] when a file exists but cannot be read.
pub fn load(
    user_dir: Option<&Path>,
    project_root: Option<&Path>,
) -> Result<Layered, SettingsError> {
    let user_path = user_dir.map(|dir| dir.join(FILE));
    let project_path = project_root.map(|root| root.join(PROJECT_DIR).join(FILE));
    let (user, user_problem) = read(user_path.as_deref())?;
    let (project, project_problem) = read(project_path.as_deref())?;
    Ok(Layered {
        user,
        user_problem,
        user_path,
        project,
        project_problem,
        project_path,
    })
}

/// One file: its parsed layer, or the message of why it does not parse.
fn read(path: Option<&Path>) -> Result<(Option<LayerFile>, Option<String>), SettingsError> {
    let Some(path) = path else {
        return Ok((None, None));
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((None, None)),
        Err(source) => {
            return Err(SettingsError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    match LayerFile::parse(&text) {
        Ok(file) => Ok((Some(file), None)),
        Err(SettingsError::Toml { message, .. }) => {
            let error = SettingsError::Toml {
                path: path.to_path_buf(),
                message,
            };
            Ok((None, Some(error.to_string())))
        }
        Err(other) => Err(other),
    }
}

/// The default of `setting` as a TOML value.
fn default_value(setting: &Setting) -> Option<Value> {
    match setting.default {
        DefaultValue::None => None,
        DefaultValue::Bool(b) => Some(Value::from(b)),
        DefaultValue::Text(t) => Some(Value::from(t)),
    }
}

/// Resolves `setting`: the highest allowed layer that holds the key wins. A value in a layer the
/// setting may not be set in has no effect and adds a problem.
#[must_use]
pub fn resolve(layered: &Layered, setting: &Setting) -> Resolved {
    let mut per_layer = Vec::new();
    let mut problems = Vec::new();
    if let Some(value) = default_value(setting) {
        per_layer.push((Layer::Default, value));
    }
    let files = [
        (Layer::User, "user", layered.user.as_ref()),
        (Layer::Project, "project", layered.project.as_ref()),
    ];
    for (layer, name, file) in files {
        let Some(value) = file.and_then(|f| f.get(setting.key)) else {
            continue;
        };
        if setting.layers.allows(layer) {
            per_layer.push((layer, value));
        } else {
            let scope = if layer == Layer::User {
                "per project"
            } else {
                "per machine"
            };
            problems.push(format!(
                "`{}` in the {name} file has no effect: it is set {scope}",
                setting.key
            ));
        }
    }
    let (layer, value) = match per_layer.last() {
        Some((layer, value)) => (*layer, Some(value.clone())),
        None => (Layer::Default, None),
    };
    Resolved {
        value,
        layer,
        per_layer,
        problems,
    }
}

fn resolved_value(layered: &Layered, key: &str) -> Option<Value> {
    resolve(layered, setting(key)?).value
}

/// The switch `setting` resolves to, `None` when unset or not a switch.
fn bool_of(layered: &Layered, setting: &Setting) -> Option<bool> {
    resolve(layered, setting).value?.as_bool()
}

/// The text of a defined setting, `None` when unset or not text.
#[must_use]
pub fn get_text(layered: &Layered, key: &str) -> Option<String> {
    resolved_value(layered, key)?.as_str().map(str::to_string)
}

/// The switch of a defined setting, `None` when unset or not a switch.
#[must_use]
pub fn get_bool(layered: &Layered, key: &str) -> Option<bool> {
    bool_of(layered, setting(key)?)
}

#[cfg(test)]
mod tests;
