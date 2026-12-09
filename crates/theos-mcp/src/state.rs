//! The project the server answers about, opened on the first call that needs it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use theos_content::Index;
use theos_studio::generate::run::{Owner, RunFile, RunHandle};
use theos_studio::session::Session;
use theos_studio::{StudioError, Workspace, find_root, report};
use theos_vcs::Git;

use crate::agent::Agent;

/// Where the project is, fixed at start.
#[derive(Debug, Clone)]
pub enum Locator {
    /// `--project`: this folder is the root; it must hold `theos.toml`.
    Given(PathBuf),
    /// The nearest folder at or above this one that holds `theos.toml`.
    Search(PathBuf),
}

/// The locator and the workspace, once it opened.
///
/// A failed open leaves `workspace` empty, so the next call tries again: `theos new` or a
/// checkout that creates `theos.toml` needs no restart.
pub struct State {
    locator: Locator,
    workspace: Option<Workspace>,
    agent: Agent,
    /// The session's last run (`gen_run`); one run per session at a time.
    run: Option<RunHandle>,
}

impl State {
    /// A state that opens its workspace on the first call of [`State::with`].
    #[must_use]
    pub fn new(locator: Locator) -> State {
        State {
            locator,
            workspace: None,
            agent: Agent::default(),
            run: None,
        }
    }

    /// The id of the open session's run while it has queued or running seeds. A run of an
    /// earlier session of this process (one that ended) never makes a new session busy.
    #[must_use]
    pub fn busy_run(&self) -> Option<&str> {
        let session = self.agent.id();
        self.run
            .as_ref()
            .filter(|run| busy(&run.snapshot(), session))
            .map(RunHandle::id)
    }

    /// Keeps `run` as the session's run, in place of an ended one (a live run of a closed session
    /// is stopped first by [`State::stop_stale_run`]). The run's threads go on; they end with the
    /// run, or are cancelled when the session is closed or the client closes stdin (P09 ruling 6).
    pub fn set_run(&mut self, run: RunHandle) {
        self.run = Some(run);
    }

    /// Stops the kept run when it still has queued or running seeds but belongs to no open
    /// session: the human closed the session it was started in. Without this, the run's threads
    /// would go on detached, and on Unix a process generator's tree would outlive the server.
    /// Waits up to [`RUN_STOP_WAIT`], as [`stop_run`].
    pub fn stop_stale_run(&mut self) {
        let session = self.agent.id();
        let stale = self.run.as_ref().is_some_and(|run| {
            let file = run.snapshot();
            is_open(&file) && !busy(&file, session)
        });
        if stale && let Some(run) = self.run.take() {
            stop_run(run);
        }
    }

    /// Takes the session's run out of the state, so the caller can end it with the process.
    pub fn take_run(&mut self) -> Option<RunHandle> {
        self.run.take()
    }

    /// The agent session of this process.
    pub fn agent(&mut self) -> &mut Agent {
        &mut self.agent
    }

    /// Runs `f` on the process's session, opening it for `client` (with an empty brief and no
    /// scope) when none is open yet, and on the `git` it runs.
    ///
    /// # Errors
    /// The text of the error that stopped the open, or the error of `f`.
    pub fn with_session<T>(
        &mut self,
        client: &str,
        f: impl FnOnce(&mut Session, &Git) -> Result<T, String>,
    ) -> Result<T, String> {
        let root = self.root()?;
        let (session, git) = self.agent.session(&root, client, "", &[])?;
        f(session, git)
    }

