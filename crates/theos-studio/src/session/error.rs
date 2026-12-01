//! The errors of agent sessions.

use std::path::PathBuf;

use theos_vcs::GitError;

use crate::lock::LockError;

/// A failure of the session registry, of session liveness, or of a session.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// A registry file cannot be read as a session or high-water file.
    #[error("cannot read the session registry file {}: {message}", path.display())]
    Registry {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// A file or folder of the registry or of a lock could not be used.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// The human's `HEAD` is not a commit on a branch (unborn or detached).
    #[error("HEAD is not a commit on a branch; a session needs one to start from")]
    NoBranch,
    /// No session has this id.
    #[error("no session {id}")]
    NotFound {
        /// The id asked for.
        id: String,
    },
    /// The session is held by a running process.
    #[error("session {id} is still running")]
    Live {
        /// The session id.
        id: String,
    },
    /// Entries of the session are pending or rejected.
    #[error("session {id} has entries that are not approved: {}", entries.join(", "))]
    Pending {
        /// The session id.
        id: String,
        /// The entries.
        entries: Vec<String>,
    },
    /// The entries of the session could not be read from git.
    #[error("cannot read the entries of session {id}: {message}")]
    Entries {
        /// The session id.
        id: String,
        /// Why.
        message: String,
    },
    /// The workspace index failed.
    #[error(transparent)]
    Index(#[from] theos_content::IndexError),
    /// The workspace of the session's worktree cannot be opened.
    #[error(transparent)]
    Workspace(Box<crate::error::StudioError>),
    /// Running git failed.
    #[error(transparent)]
    Git(#[from] GitError),
    /// The repo lock could not be taken.
    #[error(transparent)]
    Lock(#[from] LockError),
}

impl From<crate::error::StudioError> for SessionError {
    fn from(error: crate::error::StudioError) -> Self {
        SessionError::Workspace(Box::new(error))
    }
}

impl SessionError {
    /// An [`SessionError::Io`] for `path`, as a closure for `map_err`.
    pub(crate) fn io(path: &std::path::Path) -> impl FnOnce(std::io::Error) -> SessionError {
        let path = path.to_path_buf();
        move |source| SessionError::Io { path, source }
    }
}
