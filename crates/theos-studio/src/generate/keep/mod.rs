//! Keeping a run's seed on the human route (P09 §5.8): its outputs copied into the binaries
//! folder, a new version record made by one P06 `Create` under the repo lock, and the keep
//! appended to `s<seed>/kept.json` in that command's run.
//!
//! - `binaries`: [`copy_outputs`], the hashed copy into the binaries folder.
//! - `record`: [`version_request`], [`version_fields`] and [`step_fields`], the version record.
//! - `kept_file`: [`append_kept`], `s<seed>/kept.json`.

mod binaries;
mod kept_file;
mod record;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use theos_content::CalloutTitle;
use theos_gen_protocol::Manifest;

pub use binaries::copy_outputs;
pub(crate) use binaries::{HASH_MARK, hash_file};
pub use kept_file::append_kept;
pub use record::{step_fields, version_fields, version_request};

use super::GenError;
use super::request::{read_by_id, version_owner};
use super::run::{Kept, RunFile, SeedState, runs_folder, seed_folder};
use crate::command::{Applied, CommandError, EntryId, HumanRoute, Route};
use crate::create::{IdSource, NewRecord, run_new};
use crate::error::StudioError;
use crate::workspace::Workspace;

/// The version record a keep made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptVersion {
    /// The version id.
    pub id: String,
    /// The record's project-relative path, with `/`.
    pub path: String,
}

/// Keeps the `done` seed `seed` of `run` (a run in the workspace root's runs folder) as a new
/// version of the run's parent: copies its outputs into `binaries`, then creates the version
/// record through [`Workspace::run_with`] on the human route, whose plan picks the id under the
/// repo lock. In the same run, after the write and still under the lock, the keep is appended
/// to `s<seed>/kept.json`; when that fails, the version is kept anyway and a warning is logged.
///
/// `addresses` must be notes of the parent. A refused create leaves the copied files: their
/// names carry the hash, so they collide with nothing.
///
/// # Errors
/// [`StudioError::Generate`] when the seed is not done, the run has no parent, an address is no
/// note of the parent, a child map seed (frame with `origin_m`) comes from a run without
/// `from` or with a `from` of the parent itself, another seed's `from` is a version of another
/// record, the copy is refused or fails, or another writer took the version id between the
/// copy and the plan; [`StudioError::Command`] with
/// [`CommandError::Rejected`] when the record would introduce errors; the errors of
/// [`crate::create::create`] otherwise.
pub fn keep(
    workspace: &mut Workspace,
    binaries: &Path,
    run: &RunFile,
    seed: u64,
    addresses: &[String],
) -> Result<KeptVersion, StudioError> {
    let planned = plan(workspace, binaries, run, seed, addresses).map_err(|e| refused(&e))?;
    let request = version_request(
        &planned.parent_kind,
        &planned.parent,
        &planned.manifest,
        run.from.as_deref(),
        planned.outputs,
        addresses,
    );
    let expected = planned.version;
    let mut route = KeepRoute {
        run_dir: planned.run_dir,
        seed,
        expected: expected.clone(),
    };
    let created = run_new(
        workspace,
        NewRecord {
            request,
            ids: IdSource::NextVersion,
        },
        Some(&expected),
        &mut route,
    )?;
    if !created.written() {
        return Err(CommandError::Rejected {
            blocking: created.introduced,
            findings: created.findings,
        }
        .into());
    }
    Ok(KeptVersion {
        id: created.id,
        path: created.path,
    })
}

/// A keep up to its record: the seed checked, the version id picked in the workspace and the
/// outputs copied under it. The human keep and the agent pick both start here.
pub(crate) struct Planned {
    /// The run folder, in the runs folder of the project root.
    pub(crate) run_dir: PathBuf,
    /// The parent's id.
    pub(crate) parent: String,
    /// The parent's kind, `map` or `concept`.
    pub(crate) parent_kind: String,
    /// The version id: one above the highest version of the parent in the workspace.
    pub(crate) version: String,
    /// The seed's manifest.
    pub(crate) manifest: Manifest,
    /// Role to `path@sha256:<hex>` of the copied outputs.
    pub(crate) outputs: BTreeMap<String, String>,
}

/// Checks that `seed` of `run` (a run in the runs folder of `project_root`) can be kept under
/// its parent with `addresses`, picks the next version id among the parent's versions in
/// `workspace` and copies the seed's outputs into `binaries` under that id.
///
/// # Errors
/// [`GenError::Refused`] when the seed is not done, the run has no parent, an address is no note
/// of the parent, a child map seed comes from a run without `from` or with a `from` of the
/// parent itself, another seed's `from` is no version of the parent, or the copy is refused;
/// [`GenError::Io`] and [`GenError::Failed`] when a file or the index cannot be read.
pub(crate) fn plan_in(
    workspace: &Workspace,
    project_root: &Path,
    binaries: &Path,
    run: &RunFile,
    seed: u64,
    addresses: &[String],
) -> Result<Planned, GenError> {
    let run_dir = runs_folder(project_root).join(&run.id);
    let seed_dir = run_dir.join(seed_folder(seed));
    let done = run
        .seeds
        .iter()
        .any(|s| s.seed == seed && s.state == SeedState::Done);
    if !done {
        return Err(GenError::Refused(format!(
            "seed {seed} of run {} is not done",
            run.id
        )));
    }
    let parent = run.parent.clone().ok_or_else(|| {
        GenError::Refused(format!("run {} is for no record to keep it under", run.id))
    })?;
    let parent_kind = parent_kind(workspace, &parent, addresses)?;
    let manifest = read_manifest(&seed_dir)?;
    let child = manifest
        .frame
        .as_ref()
        .is_some_and(|f| f.origin_m.is_some());
    let child = parent_kind == "map" && child;
    check_from(workspace, run, seed, &parent, child)?;
    let records = workspace
        .index()
        .records()
        .map_err(|e| GenError::Failed(e.to_string()))?;
    let version_kind = format!("{parent_kind}-version");
    let next = crate::create::next_version_number(
        records
            .iter()
            .filter(|r| r.kind.as_deref() == Some(version_kind.as_str()))
            .map(|r| r.id.as_str()),
        &parent,
    );
    let version = format!("{parent}-v{next}");
    let kind_folder = if parent_kind == "map" {
        "maps"
    } else {
        "concepts"
    };
    let outputs = copy_outputs(
        binaries,
        kind_folder,
        &parent,
        &version,
        &seed_dir,
        &manifest.outputs,
    )?;
    Ok(Planned {
        run_dir,
        parent,
        parent_kind,
        version,
        manifest,
        outputs,
    })
}

