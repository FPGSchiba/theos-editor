//! Run requests (P09 §5.6): what a caller asks for ([`RunRequest`]) and what is ready to start
//! ([`PreparedRequest`]) once the seeds, the recipe, the inputs, `from` and the notes are checked.
//!
//! - `fillers`: the input types that need more than the inputs rule ([`FILLERS`]), one module each.
//! - `feature`: the `feature` input.
//! - `from`: the `from` version and its binaries.
//! - `notes`: the parent's open notes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use theos_content::Record;
use theos_gen_protocol::rules::{self, Violation};
use theos_gen_protocol::{InputDecl, Note, Recipe};

use super::{GenError, Registry};
use crate::Workspace;

mod feature;
mod fillers;
mod from;
mod notes;

pub use fillers::{FILLERS, FillContext, Filler};
pub(crate) use from::version_owner;
pub use from::{FromKind, FromVersion};

/// The most seeds one run may have.
pub const MAX_SEEDS: usize = 64;

/// What a caller asks a generator for.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    /// The generator id, as registered.
    pub generator: String,
    /// The recipe id.
    pub recipe: String,
    /// The seeds: one to 64 distinct values.
    pub seeds: Vec<u64>,
    /// The inputs as given.
    pub inputs: Map<String, Value>,
    /// The `map` or `concept` record the run is for.
    pub parent: Option<String>,
    /// The version the run starts from: one of the parent, or for a child map (a recipe with a
    /// `feature` input) one of another map, its parent map.
    pub from: Option<String>,
}

/// A request that has been checked and completed, ready to become one job per seed.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedRequest {
    /// The generator id.
    pub generator: String,
    /// The recipe, as the generator describes it.
    pub recipe: Recipe,
    /// The seeds.
    pub seeds: Vec<u64>,
    /// The checked and completed inputs.
    pub inputs: Map<String, Value>,
    /// The file sent as the source: the hash-checked output of the `from` version.
    pub from_path: Option<PathBuf>,
    /// The id of the `from` version.
    pub from_version: Option<String>,
    /// How the `from` version relates to the parent; set exactly when `from_version` is.
    pub from_kind: Option<FromKind>,
    /// The parent's open notes; empty unless the generator accepts notes.
    pub notes: Vec<Note>,
    /// The parent's id.
    pub parent: Option<String>,
}

/// Checks `request` and completes it: seeds, recipe, inputs and their fillers, the `from`
/// version and the parent's open notes.
///
/// `workspace` is the one whose records are read (the human's, or an agent session's worktree)
/// and `binaries` the binaries folder.
///
/// # Errors
/// [`GenError::Refused`] naming what is wrong with the request; [`GenError::Failed`] when a
/// record or file cannot be read.
pub fn prepare(
    registry: &Registry,
    workspace: &Workspace,
    binaries: Option<&Path>,
    request: &RunRequest,
) -> Result<PreparedRequest, GenError> {
    prepare_with(registry, workspace, binaries, request, None)
}

/// [`prepare`] for a caller that has a plain file instead of a `from` version (`theos gen run
/// --from <path>`): the file is sent as the source, and a `feature` input is accepted as
/// written, since there is no version whose features could be checked. Request `from` must be
/// `None` then.
///
/// # Errors
/// As [`prepare`]; [`GenError::Refused`] when both a version and a file are given.
pub fn prepare_with(
    registry: &Registry,
    workspace: &Workspace,
    binaries: Option<&Path>,
    request: &RunRequest,
    from_file: Option<&Path>,
) -> Result<PreparedRequest, GenError> {
    if from_file.is_some() && request.from.is_some() {
        return Err(GenError::Refused(
            "give a `from` version or a `from` file, not both".to_owned(),
        ));
    }
    check_seeds(&request.seeds)?;
    let generator = registry.get(&request.generator)?;
    let description = generator.describe()?;
    let recipe = description
        .recipes
        .into_iter()
        .find(|r| r.id == request.recipe)
        .ok_or_else(|| {
            GenError::Refused(format!(
                "generator {} has no recipe {}",
                request.generator, request.recipe
            ))
        })?;
    let mut inputs = rules::inputs(&recipe, &request.inputs).map_err(|v| refuse(&v))?;
    let child_source = recipe
        .inputs
        .values()
        .any(|decl| matches!(decl, InputDecl::Feature { .. }));
    let from = request
        .from
        .as_deref()
        .map(|id| {
            FromVersion::resolve(
                workspace,
                binaries,
                id,
                request.parent.as_deref(),
                child_source,
            )
        })
        .transpose()?;
    let from_path = match from_file {
        Some(file) => Some(file.to_path_buf()),
        None => from.as_ref().map(FromVersion::source_path).transpose()?,
    };
    fillers::fill(
        &FillContext {
            from: from.as_ref(),
            from_file: from_file.is_some(),
        },
        &recipe,
        &mut inputs,
    )?;
    let notes = match (&request.parent, description.accepts_notes) {
        (Some(parent), true) => notes::open_notes(workspace, parent)?,
        _ => Vec::new(),
    };
    Ok(PreparedRequest {
        generator: request.generator.clone(),
        recipe,
        seeds: request.seeds.clone(),
        inputs,
        from_path,
        from_version: request.from.clone(),
        from_kind: from.as_ref().map(FromVersion::kind),
        notes,
        parent: request.parent.clone(),
    })
}

fn check_seeds(seeds: &[u64]) -> Result<(), GenError> {
    if seeds.is_empty() || seeds.len() > MAX_SEEDS {
        return Err(GenError::Refused(format!(
            "a run needs 1 to {MAX_SEEDS} seeds, got {}",
            seeds.len()
        )));
    }
    let distinct: BTreeSet<&u64> = seeds.iter().collect();
    if distinct.len() != seeds.len() {
        return Err(GenError::Refused("the seeds must be distinct".to_owned()));
    }
    Ok(())
}

fn refuse(violation: &Violation) -> GenError {
    GenError::Refused(format!("{}: {}", violation.rule, violation.detail))
}

/// The record `id` of the workspace, read from its file.
pub(crate) fn read_by_id(workspace: &Workspace, id: &str) -> Result<(Record, String), GenError> {
    let found = workspace
        .index()
        .record(id)
        .map_err(|e| GenError::Failed(e.to_string()))?;
    let summary = found
        .into_iter()
        .next()
        .ok_or_else(|| GenError::Refused(format!("no record {id}")))?;
    let file = workspace.project().root().join(&summary.path);
    let record = theos_content::read_record(&file)
        .map_err(|e| GenError::Failed(format!("{}: {e}", file.display())))?;
    Ok((record, summary.kind.unwrap_or_default()))
}

#[cfg(test)]
mod tests;
