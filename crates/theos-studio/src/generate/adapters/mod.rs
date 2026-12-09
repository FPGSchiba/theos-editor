//! The adapters: each turns a merged `[generators.<id>]` table into a [`Generator`], and each is
//! one module plus one line of [`ADAPTERS`].
//!
//! - [`builtin`]: a generator linked into this build, looked up in [`builtin::BUILTINS`].
//! - [`builtin_map`]: the `theos-maps` built-in, in-process.
//! - [`process`]: a process generator speaking the stdio protocol.

pub mod builtin;
pub mod builtin_map;
pub mod process;

use std::path::{Path, PathBuf};

use toml_edit::Table;

use super::Generator;

/// What an adapter is built from.
#[derive(Debug, Clone, Copy)]
pub struct AdapterContext<'a> {
    /// The project root; relative paths of the table resolve against it.
    pub project_root: &'a Path,
    /// The generator's merged settings table.
    pub table: &'a Table,
    /// Recipe folders searched after the table's own, last one winning (a `--recipe-file`'s
    /// temporary folder).
    pub extra_recipe_dirs: &'a [PathBuf],
}

/// Builds a generator from its context, or says why it cannot.
pub type AdapterFn = fn(&AdapterContext<'_>) -> Result<Box<dyn Generator>, String>;

/// The adapters by the name of the table's `adapter` key.
pub const ADAPTERS: &[(&str, AdapterFn)] =
    &[("builtin", builtin::build), ("process", process::build)];

/// The text at `key`, or why it is missing.
fn text<'t>(table: &'t Table, key: &str) -> Result<&'t str, String> {
    table
        .get(key)
        .and_then(|item| item.as_str())
        .ok_or_else(|| format!("missing or non-text `{key}`"))
}

/// `path` resolved against the project root when it is relative.
fn resolve(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

/// A settings table from TOML text, for tests.
#[cfg(test)]
fn table(text: &str) -> Result<Table, toml_edit::TomlError> {
    Ok(text.parse::<toml_edit::DocumentMut>()?.as_table().clone())
}