    /// Runs `f` on the workspace of the open session, its index synced; it opens no session.
    ///
    /// # Errors
    /// A text saying no session is open, or the `report` of the error of the workspace or `f`.
    pub fn with_open_session<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace) -> Result<T, StudioError>,
    ) -> Result<T, String> {
        let session = self.agent.open_session()?;
        let workspace = session.workspace().map_err(|error| report(&error))?;
        workspace
            .write(Index::sync)
            .map_err(|error| report(&error))?;
        f(workspace).map_err(|error| report(&error))
    }

    /// Runs `f` on the human's workspace (synced), the `git` and the id of the open session.
    ///
    /// # Errors
    /// The `report` of the error of the open or the sync, or the error of `f`.
    pub fn with_review<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace, &Git, Option<&str>) -> Result<T, String>,
    ) -> Result<T, String> {
        let git = self.agent.git()?.clone();
        let own = self.agent.id().map(str::to_owned);
        let workspace = self.synced().map_err(|error| report(&error))?;
        f(workspace, &git, own.as_deref())
    }

    /// Opens the workspace when none is open, syncs its index with the folder and runs `f`.
    ///
    /// # Errors
    /// The `report` of the error that stopped the open, the sync or `f`.
    pub fn with<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace) -> Result<T, StudioError>,
    ) -> Result<T, String> {
        self.try_with(f).map_err(|error| report(&error))
    }

    /// The project folder, opening the workspace when none is open. The index is not synced:
    /// the caller reads files only.
    ///
    /// # Errors
    /// The `report` of the error that stopped the open.
    pub fn root(&mut self) -> Result<PathBuf, String> {
        let workspace = match &mut self.workspace {
            Some(workspace) => workspace,
            slot @ None => slot.insert(open(&self.locator).map_err(|error| report(&error))?),
        };
        Ok(Path::to_path_buf(workspace.project().root()))
    }

    fn try_with<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace) -> Result<T, StudioError>,
    ) -> Result<T, StudioError> {
        f(self.synced()?)
    }

    /// The workspace, opened when none is open, with its index synced.
    fn synced(&mut self) -> Result<&mut Workspace, StudioError> {
        let workspace = match &mut self.workspace {
            Some(workspace) => workspace,
            slot @ None => slot.insert(open(&self.locator)?),
        };
        workspace.write(Index::sync)?;
        Ok(workspace)
    }
}

/// Whether `run` belongs to the session `session` and still has queued or running seeds.
fn busy(run: &RunFile, session: Option<&str>) -> bool {
    let own = matches!((&run.owner.by, session), (Owner::Session(by), Some(id)) if by == id);
    own && is_open(run)
}

/// Whether `run` still has queued or running seeds.
fn is_open(run: &RunFile) -> bool {
    run.seeds.iter().any(|seed| seed.state.is_open())
}

/// How long a cancelled run is waited for, at the end of the server or of a closed session.
const RUN_STOP_WAIT: Duration = Duration::from_secs(15);

/// Cancels `run` and waits up to [`RUN_STOP_WAIT`] for its seeds to stop; a run that takes longer
/// is left with a warning. The wait runs on a thread of its own, so the caller goes on after the
/// bound even when a seed never stops.
pub fn stop_run(run: RunHandle) {
    let id = run.id().to_owned();
    run.cancel();
    let (stopped, waiting) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("theos-mcp-stop-run".to_owned())
        .spawn(move || {
            let _ = run.wait();
            // The receiver is gone when the bound passed first.
            stopped.send(()).ok();
        });
    if let Err(error) = spawned {
        tracing::warn!(run = %id, %error, "cannot wait for the cancelled run");
        return;
    }
    if waiting.recv_timeout(RUN_STOP_WAIT).is_err() {
        tracing::warn!(run = %id, "the cancelled run did not stop in time");
    }
}

/// Opens the workspace the locator names.
fn open(locator: &Locator) -> Result<Workspace, StudioError> {
    match locator {
        Locator::Given(root) => Workspace::open(root),
        Locator::Search(start) => Workspace::open(&find_root(start)?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;
    use theos_studio::generate::run::{OwnerFile, SeedFile, SeedState};

    fn run(by: &str, state: SeedState) -> RunFile {
        RunFile {
            id: "r-20261208-101500-0001".to_owned(),
            generator: "proc".to_owned(),
            recipe: "plain".to_owned(),
            parent: None,
            from: None,
            inputs: Map::new(),
            notes: Vec::new(),
            owner: OwnerFile {
                by: Owner::Session(by.to_owned()),
                started: "2026-12-08T10:15:00Z".to_owned(),
            },
            seeds: vec![SeedFile {
                state,
                ..SeedFile::queued(1)
            }],
        }
    }

    #[test]
    fn only_an_open_run_of_the_current_session_is_busy() {
        assert!(busy(&run("s-0001", SeedState::Running), Some("s-0001")));
        assert!(!busy(&run("s-0001", SeedState::Done), Some("s-0001")));
        assert!(!busy(&run("s-0001", SeedState::Queued), Some("s-0002")));
        assert!(!busy(&run("s-0001", SeedState::Queued), None));
    }
}
