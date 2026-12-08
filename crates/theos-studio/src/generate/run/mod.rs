//! Runs over many seeds (P09 §5.7): [`start`] makes the run folder and its `run.json`, takes the
//! owner lock and returns a [`RunHandle`] at once; the seeds run on worker threads admitted by
//! the process's [`MemoryPool`].
//!
//! - `id`: run ids.
//! - `file`: the [`RunFile`] (`run.json`) and its atomic write.
//! - `owner`: the owner lock `owner.lock`.
//! - `pool`: the [`MemoryPool`].
//! - `worker`: one seed on its thread.
//! - `writer`: the writer thread, the only writer of `run.json`.
//! - `read`: [`read_run`], [`list_runs`] and [`discard`] from any process.
//! - `remove`: removing folders whose files may still be held for a moment.
//! - `retry`: retrying file operations that fail while another handle holds the file.

mod file;
mod id;
mod owner;
mod pool;
mod read;
mod remove;
mod retry;
mod worker;
mod writer;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::SystemTime;

pub use file::{Kept, Owner, OwnerFile, Progress, RunFile, SeedFile, SeedState};
pub use pool::{Lease, MemoryPool};
pub use read::{discard, list_runs, read_run};
pub(crate) use worker::seed_folder;

use super::request::PreparedRequest;
use super::{Cancel, GenError, Generator, Registry, SeedJob};
use writer::Update;

/// How many ids are tried when a run folder of the same second exists.
const ID_TRIES: usize = 16;

/// Where a run's folder is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunFolder {
    /// `<project_root>/.theos/cache/runs/<run id>/`, where the editor and agents find it.
    Cache {
        /// The project root (the main checkout, also for agent runs).
        project_root: PathBuf,
    },
    /// This folder itself, created when missing (`theos gen run --out`). Only its `s<seed>/`
    /// folders are ever removed, never the folder.
    At(PathBuf),
}

/// The runs folder of a project.
#[must_use]
pub fn runs_folder(project_root: &Path) -> PathBuf {
    project_root.join(".theos").join("cache").join("runs")
}

/// A started run, owned by this process.
#[derive(Debug)]
pub struct RunHandle {
    id: String,
    dir: PathBuf,
    cancel: Cancel,
    shared: Arc<Mutex<RunFile>>,
    scheduler: JoinHandle<()>,
    writer: JoinHandle<()>,
}

impl RunHandle {
    /// The run id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The run folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Cancels the run: queued seeds end cancelled without starting, running seeds stop at their
    /// next cancel point and their partial outputs are removed.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// The run as it stands now.
    #[must_use]
    pub fn snapshot(&self) -> RunFile {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Waits until every seed has ended and `run.json` is written for the last time; the run
    /// as it ended.
    #[must_use]
    pub fn wait(self) -> RunFile {
        for (name, thread) in [("scheduler", self.scheduler), ("writer", self.writer)] {
            if thread.join().is_err() {
                tracing::warn!(thread = name, "a run thread panicked");
            }
        }
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Starts `prepared` over its seeds for `owner` in `folder` and returns at once. The process's
/// [`MemoryPool`] reads its budget from the memory available now.
///
/// # Errors
/// [`GenError::Refused`] for an unknown generator or a folder another process owns;
/// [`GenError::Io`] when the folder, the lock or `run.json` cannot be made;
/// [`GenError::Failed`] when a thread cannot be started.
pub fn start(
    registry: &Registry,
    prepared: PreparedRequest,
    owner: Owner,
    folder: RunFolder,
) -> Result<RunHandle, GenError> {
    let pool = MemoryPool::global();
    pool.refresh();
    start_on(&pool, registry, prepared, owner, folder)
}

/// [`start`] on the given pool, which keeps its budget.
pub(crate) fn start_on(
    pool: &Arc<MemoryPool>,
    registry: &Registry,
    prepared: PreparedRequest,
    owner: Owner,
    folder: RunFolder,
) -> Result<RunHandle, GenError> {
    let generator = registry.shared(&prepared.generator)?;
    let now = SystemTime::now();
    let in_cache = matches!(folder, RunFolder::Cache { .. });
    let (id, dir) = make_folder(folder, now)?;
    let started = Launch {
        pool,
        generator,
        id,
        dir: dir.clone(),
        now,
    }
    .run(prepared, owner);
    if started.is_err() && in_cache {
        // A folder without `run.json` would stay in the cache for good. A `--out` folder is the
        // caller's and stays.
        remove::discard_dir(&dir);
    }
    started
}

/// What a run starts with once its folder exists.
struct Launch<'p> {
    pool: &'p Arc<MemoryPool>,
    generator: Arc<dyn Generator>,
    id: String,
    dir: PathBuf,
    now: SystemTime,
}

impl Launch<'_> {
    /// Takes the owner lock, writes the first `run.json` and starts the writer and the scheduler.
    /// On an error every thread it started has ended, so the folder can be removed.
    fn run(self, prepared: PreparedRequest, owner: Owner) -> Result<RunHandle, GenError> {
        let Launch {
            pool,
            generator,
            id,
            dir,
            now,
        } = self;
        let lock = owner::hold(&dir)?;
        let budget = pool.budget();
        let jobs: Vec<SeedJob> = prepared
            .seeds
            .iter()
            .map(|&seed| SeedJob {
                recipe: prepared.recipe.id.clone(),
                seed,
                inputs: prepared.inputs.clone(),
                from: prepared.from_path.clone(),
                notes: prepared.notes.clone(),
                memory_budget: Some(budget),
            })
            .collect();
        let run = RunFile {
            id: id.clone(),
            generator: prepared.generator,
            recipe: prepared.recipe.id,
            parent: prepared.parent,
            from: prepared.from_version,
            inputs: prepared.inputs,
            notes: prepared.notes.into_iter().map(|n| n.id).collect(),
            owner: OwnerFile {
                by: owner,
                started: crate::session::rfc3339(now),
            },
            seeds: prepared.seeds.into_iter().map(SeedFile::queued).collect(),
        };
        file::write(&dir, &run)?;
        let shared = Arc::new(Mutex::new(run));
        let (updates, received) = mpsc::channel();
        let writer = writer::spawn(dir.clone(), Arc::clone(&shared), lock, received)
            .map_err(|e| GenError::Failed(format!("cannot start the run's writer: {e}")))?;
        let cancel = Cancel::new();
        let scheduler = Scheduler {
            generator,
            dir: dir.clone(),
            pool: Arc::clone(pool),
            updates,
            cancel: cancel.clone(),
        };
        let scheduler = std::thread::Builder::new()
            .name(format!("theos-run-{id}"))
            .spawn(move || scheduler.run(jobs));
        let scheduler = match scheduler {
            Ok(scheduler) => scheduler,
            Err(error) => {
                // The scheduler's sender is gone with its closure, so the writer ends.
                join(writer);
                return Err(GenError::Failed(format!("cannot start the run: {error}")));
            }
        };
        Ok(RunHandle {
            id,
            dir,
            cancel,
            shared,
            scheduler,
            writer,
        })
    }
}

/// Makes the run folder and picks the run id.
fn make_folder(folder: RunFolder, now: SystemTime) -> Result<(String, PathBuf), GenError> {
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| GenError::Io { path, source }
    };
    match folder {
        RunFolder::At(dir) => {
            std::fs::create_dir_all(&dir).map_err(io(&dir))?;
            Ok((id::new_id(now), dir))
        }
        RunFolder::Cache { project_root } => {
            let runs = runs_folder(&project_root);
            std::fs::create_dir_all(&runs).map_err(io(&runs))?;
            for _ in 0..ID_TRIES {
                let id = id::new_id(now);
                let dir = runs.join(&id);
                match std::fs::create_dir(&dir) {
                    Ok(()) => return Ok((id, dir)),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(source) => return Err(GenError::Io { path: dir, source }),
                }
            }
            Err(GenError::Failed(format!(
                "no free run id in {} after {ID_TRIES} tries",
                runs.display()
            )))
        }
    }
}

