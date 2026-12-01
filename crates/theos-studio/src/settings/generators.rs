//! The Generators page: the merged `[generators.<id>]` tables and a status worked out without
//! running anything (P14 §5.6).

use std::path::Path;

use serde::Serialize;
use toml_edit::{DocumentMut, TableLike};

use super::Layer;
use super::resolve::Layered;

/// The generator tables a part brings by default, as TOML, keyed by part. `maps` is the
/// `[generators.maps]` block of `docs/generators.md` §2.
pub const PART_DEFAULTS: &[(&str, &str)] = &[(
    "maps",
    r#"[generators.maps]
adapter   = "builtin"
generator = "theos-maps"
recipes   = "tools/maps/recipes"
produces  = ["map"]
"#,
)];

/// The generators linked into this build.
pub const BUILTIN: &[&str] = &["theos-maps"];

/// What is known about a generator without running it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum GeneratorStatus {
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

/// One generator of the page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GeneratorRow {
    /// The id, the table name.
    pub id: String,
    /// The adapter, empty when missing.
    pub adapter: String,
    /// What it produces.
    pub produces: Vec<String>,
    /// [`Layer::Default`] for a part default, else [`Layer::Project`].
    pub layer: Layer,
    /// The status.
    pub status: GeneratorStatus,
    /// What the generator itself reports (P09's `describe`); not filled yet.
    pub detail: Option<String>,
}

/// The generators in effect: defaults of the enabled parts, each replaced whole by a project
/// entry with the same id, then the project entries in file order.
#[must_use]
pub fn rows(
    layered: &Layered,
    enabled_parts: &[String],
    project_root: Option<&Path>,
) -> Vec<GeneratorRow> {
    let mut out: Vec<GeneratorRow> = Vec::new();
    let project = layered
        .project
        .as_ref()
        .and_then(|file| file.table("generators"));
    let overridden = |id: &str| project.is_some_and(|t| t.contains_key(id));
    for (part, text) in PART_DEFAULTS {
        if !enabled_parts.iter().any(|p| p == part) {
            continue;
        }
        let Ok(doc) = text.parse::<DocumentMut>() else {
            continue;
        };
        let Some(table) = doc.get("generators").and_then(|g| g.as_table_like()) else {
            continue;
        };
        for (id, item) in table.iter() {
            if let (false, Some(entry)) = (overridden(id), item.as_table_like()) {
                out.push(row(id, entry, Layer::Default, project_root));
            }
        }
    }
    if let Some(table) = project {
        for (id, item) in table.iter() {
            let layer = Layer::Project;
            match item.as_table_like() {
                Some(entry) => out.push(row(id, entry, layer, project_root)),
                None => out.push(GeneratorRow {
                    id: id.to_string(),
                    adapter: String::new(),
                    produces: Vec::new(),
                    layer,
                    status: GeneratorStatus::Invalid("not a table".into()),
                    detail: None,
                }),
            }
        }
    }
    out
}

fn row(id: &str, entry: &dyn TableLike, layer: Layer, root: Option<&Path>) -> GeneratorRow {
    let adapter = text_of(entry, "adapter").unwrap_or_default();
    GeneratorRow {
        id: id.to_string(),
        produces: strings_of(entry, "produces").unwrap_or_default(),
        status: status(&adapter, entry, root),
        adapter,
        layer,
        detail: None,
    }
}

fn status(adapter: &str, entry: &dyn TableLike, root: Option<&Path>) -> GeneratorStatus {
    let invalid = |why: &str| GeneratorStatus::Invalid(why.to_string());
    match adapter {
        "" => invalid("missing `adapter`"),
        "builtin" => match text_of(entry, "generator") {
            None => invalid("missing `generator`"),
            Some(name) if BUILTIN.contains(&name.as_str()) => GeneratorStatus::BuiltIn,
            Some(_) => GeneratorStatus::UnknownBuiltin,
        },
        "process" => match strings_of(entry, "command").as_deref() {
            None | Some([]) => invalid("missing or empty `command`"),
            Some([program, ..]) if program.is_empty() => invalid("empty command"),
            Some([program, ..]) if found(program, root) => GeneratorStatus::Ready,
            Some([program, ..]) => GeneratorStatus::CommandNotFound(program.clone()),
        },
        "comfyui" => match text_of(entry, "url") {
            None => invalid("missing `url`"),
            Some(url) if url::Url::parse(&url).is_ok() => GeneratorStatus::Configured,
            Some(url) => GeneratorStatus::Invalid(format!("`url` does not parse: {url}")),
        },
        other => GeneratorStatus::Invalid(format!("unknown adapter `{other}`")),
    }
}

/// An absolute path must be a file; a relative one is looked up under the project root; a bare name only on `PATH`.
fn found(program: &str, root: Option<&Path>) -> bool {
    if program.contains(['/', '\\']) {
        let path = Path::new(program);
        if path.is_absolute() {
            path.is_file()
        } else {
            root.is_some_and(|root| root.join(path).is_file())
        }
    } else {
        which::which(program).is_ok()
    }
}

fn text_of(entry: &dyn TableLike, key: &str) -> Option<String> {
    entry.get(key)?.as_str().map(str::to_string)
}

/// The array at `key` when every element is text.
fn strings_of(entry: &dyn TableLike, key: &str) -> Option<Vec<String>> {
    entry
        .get(key)?
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests;
