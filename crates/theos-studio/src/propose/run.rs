//! `propose` (spec §5.5): a list of P06 commands run in the session's worktree and committed as
//! one commit on `agent/<session>`, the review entry. Anything that stops it puts the worktree
//! back to its last commit; nothing is committed then.

use theos_content::Finding;
use theos_vcs::Git;

use super::apply::run_steps;
use super::catch_up::catch_up;
use super::commit::{check_snapshot, discard, stage_applied, trailer};
use super::error::ProposeError;
use super::guard::{Guard, touch_of};
use super::steps::{ProposalRequest, Step};
use super::{blocks, ledger};
use crate::command::{Applied, FileChange};
use crate::lock::{AGENT_WAIT, acquire};
use crate::review::{Significance, significance};
use crate::session::Session;
use crate::workspace::Workspace;

/// A committed proposal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposed {
    /// The review entry, `<session>.<n>`.
    pub entry: String,
    /// The commit on `agent/<session>`.
    pub commit: String,
    /// The findings of the records the proposal touched: the warnings it introduced and the
    /// standing ones.
    pub findings: Vec<Finding>,
    /// How much attention the entry needs.
    pub significance: Significance,
}

/// Runs `request` in the session on behalf of the MCP tool `tool` (it names the registry log
/// lines): re-reads the registry (a pause or a close from outside
/// shows), brings the session current under the repo lock, runs the steps on the agent route
/// and commits them as one commit with the trailers `Session`, `Proposal` and `Significance`.
/// Every call that gets past the summary is logged in the registry.
///
/// # Errors
///
/// [`ProposeError::Summary`] before anything runs; [`ProposeError::Paused`] and
/// [`ProposeError::Closed`] from the registry; the errors of bringing the session current
/// ([`ProposeError::DependsOnRejected`], [`ProposeError::Behind`]); of the scope and the locks;
/// of a step ([`ProposeError::Rejected`] with its blocking findings, CE-26.3); and
/// [`ProposeError::Blocked`] when the commit's snapshot holds an error. In each case the
/// worktree is back at its last commit.
pub fn propose(
    session: &mut Session,
    git: &Git,
    tool: &str,
    request: &ProposalRequest,
) -> Result<Proposed, ProposeError> {
    propose_built(session, git, tool, &request.summary, &|_| {
        Ok(request.steps.clone())
    })
}

/// How the steps of a proposal are made once the session is current: under the repo lock, after
/// the catch-up, so that they read the session's worktree as it now is.
pub(super) type BuildSteps<'a> = dyn Fn(&mut Session) -> Result<Vec<Step>, ProposeError> + 'a;

/// [`propose`] with the steps made by `build` after the session is brought current (a script is
/// written from the script's current text). A failure of `build` is a refusal like any other:
/// logged, and the worktree put back.
///
/// # Errors
///
/// As [`propose`], and the errors of `build`.
pub(super) fn propose_built(
    session: &mut Session,
    git: &Git,
    tool: &str,
    summary: &str,
    build: &BuildSteps<'_>,
) -> Result<Proposed, ProposeError> {
    if summary.trim().is_empty() {
        return Err(ProposeError::Summary);
    }
    let result = attempt(session, git, tool, summary, build);
    if result.is_err() {
        log_refusal(session, tool, &result);
    }
    result
}

/// The proposal's steps 1 to 8: the entry number is taken in the registry just before the
/// commit, and the commit is logged after it.
fn attempt(
    session: &mut Session,
    git: &Git,
    tool: &str,
    summary: &str,
    build: &BuildSteps<'_>,
) -> Result<Proposed, ProposeError> {
    ensure_active(session)?;
    let purpose = format!("propose {}", session.id());
    let root = session.project_root().to_path_buf();
    let steps = {
        let held = acquire(&root, &purpose, AGENT_WAIT)?;
        let current = catch_up(session, git, &held).and_then(|()| {
            let steps = build(session)?;
            blocks::ensure(session, git, &steps, &held)?;
            Ok(steps)
        });
        stop_on_error(session, git, current)?
    };
    let applied = run(session, &steps);
    let applied = stop_on_error(session, git, applied)?;

    // Staging and judging touch only the session's own worktree, index and cache: no repo lock.
    let prepared = prepare(session, git, &applied);
    let prepared = stop_on_error(session, git, prepared)?;
    let held = acquire(&root, &purpose, AGENT_WAIT);
    let held = stop_on_error(session, git, held.map_err(ProposeError::from))?;
    // The entry number is taken before the commit: a failure after this leaves a gap in the
    // numbers, never a number used twice.
    let taken = ledger::update(session, &held, |file| file.proposals += 1);
    stop_on_error(session, git, taken)?;
    let entry = format!("{}.{}", session.id(), session.file.proposals);
    let committed = commit(session, git, summary, &entry, prepared);
    let proposed = stop_on_error(session, git, committed)?;
    // The commit stands: a failure to log it does not turn it into a refusal.
    let line = ledger::log_line(tool, &Ok(proposed.clone()));
    if let Err(error) = ledger::update(session, &held, |file| file.log.push(line)) {
        tracing::warn!(%error, entry = %proposed.entry, "cannot log the committed proposal");
    }
    Ok(proposed)
}

