//! Rejection (spec §5.11, CE-24.4).

use theos_vcs::Git;
use theos_vcs::commit_tree::committer;

use super::entries::EntryState;
use super::error::ReviewError;
use super::query::find;
use crate::lock::{COMMAND_WAIT, acquire};
use crate::session::{Registry, Rejection, now_rfc3339};
use crate::top::repo_top;
use crate::workspace::Workspace;

/// Rejects the pending entry `entry` with `note`: under the repo lock, records `{ note, by, at }`
/// in the session's registry file. `by` is git's committer name. The branch and its commits stay.
///
/// # Errors
///
/// [`ReviewError::UnknownEntry`], [`ReviewError::NotPending`] with the entry's state, and the
/// errors of git, the lock and the registry.
pub fn reject(
    workspace: &Workspace,
    git: &Git,
    entry: &str,
    note: &str,
) -> Result<(), ReviewError> {
    let root = workspace.project().root();
    let by = committer(git, &repo_top(git, root)?)?.name;
    let _held = acquire(root, "reject review entry", COMMAND_WAIT)?;
    let found = find(workspace, git, entry)?;
    if found.state != EntryState::Pending {
        return Err(ReviewError::NotPending {
            entry: entry.to_owned(),
            state: found.state.word().to_owned(),
        });
    }
    let registry = Registry::at(root);
    let mut file = registry.read(&found.session)?;
    file.rejected.insert(
        entry.to_owned(),
        Rejection {
            note: note.to_owned(),
            by,
            at: now_rfc3339(),
            reverted: false,
        },
    );
    registry.write(&file)?;
    Ok(())
}