/// The thread that admits a run's seeds one after another.
struct Scheduler {
    generator: Arc<dyn Generator>,
    dir: PathBuf,
    pool: Arc<MemoryPool>,
    updates: Sender<Update>,
    cancel: Cancel,
}

impl Scheduler {
    /// Admits every job in turn and waits for the workers. A built-in seed (with an estimate)
    /// starts as soon as the pool admits it; a process seed (no estimate) runs alone in its run.
    fn run(self, jobs: Vec<SeedJob>) {
        let mut workers = Vec::new();
        for job in jobs {
            let seed = job.seed;
            if self.cancel.is_cancelled() {
                worker::send(&self.updates, worker::ended(seed, GenError::Cancelled));
                continue;
            }
            let estimate = match self.estimate(&job) {
                Ok(estimate) => estimate,
                Err(error) => {
                    worker::send(&self.updates, worker::ended(seed, error));
                    continue;
                }
            };
            let Some(lease) = self.pool.acquire(estimate.unwrap_or(0), &self.cancel) else {
                worker::send(&self.updates, worker::ended(seed, GenError::Cancelled));
                continue;
            };
            match self.spawn(job, lease) {
                Ok(handle) if estimate.is_none() => join(handle),
                Ok(handle) => workers.push(handle),
                Err(error) => worker::send(&self.updates, worker::ended(seed, error)),
            }
        }
        workers.into_iter().for_each(join);
    }

    /// The seed's memory estimate; a panic fails the seed.
    fn estimate(&self, job: &SeedJob) -> Result<Option<u64>, GenError> {
        catch_unwind(AssertUnwindSafe(|| self.generator.memory_estimate(job))).unwrap_or_else(
            |payload| Err(GenError::Failed(worker::panic_message(payload.as_ref()))),
        )
    }

    /// Starts the worker thread of `job`, which holds `lease` while it runs.
    fn spawn(&self, job: SeedJob, lease: Lease) -> Result<JoinHandle<()>, GenError> {
        let generator = Arc::clone(&self.generator);
        let dir = self.dir.clone();
        let updates = self.updates.clone();
        let cancel = self.cancel.clone();
        std::thread::Builder::new()
            .name(format!("theos-seed-{}", job.seed))
            .spawn(move || {
                worker::run_seed(generator.as_ref(), &job, &dir, &updates, &cancel);
                drop(lease);
            })
            .map_err(|e| GenError::Failed(format!("cannot start a seed's thread: {e}")))
    }
}

fn join(handle: JoinHandle<()>) {
    if handle.join().is_err() {
        tracing::warn!("a seed's thread panicked");
    }
}

#[cfg(test)]
mod tests;
