//! Listing and finding review entries (spec §5.8).

use std::collections::BTreeSet;
use std::path::Path;

use theos_vcs::range::{self, RangeCommit};
use theos_vcs::{Git, worktree};

use super::build::Reader;
use super::entries::{ContentEntry, EntryState, ReviewPayload};
use super::error::ReviewError;
use crate::session::{Registry, SessionError, SessionFile, cleanup_dead};
use crate::workspace::Workspace;

/// Every entry of every session in the registry, open and closed, newest first: the newest
/// session first, and within a session the newest commit first. Dead sessions are closed first.
/// A session whose branch is gone, or whose branch names an entry twice, is skipped with a
/// warning.
///
/// # Errors
///
/// The errors of git, the registry and the lock.
pub fn list(workspace: &Workspace, git: &Git) -> Result<Vec<ReviewPayload>, ReviewError> {
    let root = workspace.project().root();
    cleanup_dead(root, git)?;
    let reader = Reader::new(workspace, git)?;
    let mut files = Vec::new();
    for file in Registry::at(root).all()? {
        match file {
            Ok(file) => files.push(file),
            Err(error) => tracing::warn!(%error, "skipping an unreadable session file"),
        }
    }
    let branches = worktree::branches(git, &reader.top, "agent/")?;
    let mut payloads = Vec::new();
    for file in files.iter().rev() {
        if !branches.contains(&file.branch) {
            tracing::warn!(session = %file.id, branch = %file.branch, "the session's branch is gone; no entries");
            continue;
        }
        let log = session_log(git, &reader.top, file)?;
        let found = match by_entry(&file.id, &log) {
            Ok(found) => found,
            Err(error @ ReviewError::DuplicateEntry { .. }) => {
                tracing::warn!(session = %file.id, %error, "skipping a session with an ambiguous entry");
                continue;
            }
            Err(error) => return Err(error),
        };
        let approved = approved_entries(git, &reader.top, file)?;
        for (id, commit) in found {
            let state = state_of(file, &approved, &id);
            let entry = reader.entry(&file.id, &id, commit, state)?;
            payloads.push(ReviewPayload::Content(entry));
        }
    }
    Ok(payloads)
}

/// The entry `entry`.
///
/// # Errors
///
/// [`ReviewError::UnknownEntry`] when no session has it, [`ReviewError::DuplicateEntry`] when its
/// branch names it twice, and the errors of git and the registry.
pub fn find(workspace: &Workspace, git: &Git, entry: &str) -> Result<ContentEntry, ReviewError> {
    let unknown = || ReviewError::UnknownEntry {
        entry: entry.to_owned(),
    };
    let (session, _) = entry.rsplit_once('.').ok_or_else(unknown)?;
    let root = workspace.project().root();
    let file = match Registry::at(root).read(session) {
        Ok(file) => file,
        Err(SessionError::NotFound { .. }) => return Err(unknown()),
        Err(error) => return Err(error.into()),
    };
    let reader = Reader::new(workspace, git)?;
    let log = session_log(git, &reader.top, &file)?;
    let (id, commit) = by_entry(&file.id, &log)?
        .into_iter()
        .find(|(id, _)| id == entry)
        .ok_or_else(unknown)?;
    let approved = approved_entries(git, &reader.top, &file)?;
    reader.entry(&file.id, &id, commit, state_of(&file, &approved, &id))
}

/// Whether every entry of the session `file` is approved on the human's branch, or it has no
/// entry at all (spec §5.2): then its branch and registry file may go. A rejected or pending
/// entry, or a branch that names an entry twice, keeps them.
///
/// # Errors
///
/// [`ReviewError::DuplicateEntry`], and the errors of git.
pub(crate) fn all_approved(git: &Git, top: &Path, file: &SessionFile) -> Result<bool, ReviewError> {
    let log = session_log(git, top, file)?;
    let approved = approved_entries(git, top, file)?;
    Ok(by_entry(&file.id, &log)?
        .iter()
        .all(|(id, _)| approved.contains(id)))
}

/// The commits of the session's branch since its base, newest first.
fn session_log(git: &Git, top: &Path, file: &SessionFile) -> Result<Vec<RangeCommit>, ReviewError> {
    Ok(range::log(git, top, &file.base, &file.branch)?)
}

/// The entries the human's branch approved since the session's base: the `Proposal:` values of
/// its commits that also carry an `Approved-by:` trailer.
fn approved_entries(
    git: &Git,
    top: &Path,
    file: &SessionFile,
) -> Result<BTreeSet<String>, ReviewError> {
    let log = range::log(git, top, &file.base, "HEAD")?;
    Ok(log
        .iter()
        .filter(|commit| commit.trailers.iter().any(|t| t.key == "Approved-by"))
        .flat_map(|commit| commit.trailers.iter())
        .filter(|t| t.key == "Proposal")
        .map(|t| t.value.clone())
        .collect())
}

/// The entries of `session` in `log` and their commits, in log order: the commits with a
/// `Proposal:` value of the session (`<session>.<n>`), no `Approved-by:` trailer and no
/// `Session:` trailer naming another session. A fast-forward catch-up puts the human's
/// approval commits of other sessions on the branch; they are not entries of this one.
fn by_entry<'a>(
    session: &str,
    log: &'a [RangeCommit],
) -> Result<Vec<(String, &'a RangeCommit)>, ReviewError> {
    let mut found: Vec<(String, &RangeCommit)> = Vec::new();
    for commit in log
        .iter()
        .filter(|commit| is_session_commit(session, commit))
    {
        for trailer in commit.trailers.iter().filter(|t| t.key == "Proposal") {
            let ours = trailer
                .value
                .strip_prefix(session)
                .is_some_and(|rest| rest.starts_with('.'));
            if ours {
                found.push((trailer.value.clone(), commit));
            }
        }
    }
    for (id, _) in &found {
        let commits: Vec<String> = found
            .iter()
            .filter(|(other, _)| other == id)
            .map(|(_, commit)| commit.id.clone())
            .collect();
        if commits.len() > 1 {
            return Err(ReviewError::DuplicateEntry {
                entry: id.clone(),
                commits,
            });
        }
    }
    Ok(found)
}

/// Whether `commit` is a proposal commit of `session`: no `Approved-by:` trailer, and any
/// `Session:` trailer names `session`.
fn is_session_commit(session: &str, commit: &RangeCommit) -> bool {
    commit.trailers.iter().all(|t| match t.key.as_str() {
        "Approved-by" => false,
        "Session" => t.value == session,
        _ => true,
    })
}

/// Approved when the human's branch says so, else rejected when the registry does, else pending.
fn state_of(file: &SessionFile, approved: &BTreeSet<String>, entry: &str) -> EntryState {
    if approved.contains(entry) {
        return EntryState::Approved;
    }
    match file.rejected.get(entry) {
        Some(rejection) => EntryState::Rejected {
            note: rejection.note.clone(),
            by: rejection.by.clone(),
            at: rejection.at.clone(),
        },
        None => EntryState::Pending,
    }
}
