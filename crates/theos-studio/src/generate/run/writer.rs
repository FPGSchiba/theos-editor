//! The writer thread of a run: the only writer of its `run.json`. It applies the seeds' updates
//! to the shared [`RunFile`], rewrites the file on every state change and at most every 250 ms
//! for progress, and frees the owner lock after the last write.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use super::file::{self, Progress, RunFile, SeedState};
use super::owner::OwnerLock;
use super::remove;

/// The shortest time between two writes for progress alone.
const THROTTLE: Duration = Duration::from_millis(250);

/// A change of one seed.
#[derive(Debug)]
pub(super) enum Update {
    /// The seed started.
    Running(u64),
    /// The seed advanced.
    Progress(u64, Progress),
    /// The seed ended.
    Ended {
        /// The seed.
        seed: u64,
        /// Its last state.
        state: SeedState,
        /// Why it failed, was refused or cancelled.
        message: Option<String>,
        /// The manifest's results.
        results: Map<String, Value>,
        /// Output paths relative to the run folder.
        outputs: BTreeMap<String, String>,
    },
}

impl Update {
    /// An ended seed without outputs.
    pub(super) fn ended(seed: u64, state: SeedState, message: Option<String>) -> Update {
        Update::Ended {
            seed,
            state,
            message,
            results: Map::new(),
            outputs: BTreeMap::new(),
        }
    }
}

/// Starts the writer of the run in `dir`; it ends when every sender of `updates` is gone.
pub(super) fn spawn(
    dir: PathBuf,
    shared: Arc<Mutex<RunFile>>,
    lock: OwnerLock,
    updates: Receiver<Update>,
) -> std::io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("theos-run-writer".into())
        .spawn(move || {
            let mut last = Instant::now();
            let mut dirty = false;
            loop {
                let next = if dirty {
                    updates.recv_timeout(THROTTLE.saturating_sub(last.elapsed()))
                } else {
                    updates.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };
                let state_changed = match next {
                    Ok(update) => apply(&shared, update),
                    Err(RecvTimeoutError::Timeout) => false,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                dirty = true;
                if state_changed || last.elapsed() >= THROTTLE {
                    write(&dir, &shared);
                    last = Instant::now();
                    dirty = false;
                }
            }
            write_last(&dir, &shared);
            drop(lock);
        })
}

/// Applies `update`; whether a seed's state changed.
fn apply(shared: &Mutex<RunFile>, update: Update) -> bool {
    let mut run = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let seed_of = |run: &mut RunFile, seed: u64| run.seeds.iter_mut().position(|s| s.seed == seed);
    match update {
        Update::Running(seed) => {
            if let Some(at) = seed_of(&mut run, seed) {
                run.seeds[at].state = SeedState::Running;
            }
            true
        }
        Update::Progress(seed, progress) => {
            if let Some(at) = seed_of(&mut run, seed) {
                run.seeds[at].progress = Some(progress);
            }
            false
        }
        Update::Ended {
            seed,
            state,
            message,
            results,
            outputs,
        } => {
            if let Some(at) = seed_of(&mut run, seed) {
                let entry = &mut run.seeds[at];
                entry.state = state;
                entry.progress = None;
                entry.message = message;
                entry.results = results;
                entry.outputs = outputs;
            }
            true
        }
    }
}

/// The last write before the lock is freed: retried while another program holds `run.json` for
/// a moment, as readers would otherwise see the open seeds of the last-but-one file abandoned.
fn write_last(dir: &std::path::Path, shared: &Mutex<RunFile>) {
    let run = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if let Err(error) = remove::retrying(remove::RETRY_FOR, || file::write_io(dir, &run)) {
        tracing::warn!(%error, "cannot write the last run file");
    }
}

fn write(dir: &std::path::Path, shared: &Mutex<RunFile>) {
    let run = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if let Err(error) = file::write(dir, &run) {
        tracing::warn!(%error, "cannot write a run file");
    }
}
