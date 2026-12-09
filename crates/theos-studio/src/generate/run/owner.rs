//! The owner lock of a run: `<run>/owner.lock`, held by the owning process for the run's life
//! (P09 §5.7), built like P07's session liveness on [`crate::file_lock`].

use std::path::{Path, PathBuf};

use crate::file_lock::{self, LockedFile};
use crate::generate::GenError;

/// The held owner lock of a run.
#[derive(Debug)]
pub(super) struct OwnerLock {
    /// Held for its `Drop`, which frees the lock.
    _lock: LockedFile,
}

fn path(dir: &Path) -> PathBuf {
    dir.join("owner.lock")
}

/// Takes the owner lock of the run in `dir`.
///
/// # Errors
/// [`GenError::Refused`] when another process owns the run; [`GenError::Io`] otherwise.
pub(super) fn hold(dir: &Path) -> Result<OwnerLock, GenError> {
    let path = path(dir);
    match file_lock::try_hold(&path) {
        Ok(Some(lock)) => Ok(OwnerLock { _lock: lock }),
        Ok(None) => Err(GenError::Refused(format!(
            "another process owns the run in {}",
            dir.display()
        ))),
        Err(source) => Err(GenError::Io { path, source }),
    }
}

/// Whether a process owns the run in `dir`.
///
/// # Errors
/// [`GenError::Io`] when the lock file cannot be used.
pub(super) fn is_owned(dir: &Path) -> Result<bool, GenError> {
    let path = path(dir);
    file_lock::is_held(&path).map_err(|source| GenError::Io { path, source })
}
