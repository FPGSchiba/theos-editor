//! The JSON view of the agent sessions (P07 §5.12): `theos session list --json`.

use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;

use crate::review::{EntryState, ReviewPayload};
use crate::session::{Registry, SessionError, SessionFile, is_alive};

/// The sessions of a project, oldest first.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SessionListView {
    /// One element per readable registry file.
    pub sessions: Vec<SessionView>,
}

/// One session.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SessionView {
    /// The session id, `s-0004`.
    pub id: String,
    /// The session's branch.
    pub branch: String,
    /// The MCP client's name and version.
    pub client: String,
    /// What the session is for; may be empty.
    pub brief: String,
    /// The folders a proposal may touch; empty for any.
    pub scope: Vec<String>,
    /// When it opened, as RFC 3339 UTC.
    pub opened_at: String,
    /// When it closed; `null` while open.
    pub closed_at: Option<String>,
    /// Whether a running process holds it.
    pub alive: bool,
    /// Whether propose calls fail with "paused".
    pub paused: bool,
    /// Whether the human asked its process to close it.
    pub closing: bool,
    /// How many of its entries are pending.
    pub pending: usize,
    /// How many of its entries are rejected.
    pub rejected: usize,
}

impl SessionView {
    /// The view of `file`, counting its entries among `entries`.
    #[must_use]
    pub fn new(file: &SessionFile, alive: bool, entries: &[ReviewPayload]) -> SessionView {
        let states: Vec<&EntryState> = entries
            .iter()
            .map(|payload| match payload {
                ReviewPayload::Content(entry) => entry,
            })
            .filter(|entry| entry.session == file.id)
            .map(|entry| &entry.state)
            .collect();
        let pending = states
            .iter()
            .filter(|s| ***s == EntryState::Pending)
            .count();
        let rejected = states
            .iter()
            .filter(|s| matches!(***s, EntryState::Rejected { .. }))
            .count();
        SessionView {
            id: file.id.clone(),
            branch: file.branch.clone(),
            client: file.client.clone(),
            brief: file.brief.clone(),
            scope: file.scope.clone(),
            opened_at: file.opened_at.clone(),
            closed_at: file.closed_at.clone(),
            alive,
            paused: file.paused,
            closing: file.closing,
            pending,
            rejected,
        }
    }
}

/// The view of every readable session of the project at `project_root`; `entries` are the
/// review list the counts come from. Callers close dead sessions first (`review::list` does).
///
/// # Errors
///
/// The errors of the registry and of the liveness check.
pub fn session_list(
    project_root: &Path,
    entries: &[ReviewPayload],
) -> Result<SessionListView, SessionError> {
    let mut sessions = Vec::new();
    for file in Registry::at(project_root).all()? {
        match file {
            Ok(file) => {
                let alive = file.closed_at.is_none() && is_alive(project_root, &file.id)?;
                sessions.push(SessionView::new(&file, alive, entries));
            }
            Err(error) => tracing::warn!(%error, "skipping an unreadable session file"),
        }
    }
    Ok(SessionListView { sessions })
}

/// What a session command did to one session (`theos session pause | resume | close --json`).
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SessionActionView {
    /// The session id.
    pub id: String,
    /// `paused`, `resumed`, `closed`, `closing` (a running process closes it at its next call)
    /// or `removed`.
    pub action: String,
}
