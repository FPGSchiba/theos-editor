//! Reading runs from any process: one run, every run of a project, and discarding a run. A seed
//! that is still queued or running while nobody holds the owner lock reads as abandoned.

use std::path::{Path, PathBuf};

use super::file::{self, Kept, RunFile, SeedState};
use super::worker::seed_folder;
use super::{id, owner, remove, runs_folder};
use crate::generate::GenError;

/// The run `id` of the project, as its owner last wrote it.
///
/// # Errors
/// [`GenError::Refused`] when there is no such run; [`GenError::Io`] or [`GenError::Failed`]
/// when its file cannot be read.
pub fn read_run(project_root: &Path, id: &str) -> Result<RunFile, GenError> {
    read_folder(&run_dir(project_root, id)?)
}

/// Every run of the project, newest first. A folder whose `run.json` cannot be read is left
/// out with a warning.
///
/// # Errors
/// [`GenError::Io`] when the runs folder cannot be listed.
pub fn list_runs(project_root: &Path) -> Result<Vec<RunFile>, GenError> {
    let folder = runs_folder(project_root);
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(GenError::Io {
                path: folder,
                source,
            });
        }
    };
    let mut runs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| GenError::Io {
            path: folder.clone(),
            source,
        })?;
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        match read_folder(&dir) {
            Ok(run) => runs.push(run),
            Err(error) => tracing::warn!(dir = %dir.display(), %error, "cannot read a run"),
        }
    }
    runs.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(runs)
}

/// Removes the run `id` and its outputs.
///
/// # Errors
/// [`GenError::Refused`] when there is no such run or its owner still runs it; [`GenError::Io`]
/// when the folder cannot be removed.
pub fn discard(project_root: &Path, id: &str) -> Result<(), GenError> {
    let dir = run_dir(project_root, id)?;
    if owner::is_owned(&dir)? {
        return Err(GenError::Refused(format!("run {id} is still running")));
    }
    remove::remove_dir(&dir, remove::RETRY_FOR).map_err(|source| GenError::Io { path: dir, source })
}

/// The folder of run `id`, which must exist.
fn run_dir(project_root: &Path, id: &str) -> Result<PathBuf, GenError> {
    let dir = runs_folder(project_root).join(id);
    if !id::is_valid(id) || !dir.join(file::RUN_FILE).is_file() {
        return Err(GenError::Refused(format!("no run {id}")));
    }
    Ok(dir)
}

/// The run in `dir`, with abandoned seeds marked and each seed's keeps.
pub(super) fn read_folder(dir: &Path) -> Result<RunFile, GenError> {
    let mut run = file::read(dir)?;
    let owned = owner::is_owned(dir)?;
    for seed in &mut run.seeds {
        if !owned && seed.state.is_open() {
            seed.state = SeedState::Abandoned;
            seed.progress = None;
            seed.message = Some("its owner ended before it finished".to_owned());
        }
        seed.kept = kept(&dir.join(seed_folder(seed.seed)))?;
    }
    Ok(run)
}

/// The keeps in `<seed dir>/kept.json`; none when the file is missing.
fn kept(seed_dir: &Path) -> Result<Vec<Kept>, GenError> {
    let path = seed_dir.join("kept.json");
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| GenError::Failed(format!("{}: {e}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(GenError::Io { path, source }),
    }
}
