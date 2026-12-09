//! One seed on a worker thread of its own: its folder `s<seed>/`, the generator's run inside
//! `catch_unwind`, its `manifest.json`, and the folder removed when the seed does not finish.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::mpsc::Sender;

use theos_gen_protocol::Manifest;

use super::file::{Progress, SeedState};
use super::remove;
use super::writer::Update;
use crate::generate::{Cancel, GenError, Generator, RunEvent, SeedJob};

/// The folder name of `seed` in the run folder.
pub(crate) fn seed_folder(seed: u64) -> String {
    format!("s{seed}")
}

/// Runs `job` into `<run_dir>/s<seed>/` and reports its start, progress and end to `updates`.
pub(super) fn run_seed(
    generator: &dyn Generator,
    job: &SeedJob,
    run_dir: &Path,
    updates: &Sender<Update>,
    cancel: &Cancel,
) {
    let seed = job.seed;
    let name = seed_folder(seed);
    let dir = run_dir.join(&name);
    if let Err(source) = std::fs::create_dir(&dir) {
        let error = GenError::Io { path: dir, source };
        send(
            updates,
            Update::ended(seed, SeedState::Failed, Some(error.to_string())),
        );
        return;
    }
    send(updates, Update::Running(seed));
    let mut events = |event: RunEvent| match event {
        RunEvent::Progress { stage, done, total } => {
            send(
                updates,
                Update::Progress(seed, Progress { stage, done, total }),
            );
        }
        RunEvent::Log(line) => tracing::debug!(seed, %line, "generator log"),
    };
    let ran = catch_unwind(AssertUnwindSafe(|| {
        generator.run(job, &dir, &mut events, cancel)
    }))
    .unwrap_or_else(|payload| Err(GenError::Failed(panic_message(payload.as_ref()))))
    .and_then(|manifest| write_manifest(&dir, manifest));
    let update = match ran {
        Ok(manifest) => Update::Ended {
            seed,
            state: SeedState::Done,
            message: None,
            results: manifest.results,
            outputs: manifest
                .outputs
                .into_iter()
                .map(|(role, path)| (role, format!("{name}/{path}")))
                .collect(),
        },
        Err(error) => {
            remove::discard_dir(&dir);
            ended(seed, error)
        }
    };
    send(updates, update);
}

/// The end of a seed that did not finish: cancelled, refused or failed with its message.
pub(super) fn ended(seed: u64, error: GenError) -> Update {
    let (state, message) = match error {
        GenError::Cancelled => (SeedState::Cancelled, None),
        GenError::Refused(message) => (SeedState::Refused, Some(message)),
        GenError::Failed(message) => (SeedState::Failed, Some(message)),
        other => (SeedState::Failed, Some(other.to_string())),
    };
    Update::ended(seed, state, message)
}

/// Writes `manifest.json` into the seed folder when the generator did not (a built-in returns
/// its manifest; a process generator wrote and checked the file already).
fn write_manifest(dir: &Path, manifest: Manifest) -> Result<Manifest, GenError> {
    let path = dir.join("manifest.json");
    if path.exists() {
        return Ok(manifest);
    }
    let io = |source| GenError::Io {
        path: path.clone(),
        source,
    };
    let mut text = serde_json::to_string_pretty(&manifest).map_err(|e| io(e.into()))?;
    text.push('\n');
    std::fs::write(&path, text).map_err(io)?;
    Ok(manifest)
}

/// The text of a panic's payload.
pub(super) fn panic_message(payload: &(dyn Any + Send)) -> String {
    let text = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic without a message".to_owned());
    format!("panicked: {text}")
}

/// Sends `update`; the writer outlives every sender, so a send cannot fail while the run lives.
pub(super) fn send(updates: &Sender<Update>, update: Update) {
    if updates.send(update).is_err() {
        tracing::warn!("the run's writer has ended");
    }
}
