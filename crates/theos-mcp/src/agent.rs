//! The agent session of this process: at most one, opened lazily, closed when stdin closes
//! (P07 §5.2, "The process's side").

use std::path::Path;

use theos_studio::report;
use theos_studio::session::{Session, SessionError};
use theos_vcs::Git;

/// The session of this process, with the `git` it runs.
#[derive(Default)]
pub struct Agent {
    git: Option<Git>,
    session: Option<Box<Session>>,
    /// The human closed the session from outside; this process opens no other.
    ended: bool,
}

/// The text of every call that finds the human closed the session.
pub const ENDED: &str =
    "closed: the human closed this session; no further proposals are accepted from this process";

impl Agent {
    /// The `git` command line, found on first use.
    ///
    /// # Errors
    /// The `report` of the error that stopped the search.
    pub fn git(&mut self) -> Result<&Git, String> {
        match &mut self.git {
            Some(git) => Ok(git),
            slot @ None => Ok(slot.insert(Git::find().map_err(|error| failed(&error))?)),
        }
    }

    /// Whether the session is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// The id of the open session.
    #[must_use]
    pub fn id(&self) -> Option<&str> {
        self.session.as_ref().map(|session| session.id())
    }

    /// The session, opened for `client` with `brief` and `scope` when none is open yet, and the
    /// `git` it runs.
    ///
    /// # Errors
    /// [`ENDED`] when the human closed the session; `failed: ` (`invalid: ` without a branch to
    /// start from) and the `report` of the error of git or of the open.
    pub fn session(
        &mut self,
        root: &Path,
        client: &str,
        brief: &str,
        scope: &[String],
    ) -> Result<(&mut Session, &Git), String> {
        if self.ended {
            return Err(ENDED.to_owned());
        }
        let git = match &mut self.git {
            Some(git) => git,
            slot @ None => slot.insert(Git::find().map_err(|error| failed(&error))?),
        };
        let session = match &mut self.session {
            Some(session) => session,
            slot @ None => {
                let opened =
                    Session::open(root, git, client, brief, scope).map_err(
                        |error| match error {
                            SessionError::NoBranch => format!("invalid: {}", report(&error)),
                            _ => failed(&error),
                        },
                    )?;
                tracing::info!(session = opened.id(), "session opened");
                slot.insert(Box::new(opened))
            }
        };
        Ok((&mut **session, git))
    }

    /// The open session, without opening one.
    ///
    /// # Errors
    /// A text that says there is none, or that the human closed it.
    pub fn open_session(&mut self) -> Result<&mut Session, String> {
        match &mut self.session {
            Some(session) => Ok(&mut **session),
            None if self.ended => Err(ENDED.to_owned()),
            None => Err("no session is open; propose first or call session_open".to_owned()),
        }
    }

    /// Closes the session (the worktree goes, the branch stays). `by_human` records that the
    /// human asked, so that this process opens no other session.
    pub fn end(&mut self, by_human: bool) {
        self.ended |= by_human;
        // A session is only ever opened with a `git`, so both are there or neither is.
        let (Some(session), Some(git)) = (self.session.take(), &self.git) else {
            return;
        };
        let id = session.id().to_owned();
        match (*session).close(git) {
            Ok(()) => tracing::info!(session = %id, "session closed"),
            Err(error) => tracing::warn!(session = %id, %error, "cannot close the session"),
        }
    }
}

/// An error result for something that went wrong, not for the agent's input.
fn failed(error: &dyn std::error::Error) -> String {
    format!("failed: {}", report(error))
}
