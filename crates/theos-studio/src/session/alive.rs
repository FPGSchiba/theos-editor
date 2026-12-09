//! Session liveness: an OS file lock `.theos/sessions/<id>.lock`, held for the life of the
//! session's process. The OS frees it when the holder exits or is killed (spec P07 §5.2).

use std::path::{Path, PathBuf};

use super::error::SessionError;
use crate::file_lock::{self, LockedFile};

/// The liveness lock of a session; dropping it (or the end of the process) frees it.
#[derive(Debug)]
pub struct Alive {
    /// Held for its `Drop`, which frees the lock.
    _lock: LockedFile,
}

/// The lock file of session `id`.
fn lock_path(project_root: &Path, id: &str) -> PathBuf {
    super::registry::folder(project_root).join(format!("{id}.lock"))
}

/// Takes the liveness lock of session `id` (folder and file created when missing).
///
/// # Errors
///
/// [`SessionError::Live`] when another holder has it; [`SessionError::Io`] when the file cannot
/// be used.
pub fn hold(project_root: &Path, id: &str) -> Result<Alive, SessionError> {
    let path = lock_path(project_root, id);
    super::registry::ensure_folder(project_root)?;
    match file_lock::try_hold(&path) {
        Ok(Some(locked)) => Ok(Alive { _lock: locked }),
        Ok(None) => Err(SessionError::Live { id: id.to_owned() }),
        Err(source) => Err(SessionError::Io { path, source }),
    }
}

/// Whether a process holds the liveness lock of session `id`: the lock cannot be taken. A
/// missing lock file is not alive. Never creates the file.
///
/// # Errors
///
/// [`SessionError::Io`] when the file cannot be opened or locked for another reason.
pub fn is_alive(project_root: &Path, id: &str) -> Result<bool, SessionError> {
    let path = lock_path(project_root, id);
    file_lock::is_held(&path).map_err(|source| SessionError::Io { path, source })
}
