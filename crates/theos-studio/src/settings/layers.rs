//! Reading and writing one settings layer file, format-preserving (P14 §5.2).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use super::SettingsError;

const BOM: char = '\u{feff}';

/// A parsed settings file that remembers its BOM and line ends.
#[derive(Debug, Clone)]
pub struct LayerFile {
    doc: DocumentMut,
    crlf: bool,
    bom: bool,
}

impl LayerFile {
    /// Parses `text`, noting a leading BOM and CRLF line ends.
    ///
    /// # Errors
    /// [`SettingsError::Toml`] (with an empty path) when the text is not TOML.
    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        let (bom, body) = match text.strip_prefix(BOM) {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let doc = body
            .parse::<DocumentMut>()
            .map_err(|e| SettingsError::Toml {
                path: PathBuf::new(),
                message: describe(&e, body),
            })?;
        Ok(Self {
            doc,
            crlf: body.contains("\r\n"),
            bom,
        })
    }

    /// The value at a dotted key, however the file spells the nesting.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Value> {
        let mut table: &dyn TableLike = self.doc.as_table();
        let mut parts = key.split('.').peekable();
        while let Some(part) = parts.next() {
            let item = table.get(part)?;
            if parts.peek().is_none() {
                return item.as_value().cloned();
            }
            table = item.as_table_like()?;
        }
        None
    }

    /// The table at a dotted key, however the file spells it; `None` when it is not a table.
    #[must_use]
    pub fn table(&self, key: &str) -> Option<&dyn TableLike> {
        let mut table: &dyn TableLike = self.doc.as_table();
        for part in key.split('.') {
            table = table.get(part)?.as_table_like()?;
        }
        Some(table)
    }

    /// Sets the value at a dotted key. An existing item is edited in place (its spelling and
    /// comment stay); a missing one is created, with a normal `[table]` for each missing level.
    ///
    /// # Errors
    /// [`SettingsError::Type`] when a level of the key holds a value that is not a table; the
    /// document is left unchanged.
    pub fn set(&mut self, key: &str, value: Value) -> Result<(), SettingsError> {
        let parts: Vec<&str> = key.split('.').collect();
        set_in(self.doc.as_table_mut(), &parts, value, key)
    }

    /// Like [`LayerFile::set`], for a key given as its segments; a segment may hold a `.` or a
    /// `/`, as a rule id does.
    ///
    /// # Errors
    /// As [`LayerFile::set`].
    pub fn set_path(&mut self, parts: &[&str], value: Value) -> Result<(), SettingsError> {
        set_in(self.doc.as_table_mut(), parts, value, &parts.join("."))
    }

    /// Removes the key and any table it leaves empty; whether it was there.
    pub fn remove(&mut self, key: &str) -> bool {
        let parts: Vec<&str> = key.split('.').collect();
        remove_in(self.doc.as_table_mut(), &parts)
    }

    /// Every leaf key, dotted, in file order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect(self.doc.as_table(), "", &mut out);
        out
    }

    /// The file text with the BOM and line ends it was read with.
    #[must_use]
    pub fn render(&self) -> String {
        let mut text = self.doc.to_string();
        if self.crlf {
            text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        if self.bom {
            text.insert(0, BOM);
        }
        text
    }
}

/// The parser's description with line and column, never the source text: its own display quotes
/// the offending line, which may hold a secret.
fn describe(error: &toml_edit::TomlError, text: &str) -> String {
    let offset = error.span().map_or(0, |span| span.start).min(text.len());
    let before = text.get(..offset).unwrap_or_default();
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    format!("{} at line {line}, column {column}", error.message())
}

fn set_in(
    table: &mut dyn TableLike,
    parts: &[&str],
    value: Value,
    key: &str,
) -> Result<(), SettingsError> {
    let Some((first, rest)) = parts.split_first() else {
        return Ok(());
    };
    if rest.is_empty() {
        match table.get_mut(first) {
            Some(Item::Value(old)) => {
                let mut value = value;
                *value.decor_mut() = old.decor().clone();
                *old = value;
            }
            _ => {
                table.insert(first, Item::Value(value));
            }
        }
        return Ok(());
    }
    match table.get(first) {
        Some(item) if item.is_table_like() => {}
        Some(Item::None) | None => {
            let mut new = Table::new();
            // Only the table that holds the value gets a header of its own.
            new.set_implicit(rest.len() > 1);
            table.insert(first, Item::Table(new));
        }
        Some(_) => {
            return Err(SettingsError::Type {
                key: key.to_string(),
                expected: format!("a table at `{first}`"),
            });
        }
    }
    match table.get_mut(first).and_then(Item::as_table_like_mut) {
        Some(child) => set_in(child, rest, value, key),
        None => Ok(()),
    }
}

fn remove_in(table: &mut dyn TableLike, parts: &[&str]) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        return false;
    };
    if rest.is_empty() {
        return table.remove(first).is_some();
    }
    let Some(child) = table.get_mut(first).and_then(Item::as_table_like_mut) else {
        return false;
    };
    let removed = remove_in(child, rest);
    if removed && child.is_empty() {
        table.remove(first);
    }
    removed
}

fn collect(table: &dyn TableLike, prefix: &str, out: &mut Vec<String>) {
    for (name, item) in table.iter() {
        let key = format!("{prefix}{name}");
        match item {
            Item::Value(Value::InlineTable(inline)) => collect(inline, &format!("{key}."), out),
            Item::Value(_) => out.push(key),
            Item::Table(child) => collect(child, &format!("{key}."), out),
            Item::ArrayOfTables(_) | Item::None => {}
        }
    }
}

/// Writes `text` to the user file atomically: a temp file in the same folder, then a rename.
/// The folder is created when missing; on failure the old file stays and no temp file is left.
///
/// # Errors
/// [`SettingsError::Io`] for any file system failure.
pub fn write_user(path: &Path, text: &str) -> Result<(), SettingsError> {
    let io = |source| SettingsError::Io {
        path: path.to_path_buf(),
        source,
    };
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(parent).map_err(io)?;
    let mut file = NamedTempFile::new_in(parent).map_err(io)?;
    file.write_all(text.as_bytes()).map_err(io)?;
    file.persist(path).map_err(|e| io(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests;
