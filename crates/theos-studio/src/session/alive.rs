//! Session liveness: an OS file lock `.theos/sessions/<id>.lock`, held for the life of the
//! session's process. The OS frees it when the holder exits or is killed (spec P07 §5.2).

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

use super::error::SessionError;

/// The liveness lock of a session; dropping it (or the end of the process) frees it.
#[derive(Debug)]
pub struct Alive(File);

impl Drop for Alive {
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            tracing::warn!(%error, "cannot unlock a session lock");
        }
    }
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
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(SessionError::io(&path))?;
    match file.try_lock() {
        Ok(()) => Ok(Alive(file)),
        Err(TryLockError::WouldBlock) => Err(SessionError::Live { id: id.to_owned() }),
        Err(TryLockError::Error(source)) => Err(SessionError::Io { path, source }),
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
    let file = match File::options().read(true).write(true).open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(source) => return Err(SessionError::Io { path, source }),
    };
    match file.try_lock() {
        Ok(()) => {
            if let Err(error) = file.unlock() {
                tracing::warn!(%error, "cannot unlock a session lock");
            }
            Ok(false)
        }
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(source)) => Err(SessionError::Io { path, source }),
    }
}
