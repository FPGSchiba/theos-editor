//! `theos session`: the agent sessions of a project (spec §5.12).

use std::io::Write;
use std::path::Path;

use anyhow::Context;
use clap::Subcommand;
use theos_studio::review::{self, EntryState};
use theos_studio::session::{self, Closed};
use theos_studio::views::session::{SessionActionView, SessionListView, session_list};
use theos_vcs::Git;

use crate::review::contents;
use crate::{Exit, output};

/// What `theos session` does.
#[derive(Subcommand)]
pub(crate) enum Action {
    /// List the sessions.
    List,
    /// Make the session's propose calls fail with "paused".
    Pause {
        /// The session id, such as `s-0004`.
        session: String,
    },
    /// Let a paused session propose again.
    Resume {
        /// The session id.
        session: String,
    },
    /// Close the session; a running one closes at its next call.
    Close {
        /// The session id.
        session: String,
        /// Also delete the branch and the registry file, when every entry is reviewed.
        #[arg(long)]
        remove: bool,
    },
}

/// Runs `action` on the project and prints its result.
///
/// # Errors
///
/// Fails when there is no project, or the studio refuses; `out` cannot be written.
pub(crate) fn run(
    action: Action,
    project: Option<&Path>,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> anyhow::Result<Exit> {
    let root = output::project_root(project)?;
    let git = Git::find()?;
    match action {
        Action::List => list(project, &git, json, out, err)?,
        Action::Pause { session } => {
            session::pause(&root, &session, true)?;
            done(out, json, &session, "paused")?;
        }
        Action::Resume { session } => {
            session::pause(&root, &session, false)?;
            done(out, json, &session, "resumed")?;
        }
        Action::Close {
            session,
            remove: false,
        } => {
            let action = match session::close_from_outside(&root, &git, &session)? {
                Closed::Now => "closed",
                Closed::WhenIdle => "closing",
            };
            done(out, json, &session, action)?;
        }
        Action::Close {
            session,
            remove: true,
        } => {
            let workspace = output::workspace(project)?;
            let payloads = review::list(&workspace, &git)?;
            let pending: Vec<String> = contents(&payloads)
                .filter(|entry| entry.session == session && entry.state == EntryState::Pending)
                .map(|entry| entry.id.clone())
                .collect();
            session::remove(&root, &git, &session, &pending)?;
            done(out, json, &session, "removed")?;
        }
    }
    Ok(Exit::Ok)
}

fn list(
    project: Option<&Path>,
    git: &Git,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> anyhow::Result<()> {
    let workspace = output::workspace(project)?;
    let payloads = review::list(&workspace, git)?;
    let view = session_list(workspace.project().root(), &payloads)?;
    output::in_memory_note(err, workspace.is_in_memory()).context("cannot write the output")?;
    if json {
        return output::json(out, &view);
    }
    write!(out, "{}", columns(&view)).context("cannot write the output")
}

/// One line per session: id, status, pending entries, branch and brief.
fn columns(view: &SessionListView) -> String {
    let rows: Vec<Vec<String>> = view
        .sessions
        .iter()
        .map(|session| {
            let status = if session.closed_at.is_some() {
                "closed"
            } else if session.paused {
                "paused"
            } else if session.alive {
                "open"
            } else {
                "dead"
            };
            vec![
                session.id.clone(),
                status.to_owned(),
                format!("{} pending", session.pending),
                session.branch.clone(),
                session.brief.clone(),
            ]
        })
        .collect();
    output::columns(&rows)
}

fn done(out: &mut impl Write, json: bool, session: &str, action: &str) -> anyhow::Result<()> {
    if json {
        return output::json(
            out,
            &SessionActionView {
                id: session.to_owned(),
                action: action.to_owned(),
            },
        );
    }
    writeln!(out, "{action} {session}").context("cannot write the output")
}

#[cfg(test)]
mod tests {
    use theos_studio::views::session::SessionView;

    use super::*;

    fn view(id: &str, closed: bool, paused: bool, alive: bool) -> SessionView {
        SessionView {
            id: id.to_owned(),
            branch: format!("agent/{id}"),
            client: "synthetic-client 1.0".to_owned(),
            brief: "Synthetic brief".to_owned(),
            scope: Vec::new(),
            opened_at: "2026-01-01T00:00:00Z".to_owned(),
            closed_at: closed.then(|| "2026-01-02T00:00:00Z".to_owned()),
            alive,
            paused,
            closing: false,
            pending: 2,
            rejected: 0,
        }
    }

    #[test]
    fn columns_name_every_status() {
        let list = SessionListView {
            sessions: vec![
                view("s-0001", true, true, true),
                view("s-0002", false, true, true),
                view("s-0003", false, false, true),
                view("s-0004", false, false, false),
            ],
        };

        let text = columns(&list);
        let words: Vec<&str> = text
            .lines()
            .map(|line| line.split_whitespace().nth(1).unwrap_or_default())
            .collect();

        assert_eq!(words, ["closed", "paused", "open", "dead"], "{text}");
        assert!(text.contains("2 pending"), "{text}");
    }
}
