//! Writing one setting to the user or the project layer (P14 §5.2, §5.5). Every check runs
//! before the first byte is written.

use std::path::Path;

use theos_content::parts::builtin;
use theos_content::rules::{self, RuleClass};
use toml_edit::Value;

use super::layers::{LayerFile, write_user};
use super::{Layer, PROJECT_FILE, Setting, SettingsError, USER_FILE, ValueType, setting};
use crate::command::{Base, Command, Create, Write};
use crate::workspace::Workspace;

/// The layer file a write goes to.
pub enum Target<'a> {
    /// The user file in this config folder.
    User(&'a Path),
    /// The project file of this workspace, written through the command layer.
    Project(&'a mut Workspace),
}

impl Target<'_> {
    fn layer(&self) -> Layer {
        match self {
            Target::User(_) => Layer::User,
            Target::Project(_) => Layer::Project,
        }
    }
}

/// Sets `key` to `value` in the target layer.
///
/// # Errors
/// [`SettingsError::Unknown`], [`SettingsError::NotAllowed`] or [`SettingsError::Type`] when the
/// key, the layer or the value is refused; [`SettingsError::Toml`] when the user file is broken
/// (it is never overwritten); [`SettingsError::Command`] when the project write fails.
pub fn set(target: Target<'_>, key: &str, value: serde_json::Value) -> Result<(), SettingsError> {
    set_with(target, definition(key)?, value)
}

/// [`set`] for a given definition.
pub(crate) fn set_with(
    target: Target<'_>,
    def: &Setting,
    value: serde_json::Value,
) -> Result<(), SettingsError> {
    check_layer(def, target.layer())?;
    let value = typed(def, value)?;
    // An empty or blank text or folder is "not set": clearing a field removes the line.
    if matches!(def.value, ValueType::Text | ValueType::Folder)
        && value.as_str().is_some_and(|text| text.trim().is_empty())
    {
        return edit(target, |file| Ok(file.remove(def.key)));
    }
    edit(target, |file| file.set(def.key, value).map(|()| true))
}

/// Removes `key` from the target layer, so a lower layer shows again.
///
/// # Errors
/// As [`set`], without the value check.
pub fn reset(target: Target<'_>, key: &str) -> Result<(), SettingsError> {
    let def = definition(key)?;
    check_layer(def, target.layer())?;
    edit(target, |file| Ok(file.remove(def.key)))
}

/// Sets the severity of a configurable rule in the project file.
///
/// # Errors
/// [`SettingsError::Rule`] for a guardrail (`always blocks`) or a fixed rule (`fixed`), checked
/// before a plan is built; [`SettingsError::Unknown`] for an unknown rule;
/// [`SettingsError::Type`] for a severity other than `error` or `warning`.
pub fn set_rule(ws: &mut Workspace, rule: &str, severity: &str) -> Result<(), SettingsError> {
    check_configurable(rule)?;
    if !matches!(severity, "error" | "warning") {
        return Err(SettingsError::Type {
            key: rule_key(rule),
            expected: "`error` or `warning`".to_string(),
        });
    }
    let value = Value::from(severity);
    edit(Target::Project(ws), |file| {
        file.set_path(&["validate", "severity", rule], value)
            .map(|()| true)
    })
}

/// Removes the severity of a configurable rule from the project file, so the default shows again.
///
/// # Errors
/// As [`set_rule`], without the severity check.
pub fn reset_rule(ws: &mut Workspace, rule: &str) -> Result<(), SettingsError> {
    check_configurable(rule)?;
    edit(Target::Project(ws), |file| Ok(file.remove(&rule_key(rule))))
}

fn rule_key(rule: &str) -> String {
    format!("validate.severity.{rule}")
}

/// Refuses a guardrail, a fixed rule and an unknown rule, before anything is planned.
fn check_configurable(rule: &str) -> Result<(), SettingsError> {
    let key = rule_key(rule);
    let refuse = |reason: &str| SettingsError::Rule {
        key: key.clone(),
        reason: reason.to_string(),
    };
    if rules::is_guardrail(rule) {
        return Err(refuse("always blocks"));
    }
    let registry = builtin().map_err(|e| refuse(&format!("rules unavailable: {e}")))?;
    let info = rules::all(&registry)
        .into_iter()
        .find(|info| info.id == rule)
        .ok_or_else(|| SettingsError::Unknown { key: key.clone() })?;
    match info.class {
        RuleClass::Guardrail => Err(refuse("always blocks")),
        RuleClass::Fixed => Err(refuse("fixed")),
        RuleClass::Configurable => Ok(()),
    }
}

