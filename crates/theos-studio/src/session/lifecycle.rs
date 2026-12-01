//! The life of an agent session (P07 §5.2): open, close, dead sessions and orphan worktrees,
//! pause, close from outside, remove.

use std::path::{Path, PathBuf};

use theos_vcs::{CommitId, Git, repo, worktree};

use super::alive::{Alive, hold, is_alive};
use super::error::SessionError;
use super::ids;
use super::registry::{Registry, SESSION_MARK, SessionFile};
use super::time;
use std::time::Duration;

use crate::lock::{AGENT_WAIT, COMMAND_WAIT, LockGuard, acquire};
use crate::workspace::Workspace;

/// The branch namespace of the sessions.
const BRANCH_PREFIX: &str = "agent/";

/// Where a session's worktree lives, relative to the project root.
const WORKTREES: &str = ".theos/cache/worktrees";

/// What `close_from_outside` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The session was dead; it is closed.
    Now,
    /// The session is running; it will close itself at its next call.
    WhenIdle,
}

/// An open session: its registry file, its liveness lock and, once needed, a workspace on its
/// worktree.
pub struct Session {
    /// The registry file as last read.
    pub file: SessionFile,
    project_root: PathBuf,
    /// Where the project lies in its repository (`content`, or empty at the top): the session's
    /// project root is this folder of the worktree, which checks out the whole repository.
    place: String,
    alive: Alive,
    workspace: Option<Workspace>,
}

impl Session {
    /// Opens a session: closes dead ones, picks the next id, holds its liveness lock, adds the
    /// worktree on `agent/<id>`, reserves the id blocks and writes the registry file.
    ///
    /// # Errors
    ///
    /// [`SessionError::NoBranch`] when `HEAD` is unborn or detached; the errors of git, the lock,
    /// the registry and the index. A failure after the worktree exists removes it again.
    pub fn open(
        project_root: &Path,
        git: &Git,
        client: &str,
        brief: &str,
        scope: &[String],
    ) -> Result<Session, SessionError> {
        cleanup_dead_waiting(project_root, git, AGENT_WAIT)?;
        let base = head_on_branch(project_root, git)?;
        let place = repo::place(&repo::top(git, project_root)?, project_root)?;
        let human = Workspace::open(project_root)?;
        let prefixes = ids::numbered_prefixes(human.registry());
        let held = acquire(project_root, "open session", AGENT_WAIT)?;
        let number = next_number(project_root, git)?;
        let id = format!("s-{number:04}");
        let alive = hold(project_root, &id)?;
        let branch = format!("{BRANCH_PREFIX}{id}");
        let relative = format!("{WORKTREES}/{id}");
        let path = project_root.join(&relative);
        worktree::add(git, project_root, &path, &branch, &base.0)?;
        let mut file = SessionFile {
            id: id.clone(),
            branch,
            worktree: relative,
            client: client.to_owned(),
            brief: brief.to_owned(),
            scope: scope.to_vec(),
            base: base.0,
            opened_at: time::now(),
            ..SessionFile::default()
        };
        let registry = Registry::at(project_root);
        let finished = reserve_and_write(
            project_root,
            git,
            &human,
            &prefixes,
            &held,
            &mut file,
            number,
        );
        if let Err(error) = finished {
            undo_open(project_root, git, &registry, &file);
            return Err(error);
        }
        drop(held);
        Ok(Session {
            file,
            project_root: project_root.to_path_buf(),
            place,
            alive,
            workspace: None,
        })
    }

