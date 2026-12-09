//! The registry of the generators in effect and their catalogue (P09 §5.5): every merged
//! `[generators.<id>]` table, built through its adapter, with the build error kept for an entry
//! that cannot be built so the page can list it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use theos_gen_protocol::Description;

use super::adapters::{ADAPTERS, AdapterContext};
use super::{GenError, Generator};
use crate::settings::generators::{MergedGenerator, merged};
use crate::settings::resolve::{Layered, load};
use crate::settings::{PROJECT_FILE, SettingsError};
use crate::{StudioError, Workspace, user_settings};

/// One generator of the registry: built, or the reason it could not be.
struct Entry {
    id: String,
    adapter: String,
    produces: Vec<String>,
    built: Result<Arc<dyn Generator>, String>,
}

/// The generators in effect for a project, by id, in the order of the settings.
pub struct Registry {
    entries: Vec<Entry>,
}

/// One line of the catalogue.
#[derive(Debug, Clone)]
pub struct CatalogueEntry {
    /// The id, the table name.
    pub id: String,
    /// The adapter, empty when missing.
    pub adapter: String,
    /// What the table says it produces.
    pub produces: Vec<String>,
    /// What the generator reports about itself, or why it could not be built or described.
    pub describe: Result<Description, String>,
}

impl Registry {
    /// Builds every generator of the three layers; an entry that cannot be built stays, with its
    /// error. Relative `recipes` and a `command[0]` with a path separator resolve against
    /// `project_root`.
    #[must_use]
    pub fn load(layered: &Layered, enabled_parts: &[String], project_root: &Path) -> Registry {
        Registry::load_with(layered, enabled_parts, project_root, &[])
    }

    /// [`Registry::load`] with `extra_recipe_dirs` handed to every adapter that takes recipe
    /// folders (`theos gen run --recipe-file`).
    #[must_use]
    pub fn load_with(
        layered: &Layered,
        enabled_parts: &[String],
        project_root: &Path,
        extra_recipe_dirs: &[PathBuf],
    ) -> Registry {
        let entries = merged(layered, enabled_parts)
            .iter()
            .map(|generator| entry(generator, project_root, extra_recipe_dirs))
            .collect();
        Registry { entries }
    }

    /// The registry of an open project: the user and project settings and the project's enabled
    /// parts.
    ///
    /// # Errors
    /// [`StudioError::UserSettings`] when a settings file cannot be read.
    pub fn for_workspace(workspace: &Workspace) -> Result<Registry, StudioError> {
        Registry::for_workspace_with(workspace, &[])
    }

    /// [`Registry::for_workspace`] with `extra_recipe_dirs`, as [`Registry::load_with`].
    ///
    /// # Errors
    /// [`StudioError::UserSettings`] when a settings file cannot be read.
    pub fn for_workspace_with(
        workspace: &Workspace,
        extra_recipe_dirs: &[PathBuf],
    ) -> Result<Registry, StudioError> {
        let project = workspace.project();
        let user_dir = user_settings::folder();
        let layered = load(user_dir.as_deref(), Some(project.root())).map_err(|e| {
            let path = match &e {
                SettingsError::Io { path, .. } | SettingsError::Toml { path, .. } => path.clone(),
                _ => project.root().join(PROJECT_FILE),
            };
            StudioError::UserSettings {
                path,
                message: e.to_string(),
            }
        })?;
        Ok(Registry::load_with(
            &layered,
            project.enabled_parts(),
            project.root(),
            extra_recipe_dirs,
        ))
    }

    /// The adapter of the generator `id`, when the registry has it.
    #[must_use]
    pub fn adapter(&self, id: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.adapter.as_str())
    }

    /// The generator `id`.
    ///
    /// # Errors
    /// [`GenError::Refused`]: no such generator, or its entry could not be built (the build
    /// error).
    pub fn get(&self, id: &str) -> Result<&dyn Generator, GenError> {
        self.built(id).map(AsRef::as_ref)
    }

    /// The generator `id`, shared, for the worker threads of a run that outlive the borrow.
    ///
    /// # Errors
    /// As [`Registry::get`].
    pub(crate) fn shared(&self, id: &str) -> Result<Arc<dyn Generator>, GenError> {
        self.built(id).map(Arc::clone)
    }

    fn built(&self, id: &str) -> Result<&Arc<dyn Generator>, GenError> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| GenError::Refused(format!("unknown generator {id}")))?;
        match &entry.built {
            Ok(generator) => Ok(generator),
            Err(message) => Err(GenError::Refused(message.clone())),
        }
    }
}

fn entry(generator: &MergedGenerator, root: &Path, extra_recipe_dirs: &[PathBuf]) -> Entry {
    let text = |key: &str| {
        generator
            .table
            .get(key)
            .and_then(|item| item.as_str())
            .map(str::to_string)
    };
    let adapter = text("adapter").unwrap_or_default();
    let produces = generator
        .table
        .get("produces")
        .and_then(|item| item.as_array())
        .map(|array| {
            array
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let built = if generator.not_a_table {
        Err("not a table".to_string())
    } else if adapter.is_empty() {
        Err("missing `adapter`".to_string())
    } else if let Some((_, build)) = ADAPTERS.iter().find(|(name, _)| *name == adapter) {
        build(&AdapterContext {
            project_root: root,
            table: &generator.table,
            extra_recipe_dirs,
        })
        .map(Arc::from)
    } else {
        Err(format!("unknown adapter {adapter}"))
    };
    Entry {
        id: generator.id.clone(),
        adapter,
        produces,
        built,
    }
}

/// Every generator of the registry with what it reports about itself. Process generators are
/// started to describe themselves, so this can take a moment.
#[must_use]
pub fn catalogue(registry: &Registry) -> Vec<CatalogueEntry> {
    registry
        .entries
        .iter()
        .map(|e| CatalogueEntry {
            id: e.id.clone(),
            adapter: e.adapter.clone(),
            produces: e.produces.clone(),
            describe: match &e.built {
                Ok(generator) => generator.describe().map_err(|error| error.to_string()),
                Err(message) => Err(message.clone()),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests;
