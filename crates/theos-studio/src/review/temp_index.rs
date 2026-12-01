//! A temporary git index file under `.theos/cache/`, removed on every path out (spec §5.9,
//! step 4). It never replaces the human's index: git reads it only through `GIT_INDEX_FILE`.

use std::path::{Path, PathBuf};

use theos_vcs::{Git, GitError};

use super::error::ReviewError;
use crate::StudioError;

/// A temporary index file, deleted when this is dropped.
pub(super) struct TempIndex {
    path: PathBuf,
}

impl TempIndex {
    /// The file `<project_root>/.theos/cache/<name>.index`, as an absolute path. A file left
    /// there by an earlier run is removed first.
    ///
    /// # Errors
    ///
    /// [`StudioError::Io`] when the folder cannot be made or an old file cannot be removed.
    pub(super) fn new(project_root: &Path, name: &str) -> Result<TempIndex, ReviewError> {
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |source| ReviewError::Studio(StudioError::Io { path, source })
        };
        let dir = project_root.join(".theos").join("cache");
        let dir = std::path::absolute(&dir).map_err(io(&dir))?;
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        let path = dir.join(format!("{name}.index"));
        remove(&path).map_err(io(&path))?;
        Ok(TempIndex { path })
    }

    /// The absolute path of the file.
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// `git` with `GIT_INDEX_FILE` naming this file.
    ///
    /// # Errors
    ///
    /// [`GitError::Output`] when the path is not UTF-8.
    pub(super) fn git(&self, git: &Git) -> Result<Git, ReviewError> {
        let index = self.path.to_str().ok_or_else(|| GitError::Output {
            args: vec!["GIT_INDEX_FILE".to_owned()],
            message: "the temporary index path is not UTF-8".to_owned(),
        })?;
        Ok(git.clone().with_env(&[("GIT_INDEX_FILE", index)]))
    }
}

impl Drop for TempIndex {
    fn drop(&mut self) {
        if let Err(error) = remove(&self.path) {
            tracing::warn!(%error, path = %self.path.display(), "cannot remove a temporary index");
        }
    }
}

/// Removes `path`; a file that is not there is no error.
fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_goes_with_the_guard_and_an_old_one_is_replaced()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let stale = dir.path().join(".theos/cache/approve-s-0001.1.index");
        std::fs::create_dir_all(stale.parent().ok_or("no parent")?)?;
        std::fs::write(&stale, b"stale")?;

        let index = TempIndex::new(dir.path(), "approve-s-0001.1")?;
        assert!(index.path().is_absolute());
        assert!(!stale.exists());
        std::fs::write(index.path(), b"index")?;
        drop(index);

        assert!(!stale.exists());
        // Dropping a guard whose file was never written is fine too.
        drop(TempIndex::new(dir.path(), "show-s-0001.1")?);
        Ok(())
    }
}