    /// The session id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.file.id
    }

    /// The workspace on the session's worktree, opened on first use: on the project's folder in
    /// the worktree, which is the worktree's top unless the project lies in a subfolder of its
    /// repository.
    ///
    /// # Errors
    ///
    /// The errors of [`Workspace::open`].
    pub fn workspace(&mut self) -> Result<&mut Workspace, SessionError> {
        if self.workspace.is_none() {
            self.workspace = Some(Workspace::open(&self.worktree_project_root())?);
        }
        self.workspace.as_mut().ok_or(SessionError::NotFound {
            id: self.file.id.clone(),
        })
    }

    /// The project's root inside the session's worktree.
    #[must_use]
    pub fn worktree_project_root(&self) -> PathBuf {
        let worktree = self.project_root.join(&self.file.worktree);
        if self.place.is_empty() {
            worktree
        } else {
            worktree.join(&self.place)
        }
    }

    /// The main project's root: the repo lock and the registry live there, never in the
    /// worktree.
    #[must_use]
    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    /// The registry file as last read and the workspace on the worktree, both at once.
    ///
    /// # Errors
    ///
    /// The errors of [`Workspace::open`].
    pub(crate) fn file_and_workspace(
        &mut self,
    ) -> Result<(&mut SessionFile, &mut Workspace), SessionError> {
        self.workspace()?;
        match self.workspace.as_mut() {
            Some(workspace) => Ok((&mut self.file, workspace)),
            None => Err(SessionError::NotFound {
                id: self.file.id.clone(),
            }),
        }
    }

    /// Reads the registry file again, so that a pause or a close from outside shows.
    ///
    /// # Errors
    ///
    /// The errors of [`Registry::read`].
    pub fn refresh(&mut self) -> Result<(), SessionError> {
        self.file = Registry::at(&self.project_root).read(&self.file.id)?;
        Ok(())
    }

    /// Closes the session: drops the workspace first (a Windows file open in the worktree blocks
    /// its removal), removes the worktree, sets `closed_at`, releases the liveness lock. The
    /// branch stays.
    ///
    /// # Errors
    ///
    /// The errors of git, the lock and the registry.
    pub fn close(self, git: &Git) -> Result<(), SessionError> {
        let Session {
            file,
            project_root,
            alive,
            workspace,
            ..
        } = self;
        drop(workspace);
        let held = acquire(&project_root, "close session", AGENT_WAIT)?;
        let result = close_registered(&project_root, git, &file.id, &held);
        drop(alive);
        if result.is_ok() {
            sweep_if_reviewed(&project_root, git, &file.id, &held);
        }
        result
    }
}

/// Closes every session that ended without closing, and removes worktrees under
/// `.theos/cache/worktrees` that no registry file names. Returns the ids it closed.
///
/// # Errors
///
/// The errors of git, the lock and the registry.
pub fn cleanup_dead(project_root: &Path, git: &Git) -> Result<Vec<String>, SessionError> {
    cleanup_dead_waiting(project_root, git, COMMAND_WAIT)
}

/// [`cleanup_dead`], waiting up to `wait` for the repo lock.
fn cleanup_dead_waiting(
    project_root: &Path,
    git: &Git,
    wait: Duration,
) -> Result<Vec<String>, SessionError> {
    let held = acquire(project_root, "clean up sessions", wait)?;
    let registry = Registry::at(project_root);
    let mut closed = Vec::new();
    let listing = Listing::read(&registry)?;
    let mut named: Vec<String> = listing
        .broken
        .iter()
        .map(|id| key(&project_root.join(WORKTREES).join(id)))
        .collect();
    for file in listing.files {
        named.push(key(&project_root.join(&file.worktree)));
        if file.closed_at.is_none() && !is_alive(project_root, &file.id)? {
            match close_registered(project_root, git, &file.id, &held) {
                Ok(()) => {
                    sweep_if_reviewed(project_root, git, &file.id, &held);
                    closed.push(file.id);
                }
                Err(error) => {
                    tracing::warn!(id = %file.id, %error, "cannot close a dead session");
                }
            }
        }
    }
    let folder = format!("{}/", key(&project_root.join(WORKTREES)));
    for entry in worktree::list(git, project_root)? {
        let at = key(&entry.path);
        if at.starts_with(&folder) && !named.contains(&at) {
            tracing::warn!(path = %entry.path.display(), "removing an orphan session worktree");
            // A file held open in it (an editor, a virus scanner) must not block every command.
            if let Err(error) = worktree::remove(git, project_root, &entry.path) {
                tracing::warn!(path = %entry.path.display(), %error, "cannot remove an orphan session worktree");
            }
        }
    }
    Ok(closed)
}

/// Sets or clears `paused` in the registry file of `id` (CE-23.3).
///
/// # Errors
///
/// [`SessionError::NotFound`] without such a session; the errors of the lock and the registry.
pub fn pause(project_root: &Path, id: &str, paused: bool) -> Result<(), SessionError> {
    let _held = acquire(project_root, "pause session", COMMAND_WAIT)?;
    let registry = Registry::at(project_root);
    let mut file = registry.read(id)?;
    file.paused = paused;
    registry.write(&file)
}

