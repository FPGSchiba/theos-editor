//! The `run.json` of a run (P09 §5.7): its shape, and writing it whole and atomically.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::retry;
use crate::generate::GenError;

/// The name of the run file in the run folder.
pub(super) const RUN_FILE: &str = "run.json";

/// Who owns a run: the only process that writes its `run.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", from = "String")]
pub enum Owner {
    /// The human, in the editor.
    Human,
    /// The `theos gen run` command.
    Cli,
    /// An agent session, by its id (`s-0004`).
    Session(String),
}

impl From<Owner> for String {
    fn from(owner: Owner) -> String {
        match owner {
            Owner::Human => "human".to_owned(),
            Owner::Cli => "cli".to_owned(),
            Owner::Session(id) => id,
        }
    }
}

impl From<String> for Owner {
    fn from(by: String) -> Owner {
        match by.as_str() {
            "human" => Owner::Human,
            "cli" => Owner::Cli,
            _ => Owner::Session(by),
        }
    }
}

/// The state of one seed of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeedState {
    /// Waiting for its turn.
    Queued,
    /// Running.
    Running,
    /// Finished with its outputs.
    Done,
    /// The generator failed or panicked.
    Failed,
    /// Cancelled before or while it ran.
    Cancelled,
    /// The generator refused the request.
    Refused,
    /// Queued or running when its owner ended: only readers report it, never the owner.
    Abandoned,
}

impl SeedState {
    /// Whether the seed may still change: queued or running.
    #[must_use]
    pub fn is_open(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

/// Who owns a run and since when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerFile {
    /// The owner.
    pub by: Owner,
    /// When the run started, RFC 3339 in UTC.
    pub started: String,
}

/// The progress of a running seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    /// The stage.
    pub stage: String,
    /// Steps done.
    pub done: u32,
    /// Steps in all.
    pub total: u32,
}

/// One keep of a seed, from `s<seed>/kept.json` (P09 §5.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Kept {
    /// The version id that was kept.
    pub version: String,
    /// `human` or the session id.
    pub by: String,
    /// The review entry of an agent pick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// The review state of that entry, when a reader joined it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
}

/// One seed of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeedFile {
    /// The seed.
    pub seed: u64,
    /// Its state.
    pub state: SeedState,
    /// Its progress while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    /// The manifest's results, once done.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub results: Map<String, Value>,
    /// Output role to path relative to the run folder (`s1/s1-base.png`), once done.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outputs: BTreeMap<String, String>,
    /// Why it failed, was refused or abandoned.
    #[serde(default)]
    pub message: Option<String>,
    /// Its keeps; filled by readers from `s<seed>/kept.json`, never written to `run.json`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
}

impl SeedFile {
    /// A queued seed.
    #[must_use]
    pub fn queued(seed: u64) -> SeedFile {
        SeedFile {
            seed,
            state: SeedState::Queued,
            progress: None,
            results: Map::new(),
            outputs: BTreeMap::new(),
            message: None,
            kept: Vec::new(),
        }
    }
}

/// The `run.json` of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunFile {
    /// The run id, `r-<yyyymmdd>-<hhmmss>-<4 hex>`.
    pub id: String,
    /// The generator id.
    pub generator: String,
    /// The recipe id.
    pub recipe: String,
    /// The parent record.
    pub parent: Option<String>,
    /// The version the run starts from.
    pub from: Option<String>,
    /// The checked and completed inputs.
    pub inputs: Map<String, Value>,
    /// The ids of the notes sent.
    pub notes: Vec<String>,
    /// The owner.
    pub owner: OwnerFile,
    /// The seeds, in the order of the request.
    pub seeds: Vec<SeedFile>,
}

/// Writes `run` as `<dir>/run.json`, whole: a temporary file in `dir`, then a rename. LF.
///
/// # Errors
/// [`GenError::Io`] when the file cannot be written.
pub(super) fn write(dir: &Path, run: &RunFile) -> Result<(), GenError> {
    write_io(dir, run).map_err(|source| GenError::Io {
        path: dir.join(RUN_FILE),
        source,
    })
}