/// [`plan_in`] for a run of the workspace's own project. The file names carry the version id the
/// command's plan is expected to pick; the plan picks it again under the lock, and a different
/// pick fails before anything is written.
fn plan(
    workspace: &Workspace,
    binaries: &Path,
    run: &RunFile,
    seed: u64,
    addresses: &[String],
) -> Result<Planned, GenError> {
    let root = workspace.project().root().to_path_buf();
    plan_in(workspace, &root, binaries, run, seed, addresses)
}

/// The human route, which also appends the keep to `kept.json` once the record is written,
/// still under the repo lock.
struct KeepRoute {
    run_dir: PathBuf,
    seed: u64,
    expected: String,
}

impl Route for KeepRoute {
    fn holds_lock(&self) -> bool {
        HumanRoute.holds_lock()
    }

    fn finish(
        &mut self,
        workspace: &mut Workspace,
        applied: Applied,
    ) -> Result<Option<EntryId>, CommandError> {
        let entry = HumanRoute.finish(workspace, applied)?;
        let kept = Kept {
            version: self.expected.clone(),
            by: "human".to_owned(),
            entry: None,
            review: None,
        };
        // The record is the source of truth: a keep whose `kept.json` cannot be updated is still
        // kept, and says so in the log.
        if let Err(error) = append_kept(&self.run_dir, self.seed, &kept) {
            let path = self.run_dir.join(seed_folder(self.seed)).join("kept.json");
            tracing::warn!(
                version = %self.expected,
                path = %path.display(),
                %error,
                "the version is kept, but kept.json was not updated"
            );
        }
        Ok(entry)
    }
}

/// The parent's kind (`map` or `concept`), after checking that every address is a note of it.
fn parent_kind(
    workspace: &Workspace,
    parent: &str,
    addresses: &[String],
) -> Result<String, GenError> {
    let (record, kind) = read_by_id(workspace, parent)?;
    if kind != "map" && kind != "concept" {
        return Err(GenError::Refused(format!(
            "{parent} is a {kind}, not a map or a concept"
        )));
    }
    let notes: Vec<String> = record
        .body()
        .callouts()
        .iter()
        .filter_map(|callout| match &callout.title {
            Some(CalloutTitle::Note(note)) => Some(note.id.text.clone()),
            _ => None,
        })
        .collect();
    if let Some(stray) = addresses.iter().find(|a| !notes.contains(a)) {
        return Err(GenError::Refused(format!("{stray} is no note of {parent}")));
    }
    Ok(kind)
}

/// Checks the run's `from` against the seed: a child map (`child`, a map frame with `origin_m`)
/// needs a `from` that is a version of another map, its parent map, and becomes `frame.parent`;
/// any other seed needs no `from` or one of `parent` itself, which becomes `from`. So neither the
/// human keep nor the agent pick writes a version whose `from` or `frame.parent` is wrong.
fn check_from(
    workspace: &Workspace,
    run: &RunFile,
    seed: u64,
    parent: &str,
    child: bool,
) -> Result<(), GenError> {
    let Some(from) = run.from.as_deref() else {
        if child {
            return Err(GenError::Refused(format!(
                "seed {seed} of run {} is a child map (its frame has `origin_m`); a child map run \
                 needs `from`, the parent map's version",
                run.id
            )));
        }
        return Ok(());
    };
    let owner = version_owner(workspace, from)?.owner;
    let own = owner.as_deref() == Some(parent);
    if child && own {
        return Err(GenError::Refused(format!(
            "seed {seed} of run {} is a child map (its frame has `origin_m`), but its `from` \
             {from} is a version of {parent} itself, not of a parent map",
            run.id
        )));
    }
    if !child && !own {
        return Err(GenError::Refused(format!(
            "seed {seed} of run {} is no child map (its frame has no `origin_m`), but its `from` \
             {from} is a version of {}, not of {parent}",
            run.id,
            owner.as_deref().unwrap_or("no record")
        )));
    }
    Ok(())
}

/// The seed's `manifest.json`.
fn read_manifest(seed_dir: &Path) -> Result<Manifest, GenError> {
    let path = seed_dir.join("manifest.json");
    let text = std::fs::read_to_string(&path).map_err(|source| GenError::Io {
        path: path.clone(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|e| GenError::Failed(format!("{}: {e}", path.display())))
}

fn refused(error: &GenError) -> StudioError {
    StudioError::Generate {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests;