/// Re-reads the registry, so a pause or a close from outside shows, and refuses a paused or
/// closing session.
///
/// # Errors
///
/// [`ProposeError::Paused`], [`ProposeError::Closed`], and the registry's error.
pub(super) fn ensure_active(session: &mut Session) -> Result<(), ProposeError> {
    session.refresh()?;
    if session.file.paused {
        return Err(ProposeError::Paused);
    }
    if session.file.closing {
        return Err(ProposeError::Closed);
    }
    Ok(())
}

/// Runs the steps under the guard of the session's scope and marks.
fn run(session: &mut Session, steps: &[Step]) -> Result<Vec<Applied>, ProposeError> {
    let scope = session.file.scope.clone();
    let (file, workspace) = session.file_and_workspace()?;
    let guard = Guard::new(&scope, workspace)?;
    run_steps(workspace, file, steps, &guard)
}

/// What the commit of a proposal carries, known before the commit is made.
struct Prepared {
    significance: Significance,
    findings: Vec<Finding>,
}

/// Everything that can fail before the commit: a proposal that changes nothing is refused,
/// the applied paths are staged and the snapshot judged, and the significance and findings are
/// read.
fn prepare(
    session: &mut Session,
    git: &Git,
    applied: &[Applied],
) -> Result<Prepared, ProposeError> {
    let workspace = session.workspace()?;
    if !applied
        .iter()
        .any(|step| step.changes.iter().any(FileChange::is_real))
    {
        return Err(ProposeError::Empty);
    }
    stage_applied(workspace, git, applied)?;
    check_snapshot(workspace, git)?;
    let touches: Vec<_> = applied
        .iter()
        .flat_map(|step| step.changes.iter().map(touch_of))
        .collect();
    let renamed = applied.iter().any(|step| !step.moved.is_empty());
    Ok(Prepared {
        significance: significance(workspace.registry(), &touches, renamed),
        findings: findings_of(workspace, applied)?,
    })
}

/// Commits the staged, judged snapshot as the entry `entry`. Hooks run.
fn commit(
    session: &mut Session,
    git: &Git,
    summary: &str,
    entry: &str,
    prepared: Prepared,
) -> Result<Proposed, ProposeError> {
    let id = session.id().to_owned();
    let root = session.workspace()?.project().root().to_path_buf();
    let trailers = [
        trailer("Session", &id),
        trailer("Proposal", entry),
        trailer("Significance", prepared.significance.word()),
    ];
    let commit = theos_vcs::commit::commit(git, &root, summary, &trailers)?;
    Ok(Proposed {
        entry: entry.to_owned(),
        commit: commit.0,
        findings: prepared.findings,
        significance: prepared.significance,
    })
}

/// The findings of every path the steps left in place, each once, in step order.
fn findings_of(workspace: &Workspace, applied: &[Applied]) -> Result<Vec<Finding>, ProposeError> {
    let mut findings: Vec<Finding> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for change in applied.iter().flat_map(|step| step.changes.iter()) {
        if change.after.is_none() || seen.contains(&change.path.as_str()) {
            continue;
        }
        seen.push(&change.path);
        findings.extend(workspace.index().findings_for(&change.path)?);
    }
    Ok(findings)
}

/// Passes `result`; on an error first puts the worktree back to its last commit.
fn stop_on_error<T>(
    session: &mut Session,
    git: &Git,
    result: Result<T, ProposeError>,
) -> Result<T, ProposeError> {
    if result.is_err() {
        match session.workspace() {
            Ok(workspace) => discard(workspace, git),
            Err(error) => tracing::warn!(%error, "cannot open the session workspace to reset it"),
        }
    }
    result
}

/// Logs a refused call in the registry, with the numbers handed out; a failure to log is
/// logged, the refusal stays the answer.
fn log_refusal(session: &mut Session, tool: &str, result: &Result<Proposed, ProposeError>) {
    let line = ledger::log_line(tool, result);
    let root = session.project_root().to_path_buf();
    let logged = acquire(&root, &format!("propose {}", session.id()), AGENT_WAIT)
        .map_err(ProposeError::from)
        .and_then(|held| ledger::update(session, &held, |file| file.log.push(line)));
    if let Err(error) = logged {
        tracing::warn!(%error, "cannot log the refused proposal");
    }
}