fn definition(key: &str) -> Result<&'static Setting, SettingsError> {
    setting(key).ok_or_else(|| SettingsError::Unknown {
        key: key.to_string(),
    })
}

fn check_layer(def: &Setting, layer: Layer) -> Result<(), SettingsError> {
    if def.layers.allows(layer) {
        return Ok(());
    }
    Err(SettingsError::NotAllowed {
        key: def.key.to_string(),
        layer,
    })
}

/// The TOML value for `value`, when it has the type of the setting.
fn typed(def: &Setting, value: serde_json::Value) -> Result<Value, SettingsError> {
    let wrong = |expected: &str| SettingsError::Type {
        key: def.key.to_string(),
        expected: expected.to_string(),
    };
    match (def.value, value) {
        (ValueType::Bool, serde_json::Value::Bool(b)) => Ok(Value::from(b)),
        (ValueType::Bool, _) => Err(wrong("a boolean")),
        (ValueType::Text | ValueType::Folder, serde_json::Value::String(s)) => Ok(Value::from(s)),
        (ValueType::Text | ValueType::Folder, _) => Err(wrong("a string")),
        (ValueType::Choice(choices), serde_json::Value::String(s))
            if choices.iter().any(|c| c.value == s) =>
        {
            Ok(Value::from(s))
        }
        (ValueType::Choice(choices), _) => {
            let list: Vec<&str> = choices.iter().map(|c| c.value).collect();
            Err(wrong(&format!("one of {}", list.join(", "))))
        }
        (ValueType::Secret, _) => Err(wrong("nothing: a secret lives in the credential store")),
    }
}

/// Reads the target file, lets `change` edit it, and writes the result when `change` says it
/// changed something.
fn edit(
    target: Target<'_>,
    change: impl FnOnce(&mut LayerFile) -> Result<bool, SettingsError>,
) -> Result<(), SettingsError> {
    match target {
        Target::User(dir) => {
            let path = dir.join(USER_FILE);
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(source) => return Err(SettingsError::Io { path, source }),
            };
            let mut file = parse(&text, &path)?;
            if change(&mut file)? {
                write_user(&path, &file.render())?;
            }
            Ok(())
        }
        Target::Project(ws) => {
            let (mut file, base) = read_project(ws)?;
            if change(&mut file)? {
                commit(ws, base, &file.render())?;
            }
            Ok(())
        }
    }
}

fn parse(text: &str, path: &Path) -> Result<LayerFile, SettingsError> {
    LayerFile::parse(text).map_err(|e| match e {
        SettingsError::Toml { message, .. } => SettingsError::Toml {
            path: path.to_path_buf(),
            message,
        },
        other => other,
    })
}

/// The project file as it is now, and its base; an empty file and no base when it is missing.
fn read_project(ws: &Workspace) -> Result<(LayerFile, Option<Base>), SettingsError> {
    let Some((bytes, base)) = ws.read(PROJECT_FILE)? else {
        return Ok((LayerFile::parse("")?, None));
    };
    let path = Path::new(PROJECT_FILE);
    let text = String::from_utf8(bytes).map_err(|e| SettingsError::Toml {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    Ok((parse(&text, path)?, Some(base)))
}

/// Writes `text` over the project file read with `base`, or creates it when there was none.
fn commit(ws: &mut Workspace, base: Option<Base>, text: &str) -> Result<(), SettingsError> {
    let command: Box<dyn Command> = match base {
        Some(base) => Box::new(Write {
            path: PROJECT_FILE.to_string(),
            base,
            text: text.to_string(),
        }),
        None => Box::new(Create {
            path: PROJECT_FILE.to_string(),
            text: text.to_string(),
        }),
    };
    ws.run(command.as_ref())?;
    Ok(())
}

#[cfg(test)]
mod tests;