/// [`write`] with the plain I/O error, for callers that retry transient errors.
///
/// # Errors
/// The file cannot be written or renamed into place.
pub(super) fn write_io(dir: &Path, run: &RunFile) -> std::io::Result<()> {
    let mut text = serde_json::to_string_pretty(run)?;
    text.push('\n');
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(text.as_bytes())?;
    temp.persist(dir.join(RUN_FILE)).map_err(|e| e.error)?;
    Ok(())
}

/// Reads `<dir>/run.json`. Transient errors (an open that races the writer's rename on Windows,
/// a scanner holding the file) are retried for a bounded time.
///
/// # Errors
/// [`GenError::Io`] when it cannot be read; [`GenError::Failed`] when it does not parse.
pub(super) fn read(dir: &Path) -> Result<RunFile, GenError> {
    let path = dir.join(RUN_FILE);
    let text =
        retry::retrying(retry::RETRY_FOR, || std::fs::read_to_string(&path)).map_err(|source| {
            GenError::Io {
                path: path.clone(),
                source,
            }
        })?;
    serde_json::from_str(&text).map_err(|e| GenError::Failed(format!("{}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;

    #[test]
    fn owners_serialise_as_their_by() -> TestResult {
        for (owner, by) in [
            (Owner::Human, "human"),
            (Owner::Cli, "cli"),
            (Owner::Session("s-0004".into()), "s-0004"),
        ] {
            assert_eq!(serde_json::to_value(&owner)?, Value::String(by.into()));
            assert_eq!(serde_json::from_value::<Owner>(by.into())?, owner);
        }
        Ok(())
    }

    #[test]
    fn a_run_file_round_trips_with_lf() -> TestResult {
        let dir = tempfile::tempdir()?;
        let mut seed = SeedFile::queued(2);
        seed.state = SeedState::Running;
        seed.progress = Some(Progress {
            stage: "erosion".into(),
            done: 3,
            total: 7,
        });
        let run = RunFile {
            id: "r-20261204-101500-3fa2".into(),
            generator: "maps".into(),
            recipe: "hearth-valley".into(),
            parent: Some("f04-terrain".into()),
            from: None,
            inputs: Map::new(),
            notes: vec!["n3".into()],
            owner: OwnerFile {
                by: Owner::Human,
                started: "2026-12-04T10:15:00Z".into(),
            },
            seeds: vec![seed],
        };
        write(dir.path(), &run)?;
        let text = std::fs::read_to_string(dir.path().join(RUN_FILE))?;
        assert!(!text.contains('\r'));
        assert!(text.ends_with('\n'));
        assert!(text.contains("\"state\": \"running\""));
        assert_eq!(read(dir.path())?, run);
        Ok(())
    }

    /// A `run.json` held without sharing for a moment (a scanner, an open racing the writer's
    /// rename) is read once it is free, not reported as an error.
    #[cfg(windows)]
    #[test]
    fn a_run_file_held_for_a_moment_is_waited_for() -> TestResult {
        use std::os::windows::fs::OpenOptionsExt;
        use std::time::{Duration, Instant};

        let dir = tempfile::tempdir()?;
        let run = RunFile {
            id: "r-20261204-101500-3fa2".into(),
            generator: "maps".into(),
            recipe: "plain".into(),
            parent: None,
            from: None,
            inputs: Map::new(),
            notes: Vec::new(),
            owner: OwnerFile {
                by: Owner::Cli,
                started: "2026-12-04T10:15:00Z".into(),
            },
            seeds: vec![SeedFile::queued(1)],
        };
        write(dir.path(), &run)?;
        let held = std::fs::File::options()
            .read(true)
            .share_mode(0)
            .open(dir.path().join(RUN_FILE))?;
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        let started = Instant::now();
        assert_eq!(read(dir.path())?, run);
        assert!(started.elapsed() >= Duration::from_millis(300));
        releaser.join().map_err(|_| "releaser panicked")?;
        Ok(())
    }
}
