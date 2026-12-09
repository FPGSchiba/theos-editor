//! Reading runs from any process: one run, every run of a project, and discarding a run. A seed
//! that is still queued or running while nobody holds the owner lock reads as abandoned.

use std::path::{Path, PathBuf};

use super::file::{self, Kept, RunFile, SeedState};
use super::worker::seed_folder;
use super::{id, owner, remove, retry, runs_folder};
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
        // A folder without `run.json` is a run in the moment before its first write.
        if !dir.join(file::RUN_FILE).is_file() {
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
    read_folder_with(dir, owner::is_owned)
}

/// [`read_folder`] with the owner check given. The owner is checked BEFORE the file is read: the
/// writer writes its last file before it frees the lock, so a free lock means the file read
/// afterwards is the last one. Read first, a run that ends between the two would show the
/// last-but-one file's open seeds as abandoned.
fn read_folder_with(
    dir: &Path,
    is_owned: impl FnOnce(&Path) -> Result<bool, GenError>,
) -> Result<RunFile, GenError> {
    let owned = is_owned(dir)?;
    let mut run = file::read(dir)?;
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

/// The keeps in `<seed dir>/kept.json`; none when the file is missing, or none with a warning
/// when it does not parse. A file held for a moment by its writer is read again, as `run.json`.
fn kept(seed_dir: &Path) -> Result<Vec<Kept>, GenError> {
    let path = seed_dir.join("kept.json");
    match retry::retrying(retry::RETRY_FOR, || std::fs::read_to_string(&path)) {
        Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!(path = %path.display(), %error, "cannot read the keeps of a seed");
            Vec::new()
        })),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(GenError::Io { path, source }),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::generate::run::{Owner, OwnerFile, SeedFile};
    use crate::test_support::TestResult;

    fn run_file(state: SeedState) -> RunFile {
        let mut seed = SeedFile::queued(1);
        seed.state = state;
        RunFile {
            id: "r-20261204-101500-3fa2".into(),
            generator: "g".into(),
            recipe: "plain".into(),
            parent: None,
            from: None,
            inputs: Map::new(),
            notes: Vec::new(),
            owner: OwnerFile {
                by: Owner::Human,
                started: "2026-12-04T10:15:00Z".into(),
            },
            seeds: vec![seed],
        }
    }

    #[test]
    fn the_owner_is_checked_before_the_file_is_read() -> TestResult {
        let dir = tempfile::tempdir()?;
        file::write(dir.path(), &run_file(SeedState::Running))?;
        // The run ends right after the check: its last file lands, then the lock is free.
        let run = read_folder_with(dir.path(), |dir| {
            file::write(dir, &run_file(SeedState::Done))?;
            Ok(false)
        })?;
        assert_eq!(run.seeds[0].state, SeedState::Done);
        Ok(())
    }

    #[test]
    fn a_malformed_kept_file_reads_as_no_keeps() -> TestResult {
        let dir = tempfile::tempdir()?;
        file::write(dir.path(), &run_file(SeedState::Done))?;
        std::fs::create_dir(dir.path().join("s1"))?;
        std::fs::write(dir.path().join("s1/kept.json"), "not json")?;
        let run = read_folder(dir.path())?;
        assert_eq!(run.seeds[0].kept.len(), 0);
        Ok(())
    }
}
