//! Approving one proposal onto the human's branch (spec §5.9, CE-24.1, CE-24.3), and deleting a
//! closed session whose entries are then all approved (§5.2, CE-23.4).

use std::path::Path;

use theos_content::Index;
use theos_vcs::commit::Trailer;
use theos_vcs::commit_tree::{
    checkout_paths, commit_tree, committer, remove_paths, update_ref, with_trailers, write_tree,
};
use theos_vcs::range::RangeCommit;
use theos_vcs::status::Change;
use theos_vcs::{CommitId, Git, GitError, repo};

use super::entries::{EntryState, ReviewPayload};
use super::error::ReviewError;
use super::errors_view::errors_view;
use super::merged::{Outcome, Prepared, prepare, touched};
use super::query::{find, list};
use super::temp_index::TempIndex;
use crate::lock::{COMMAND_WAIT, acquire};
use crate::session::{Registry, remove};
use crate::staged::StagedCheck;
use crate::workspace::Workspace;

/// An approved entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approved {
    /// The approval commit, now the human's `HEAD`.
    pub commit: CommitId,
    /// The entry.
    pub entry: String,
    /// The check of the merged result; it holds no error, its warnings are the human's to read.
    pub check: StagedCheck,
}

/// Approves the pending entry `entry` onto the human's branch (spec §5.9): under the repo lock,
/// waits on uncommitted edits to the records it touches, applies its change three-way in a
/// temporary index, checks the merged result, commits it with an `Approved-by:` trailer as a
/// child of `HEAD`, and brings the touched paths of the human's tree in line. Nothing is written
/// unless the approval lands. When the entry was the last pending one of a closed session without
/// rejected entries, the session's branch and registry file are deleted.
///
/// # Errors
///
/// [`ReviewError::UnknownEntry`], [`ReviewError::NotPending`], [`ReviewError::NoBranch`],
/// [`ReviewError::Waiting`], [`ReviewError::Conflict`], [`ReviewError::AlreadyApplied`],
/// [`ReviewError::Errors`], [`ReviewError::HeadMoved`], [`ReviewError::Landed`] when the commit
/// landed but the human's tree could not be brought in line, and the errors of git, the lock and the
/// index.
pub fn approve(workspace: &mut Workspace, git: &Git, entry: &str) -> Result<Approved, ReviewError> {
    approve_with(workspace, git, entry, &|| {})
}

/// [`approve`], running `before_update` after the approval commit is made and before the human's
/// `HEAD` is moved to it. It lets a caller observe the window in which another process may move
/// `HEAD` (spec §8): such a move makes the approval fail with [`ReviewError::HeadMoved`].
///
/// # Errors
///
/// As [`approve`].
pub fn approve_with(
    workspace: &mut Workspace,
    git: &Git,
    entry: &str,
    before_update: &dyn Fn(),
) -> Result<Approved, ReviewError> {
    let root = workspace.project().root().to_path_buf();
    let held = acquire(&root, &format!("approve {entry}"), COMMAND_WAIT)?;
    let found = find(workspace, git, entry)?;
    if found.state != EntryState::Pending {
        return Err(ReviewError::NotPending {
            entry: entry.to_owned(),
            state: found.state.word().to_owned(),
        });
    }
    workspace.write(Index::sync)?;
    let name = format!("approve-{entry}");
    let index = TempIndex::new(&root, &name)?;
    let (prepared, outcome) = prepare(workspace, git, &found, &index)?;
    let check = match outcome {
        Outcome::Checked(check) => check,
        Outcome::Waiting(records) => return Err(ReviewError::Waiting { records }),
        Outcome::Conflict(records) => return Err(ReviewError::Conflict { records }),
        Outcome::AlreadyApplied => return Err(ReviewError::AlreadyApplied),
    };
    if check.blocks() {
        let view = errors_view(workspace, git, &prepared, &name, check)?;
        return Err(ReviewError::Errors(Box::new(view)));
    }
    let commit = commit(git, &prepared, &index, entry, before_update)?;
    let in_line = bring_in_line(git, &prepared.top, &commit, &prepared.commit);
    if let Err(error) = workspace.write(Index::sync) {
        tracing::warn!(%error, "the index could not sync after the approval");
    }
    if let Err(source) = in_line {
        return Err(ReviewError::Landed {
            commit: commit.0,
            paths: touched(&prepared.commit)
                .iter()
                .map(|path| String::from_utf8_lossy(path).into_owned())
                .collect(),
            source,
        });
    }
    drop(index);
    drop(held);
    remove_if_done(workspace, git, &found.session);
    Ok(Approved {
        commit,
        entry: entry.to_owned(),
        check,
    })
}

/// Step 6: the approval commit of the temporary index on `HEAD`, with the entry's message and an
/// `Approved-by:` trailer; `HEAD` moves to it only from the commit read at step 2.
fn commit(
    git: &Git,
    prepared: &Prepared,
    index: &TempIndex,
    entry: &str,
    before_update: &dyn Fn(),
) -> Result<CommitId, ReviewError> {
    let top = &prepared.top;
    let tree = write_tree(git, top, index.path())?;
    let me = committer(git, top)?;
    let approved_by = Trailer {
        key: "Approved-by".to_owned(),
        value: format!("{} <{}>", me.name, me.email),
    };
    let message = with_trailers(git, top, &prepared.commit.message, &[approved_by])?;
    let new = commit_tree(git, top, &tree, &prepared.head, &message)?;
    before_update();
    let reason = format!("theos review approve {entry}");
    if let Err(error) = update_ref(git, top, "HEAD", &new, &prepared.head, &reason) {
        return Err(match repo::head(git, top)? {
            Some(now) if now != prepared.head => ReviewError::HeadMoved,
            _ => error.into(),
        });
    }
    Ok(new)
}

/// Step 7: the paths `commit` touched, and nothing else, brought to their state in `new`:
/// deleted paths (and the old paths of renames) removed first, then the others checked out, so
/// a rename that only changes case keeps its new file.
fn bring_in_line(
    git: &Git,
    top: &Path,
    new: &CommitId,
    commit: &RangeCommit,
) -> Result<(), GitError> {
    let mut gone: Vec<&[u8]> = Vec::new();
    let mut present: Vec<&[u8]> = Vec::new();
    for file in &commit.files {
        if file.change == Change::Deleted {
            gone.push(&file.path);
        } else {
            present.push(&file.path);
        }
        if file.change == Change::Renamed {
            gone.extend(file.from.as_deref());
        }
    }
    remove_paths(git, top, &gone)?;
    checkout_paths(git, top, new, &present)
}

/// Deletes the branch and registry file of `session` when it is closed and every one of its
/// entries is approved (spec §5.2). A failure is logged: the approval itself has landed.
fn remove_if_done(workspace: &Workspace, git: &Git, session: &str) {
    if let Err(error) = remove_when_reviewed(workspace, git, session) {
        tracing::warn!(%error, %session, "cannot remove the reviewed session");
    }
}

fn remove_when_reviewed(
    workspace: &Workspace,
    git: &Git,
    session: &str,
) -> Result<(), ReviewError> {
    let root = workspace.project().root();
    if Registry::at(root).read(session)?.closed_at.is_none() {
        return Ok(());
    }
    let states: Vec<EntryState> = list(workspace, git)?
        .into_iter()
        .filter_map(|ReviewPayload::Content(entry)| {
            (entry.session == session).then_some(entry.state)
        })
        .collect();
    if !states.is_empty() && states.iter().all(|state| *state == EntryState::Approved) {
        remove(root, git, session, true)?;
    }
    Ok(())
}