/// Closes the session `id` from another process: a running session gets `closing: true` and
/// closes itself at its next call; a dead one is closed now.
///
/// # Errors
///
/// [`SessionError::NotFound`] without such a session; the errors of git, the lock and the
/// registry.
pub fn close_from_outside(
    project_root: &Path,
    git: &Git,
    id: &str,
) -> Result<Closed, SessionError> {
    let held = acquire(project_root, "close session", COMMAND_WAIT)?;
    let registry = Registry::at(project_root);
    let mut file = registry.read(id)?;
    if file.closed_at.is_some() {
        return Ok(Closed::Now);
    }
    if is_alive(project_root, id)? {
        file.closing = true;
        registry.write(&file)?;
        return Ok(Closed::WhenIdle);
    }
    close_registered(project_root, git, id, &held)?;
    sweep_if_reviewed(project_root, git, id, &held);
    Ok(Closed::Now)
}

/// Deletes the branch and the registry file of a session. The review layer names the entries of
/// the session that are still `pending`; an open session that is dead is closed first.
///
/// # Errors
///
/// [`SessionError::Live`] for a running session, [`SessionError::Pending`] naming `pending`
/// when it is not empty, [`SessionError::NotFound`] without such a session; the errors of git, the lock and
/// the registry.
pub fn remove(
    project_root: &Path,
    git: &Git,
    id: &str,
    pending: &[String],
) -> Result<(), SessionError> {
    let held = acquire(project_root, "remove session", COMMAND_WAIT)?;
    let registry = Registry::at(project_root);
    let file = registry.read(id)?;
    if file.closed_at.is_none() && is_alive(project_root, id)? {
        return Err(SessionError::Live { id: id.to_owned() });
    }
    if !pending.is_empty() {
        return Err(SessionError::Pending {
            id: id.to_owned(),
            entries: pending.to_vec(),
        });
    }
    if file.closed_at.is_none() {
        close_registered(project_root, git, id, &held)?;
    }
    delete_branch_if_present(project_root, git, &file.branch)?;
    registry.remove(id)
}

/// Deletes the branch and registry file of the closed session `id` when every entry of it is
/// approved or it has none (spec §5.2), under the repo lock. Returns whether it did.
///
/// # Errors
///
/// The errors of git, the lock, the registry and of reading the session's entries.
pub fn remove_if_reviewed(project_root: &Path, git: &Git, id: &str) -> Result<bool, SessionError> {
    let held = acquire(project_root, "remove reviewed session", COMMAND_WAIT)?;
    remove_reviewed(project_root, git, id, &held)
}

/// [`remove_if_reviewed`] under the lock `held`; a failure is logged, the close stands.
fn sweep_if_reviewed(project_root: &Path, git: &Git, id: &str, held: &LockGuard) {
    if let Err(error) = remove_reviewed(project_root, git, id, held) {
        tracing::warn!(%id, %error, "cannot remove a closed, reviewed session");
    }
}

/// [`remove_if_reviewed`] under the lock `held`.
fn remove_reviewed(
    project_root: &Path,
    git: &Git,
    id: &str,
    _held: &LockGuard,
) -> Result<bool, SessionError> {
    let registry = Registry::at(project_root);
    let file = registry.read(id)?;
    if file.closed_at.is_none() {
        return Ok(false);
    }
    let top = repo::top(git, project_root)?;
    let reviewed =
        crate::review::all_approved(git, &top, &file).map_err(|error| SessionError::Entries {
            id: id.to_owned(),
            message: error.to_string(),
        })?;
    if reviewed {
        delete_branch_if_present(project_root, git, &file.branch)?;
        registry.remove(id)?;
    }
    Ok(reviewed)
}

/// Raises the high-water mark of session numbers to `number`, reserves a block for every prefix
/// and writes the registry file.
fn reserve_and_write(
    project_root: &Path,
    git: &Git,
    human: &Workspace,
    prefixes: &[String],
    held: &LockGuard,
    file: &mut SessionFile,
    number: u64,
) -> Result<(), SessionError> {
    Registry::at(project_root).raise_high_water(SESSION_MARK, number)?;
    for prefix in prefixes {
        let block = ids::reserve(project_root, git, human, prefix, held)?;
        file.ids.insert(prefix.clone(), vec![block]);
    }
    Registry::at(project_root).write(file)
}

