//! Removing a seed folder or a run folder that files may still be held in for a moment: on
//! Windows the descendants of a stopped process tree end asynchronously and scanners open new
//! files, so transient errors are retried for a bounded time (`retry`) before the folder is
//! given up with a warning.

use std::io;
use std::path::Path;
use std::time::Duration;

pub(super) use super::retry::RETRY_FOR;
use super::retry::retrying;

/// Removes `dir` and everything in it, retrying transient errors for `retry_for`. A missing
/// folder is removed already.
///
/// # Errors
/// The last error when the folder could not be removed in time, or a lasting error at once.
pub(super) fn remove_dir(dir: &Path, retry_for: Duration) -> io::Result<()> {
    retrying(retry_for, || match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    })
}

/// [`remove_dir`] with [`RETRY_FOR`], logging a warning when the folder stays.
pub(super) fn discard_dir(dir: &Path) {
    if let Err(error) = remove_dir(dir, RETRY_FOR) {
        tracing::warn!(dir = %dir.display(), %error, "cannot remove a discarded folder");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;

    #[test]
    fn a_folder_and_its_files_are_removed_and_a_missing_one_is_fine() -> TestResult {
        let dir = tempfile::tempdir()?;
        let seed = dir.path().join("s1");
        std::fs::create_dir_all(seed.join("deep"))?;
        std::fs::write(seed.join("deep/a.png"), "x")?;
        remove_dir(&seed, RETRY_FOR)?;
        assert!(!seed.exists());
        remove_dir(&seed, RETRY_FOR)?;
        assert!(dir.path().exists());
        Ok(())
    }

    // AC: CE-29.3
    /// A file held without sharing (as a stopped tree's last descendant holds it) is waited for.
    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_is_waited_for() -> TestResult {
        use std::os::windows::fs::OpenOptionsExt;
        use std::time::Instant;

        let dir = tempfile::tempdir()?;
        let seed = dir.path().join("s1");
        std::fs::create_dir(&seed)?;
        let held = std::fs::File::options()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(seed.join("partial.png"))?;
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        let started = Instant::now();
        remove_dir(&seed, RETRY_FOR)?;
        assert!(!seed.exists());
        assert!(started.elapsed() >= Duration::from_millis(300));
        releaser.join().map_err(|_| "releaser panicked")?;
        Ok(())
    }
}
