//! Retrying file operations that fail for a moment: on Windows a file still held by another
//! handle (a stopped tree's last descendant, a scanner, a reader racing the writer's rename of
//! `run.json`) refuses with a sharing violation or an access denial, so such errors are retried
//! for a bounded time (ledger ruling R4 M-1).

use std::io;
use std::time::{Duration, Instant};

/// How long transient errors are retried.
pub(super) const RETRY_FOR: Duration = Duration::from_secs(2);

/// The pause between two tries.
const PAUSE: Duration = Duration::from_millis(50);

/// Calls `act` until it succeeds, fails with a lasting error, or `retry_for` has passed while it
/// failed with transient errors (a file still held by another handle).
///
/// # Errors
/// The last error of `act`.
pub(super) fn retrying<T>(
    retry_for: Duration,
    mut act: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let until = Instant::now() + retry_for;
    loop {
        match act() {
            Err(error) if is_transient(&error) && Instant::now() < until => {
                std::thread::sleep(PAUSE);
            }
            other => return other,
        }
    }
}

/// A file still held by another handle: a sharing violation (os error 32), a lock violation
/// (33), an access denial (a file pending deletion) or a folder not yet empty.
fn is_transient(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::DirectoryNotEmpty
    ) || (cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transient_error_is_retried_and_a_lasting_one_is_not() {
        let mut tries = 0;
        let read = retrying(RETRY_FOR, || {
            tries += 1;
            if tries < 3 {
                Err(io::Error::from(io::ErrorKind::PermissionDenied))
            } else {
                Ok(tries)
            }
        });
        assert_eq!(read.ok(), Some(3));

        let mut tries = 0;
        let read: io::Result<()> = retrying(RETRY_FOR, || {
            tries += 1;
            Err(io::Error::from(io::ErrorKind::NotFound))
        });
        assert!(read.is_err());
        assert_eq!(tries, 1);
    }
}