/// The commit `HEAD` points at, when `HEAD` is on a branch.
fn head_on_branch(project_root: &Path, git: &Git) -> Result<CommitId, SessionError> {
    let on_branch = worktree::list(git, project_root)?
        .first()
        .is_some_and(|main| main.branch.is_some());
    match repo::head(git, project_root)? {
        Some(head) if on_branch => Ok(head),
        _ => Err(SessionError::NoBranch),
    }
}

/// The next session number: one above every registry file, every `agent/s-*` branch and the
/// high-water mark of session numbers, so that the id of a removed session is never reused.
fn next_number(project_root: &Path, git: &Git) -> Result<u64, SessionError> {
    let registry = Registry::at(project_root);
    let mut highest = registry
        .high_water()?
        .get(SESSION_MARK)
        .copied()
        .unwrap_or(0);
    let mut see = |id: &str| {
        let number = id.strip_prefix("s-").and_then(|n| n.parse::<u64>().ok());
        highest = highest.max(number.unwrap_or(0));
    };
    let listing = Listing::read(&registry)?;
    for id in listing
        .broken
        .iter()
        .chain(listing.files.iter().map(|f| &f.id))
    {
        see(id);
    }
    for branch in worktree::branches(git, project_root, BRANCH_PREFIX)? {
        see(branch.strip_prefix(BRANCH_PREFIX).unwrap_or(&branch));
    }
    Ok(highest + 1)
}

/// Removes the worktree (when git lists it) and sets `closed_at`, under the repo lock.
fn close_registered(
    project_root: &Path,
    git: &Git,
    id: &str,
    _held: &LockGuard,
) -> Result<(), SessionError> {
    let registry = Registry::at(project_root);
    let mut file = registry.read(id)?;
    let path = key(&project_root.join(&file.worktree));
    for entry in worktree::list(git, project_root)? {
        if key(&entry.path) == path {
            worktree::remove(git, project_root, &entry.path)?;
        }
    }
    if file.closed_at.is_none() {
        file.closed_at = Some(time::now());
    }
    registry.write(&file)
}

/// Puts back what a failed `open` made: worktree, branch, registry file. Failures are logged;
/// the error that caused the undo is the one the caller gets.
fn undo_open(project_root: &Path, git: &Git, registry: &Registry, file: &SessionFile) {
    let path = project_root.join(&file.worktree);
    if let Err(error) = worktree::remove(git, project_root, &path) {
        tracing::warn!(%error, "cannot remove the worktree of a failed session open");
    }
    if let Err(error) = worktree::delete_branch(git, project_root, &file.branch) {
        tracing::warn!(%error, "cannot delete the branch of a failed session open");
    }
    match registry.remove(&file.id) {
        Ok(()) | Err(SessionError::NotFound { .. }) => {}
        Err(error) => tracing::warn!(%error, "cannot remove the file of a failed session open"),
    }
}

fn delete_branch_if_present(
    project_root: &Path,
    git: &Git,
    branch: &str,
) -> Result<(), SessionError> {
    if worktree::branches(git, project_root, BRANCH_PREFIX)?
        .iter()
        .any(|name| name == branch)
    {
        worktree::delete_branch(git, project_root, branch)?;
    }
    Ok(())
}

/// A path as one comparable text: canonical when it exists, `/` separators, no `\\?\` prefix,
/// lower case on Windows (git and the file system disagree on the case of the drive letter).
fn key(path: &Path) -> String {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text).to_owned();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

/// The registry files, split into those that read and the ids of those that do not.
struct Listing {
    files: Vec<SessionFile>,
    /// Ids taken from the names of unreadable files; such a session is neither closed nor swept,
    /// and its id is never reused.
    broken: Vec<String>,
}

impl Listing {
    fn read(registry: &Registry) -> Result<Listing, SessionError> {
        let mut listing = Listing {
            files: Vec::new(),
            broken: Vec::new(),
        };
        for file in registry.all()? {
            match file {
                Ok(file) => listing.files.push(file),
                Err(SessionError::Registry { path, .. } | SessionError::Io { path, .. }) => {
                    tracing::warn!(file = %path.display(), "unreadable session registry file; leaving the session alone");
                    if let Some(stem) = path.file_stem() {
                        listing.broken.push(stem.to_string_lossy().into_owned());
                    }
                }
                Err(other) => return Err(other),
            }
        }
        Ok(listing)
    }
}
