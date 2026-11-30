//! The agent session of this process: at most one, opened lazily, closed when stdin closes
//! (P07 §5.2, "The process's side").

use std::path::Path;

use theos_studio::report;
use theos_studio::session::Session;
use theos_vcs::Git;

/// What the process holds of its session.
#[derive(Default)]
enum Slot {
    /// No session yet; the next propose call or `session_open` opens one.
    #[default]
    Idle,
    /// The open session.
    Open(Box<Session>),
    /// The human closed the session from outside; this process opens no other.
    Ended,
}

/// The session of this process, with the `git` it runs.
#[derive(Default)]
pub struct Agent {
    git: Option<Git>,
    slot: Slot,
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
            slot @ None => Ok(slot.insert(Git::find().map_err(|error| report(&error))?)),
        }
    }

    /// Whether the session is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        matches!(self.slot, Slot::Open(_))
    }

    /// The id of the open session.
    #[must_use]
    pub fn id(&self) -> Option<&str> {
        match &self.slot {
            Slot::Open(session) => Some(session.id()),
            _ => None,
        }
    }

    /// The session, opened for `client` with `brief` and `scope` when none is open yet, and the
    /// `git` it runs.
    ///
    /// # Errors
    /// [`ENDED`] when the human closed the session; the `report` of the error of git or of the
    /// open.
    pub fn session(
        &mut self,
        root: &Path,
        client: &str,
        brief: &str,
        scope: &[String],
    ) -> Result<(&mut Session, &Git), String> {
        self.git()?;
        let Some(git) = &self.git else {
            return Err("git is not available".to_owned());
        };
        match &mut self.slot {
            Slot::Ended => return Err(ENDED.to_owned()),
            Slot::Idle => {
                let session = Session::open(root, git, client, brief, scope)
                    .map_err(|error| report(&error))?;
                tracing::info!(session = session.id(), "session opened");
                self.slot = Slot::Open(Box::new(session));
            }
            Slot::Open(_) => {}
        }
        match &mut self.slot {
            Slot::Open(session) => Ok((&mut **session, git)),
            _ => Err(ENDED.to_owned()),
        }
    }

    /// The open session, without opening one.
    ///
    /// # Errors
    /// A text that says there is none, or that the human closed it.
    pub fn open_session(&mut self) -> Result<&mut Session, String> {
        match &mut self.slot {
            Slot::Open(session) => Ok(&mut **session),
            Slot::Idle => Err("no session is open; propose first or call session_open".to_owned()),
            Slot::Ended => Err(ENDED.to_owned()),
        }
    }

    /// Closes the session (the worktree goes, the branch stays). `by_human` records that the
    /// human asked, so that this process opens no other session.
    pub fn end(&mut self, by_human: bool) {
        let next = if by_human { Slot::Ended } else { Slot::Idle };
        let Slot::Open(session) = std::mem::replace(&mut self.slot, next) else {
            return;
        };
        let id = session.id().to_owned();
        let Some(git) = &self.git else { return };
        match (*session).close(git) {
            Ok(()) => tracing::info!(session = %id, "session closed"),
            Err(error) => tracing::warn!(session = %id, %error, "cannot close the session"),
        }
    }
}
