//! The Generators page: the merged `[generators.<id>]` tables and a status worked out without
//! running anything (P14 §5.6).

use std::path::Path;

use serde::Serialize;
use toml_edit::{DocumentMut, Table, TableLike};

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

/// The generators linked into this build: the names of the `builtin` adapter's table.
pub const BUILTIN: &[&str] = crate::generate::adapters::builtin::NAMES;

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
    /// The highest layer that set a key.
    pub layer: Layer,
    /// The status.
    pub status: GeneratorStatus,
    /// What the generator itself reports (P09's `describe`); not filled yet.
    pub detail: Option<String>,
}

/// One generator after the three layers are merged key by key (P09 J5).
#[derive(Debug, Clone)]
pub struct MergedGenerator {
    /// The id, the table name.
    pub id: String,
    /// The merged keys: part default, then user, then project; arrays are replaced whole.
    pub table: Table,
    /// The highest layer that set a key.
    pub layer: Layer,
    /// A layer wrote something that is not a table under this id; `table` holds what the
    /// layers below it set, or nothing.
    pub not_a_table: bool,
}

/// The generators in effect, in order of first appearance: the defaults of the enabled parts,
/// then the user file, then the project file. A key of a higher layer replaces the same key of
/// a lower one; the keys it does not name stay.
#[must_use]
pub fn merged(layered: &Layered, enabled_parts: &[String]) -> Vec<MergedGenerator> {
    let mut out: Vec<MergedGenerator> = Vec::new();
    for (part, text) in PART_DEFAULTS {
        if !enabled_parts.iter().any(|p| p == part) {
            continue;
        }
        if let Ok(doc) = text.parse::<DocumentMut>()
            && let Some(table) = doc.get("generators").and_then(|g| g.as_table_like())
        {
            overlay(&mut out, table, Layer::Default);
        }
    }
    let user = layered.user.as_ref().and_then(|f| f.table("generators"));
    let project = layered.project.as_ref().and_then(|f| f.table("generators"));
    for (table, layer) in [(user, Layer::User), (project, Layer::Project)] {
        if let Some(table) = table {
            overlay(&mut out, table, layer);
        }
    }
    out
}

fn overlay(out: &mut Vec<MergedGenerator>, generators: &dyn TableLike, layer: Layer) {
    for (id, item) in generators.iter() {
        let at = if let Some(at) = out.iter().position(|g| g.id == id) {
            at
        } else {
            out.push(MergedGenerator {
                id: id.to_string(),
                table: Table::new(),
                layer,
                not_a_table: false,
            });
            out.len() - 1
        };
        let entry = &mut out[at];
        entry.layer = layer;
        match item.as_table_like() {
            Some(keys) => {
                for (key, value) in keys.iter() {
                    entry.table.insert(key, value.clone());
                }
            }
            None => entry.not_a_table = true,
        }
    }
}

/// The generators in effect, each with its status.
#[must_use]
pub fn rows(
    layered: &Layered,
    enabled_parts: &[String],
    project_root: Option<&Path>,
) -> Vec<GeneratorRow> {
    merged(layered, enabled_parts)
        .iter()
        .map(|generator| {
            if generator.not_a_table {
                return GeneratorRow {
                    id: generator.id.clone(),
                    adapter: String::new(),
                    produces: Vec::new(),
                    layer: generator.layer,
                    status: GeneratorStatus::Invalid("not a table".into()),
                    detail: None,
                };
            }
            row(
                &generator.id,
                &generator.table,
                generator.layer,
                project_root,
            )
        })
        .collect()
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
