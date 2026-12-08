//! An exclusive OS lock on a file, held for the life of a process: the liveness pattern of P07
//! (`std::fs::File::try_lock`), shared by session liveness and the owner lock of a generator
//! run. The OS frees the lock when the holder exits or is killed.

use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;

/// A held lock; dropping it (or the end of the process) frees it.
#[derive(Debug)]
pub(crate) struct LockedFile(File);

impl Drop for LockedFile {
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            tracing::warn!(%error, "cannot unlock a lock file");
        }
    }
}

/// Takes the lock on `path`, creating the file when missing (its folder must exist). `Ok(None)`
/// when another holder has it.
///
/// # Errors
/// The file cannot be opened or locked for another reason.
pub(crate) fn try_hold(path: &Path) -> io::Result<Option<LockedFile>> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(LockedFile(file))),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(source)) => Err(source),
    }
}

/// Whether a process holds the lock on `path`: it cannot be taken. A missing file is not held.
/// Never creates the file.
///
/// # Errors
/// The file cannot be opened or locked for another reason.
pub(crate) fn is_held(path: &Path) -> io::Result<bool> {
    let file = match File::options().read(true).write(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    match file.try_lock() {
        Ok(()) => {
            drop(LockedFile(file));
            Ok(false)
        }
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(source)) => Err(source),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;

    #[test]
    fn a_held_lock_is_seen_and_freed_on_drop() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("x.lock");
        assert!(!is_held(&path)?);
        assert!(!path.exists());
        let held = try_hold(&path)?.ok_or("not taken")?;
        assert!(is_held(&path)?);
        assert!(try_hold(&path)?.is_none());
        drop(held);
        assert!(!is_held(&path)?);
        Ok(())
    }
}
