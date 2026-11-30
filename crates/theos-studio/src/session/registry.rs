//! The registry: `.theos/sessions/<id>.json`, one file per session, replaced whole, and the
//! high-water mark `ids.json` (spec P07 §5.3, §5.4). Writers hold the repo lock.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::error::SessionError;

/// The file name of the high-water mark.
const HIGH_WATER: &str = "ids.json";
/// The key of the session numbers in the high-water mark: the highest `s-<n>` ever opened, so
/// that a removed session's id is never handed out again. Record prefixes are upper case.
pub(super) const SESSION_MARK: &str = "s";
/// The pause before a file that failed to read is read once more.
const RETRY_PAUSE: Duration = Duration::from_millis(25);

/// A rejected entry of a session.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Rejection {
    /// The human's note.
    pub note: String,
    /// Who rejected it.
    pub by: String,
    /// When, as RFC 3339 UTC.
    pub at: String,
    /// Whether the proposal's changes were reverted in the session's branch.
    pub reverted: bool,
}

/// One line of a session's log: a propose call.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct LogLine {
    /// The tool called.
    pub tool: String,
    /// When, as RFC 3339 UTC.
    pub at: String,
    /// What came of it.
    pub result: String,
}

/// A registry file (spec P07 §5.3). Fields missing from an older file read as their defaults.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct SessionFile {
    /// The session id, `s-0004`.
    pub id: String,
    /// The session's branch, `agent/<id>`.
    pub branch: String,
    /// The worktree, relative to the project root.
    pub worktree: String,
    /// The MCP client's name and version.
    pub client: String,
    /// What the session is for; may be empty.
    pub brief: String,
    /// Folders a proposal may touch; empty for any.
    pub scope: Vec<String>,
    /// The human's `HEAD` when the session opened.
    pub base: String,
    /// When the session opened, as RFC 3339 UTC.
    pub opened_at: String,
    /// When it closed; `None` while open.
    pub closed_at: Option<String>,
    /// Whether propose calls fail with "paused".
    pub paused: bool,
    /// Whether the human asked the owning process to close it.
    pub closing: bool,
    /// The reserved id blocks per prefix, as inclusive `[first, last]` pairs.
    pub ids: BTreeMap<String, Vec<[u64; 2]>>,
    /// How many proposals the session made.
    pub proposals: u32,
    /// The next unused number per prefix; numbers are never handed out twice.
    pub next_numbers: BTreeMap<String, u64>,
    /// The rejected entries by entry id.
    pub rejected: BTreeMap<String, Rejection>,
    /// One line per propose call.
    pub log: Vec<LogLine>,
}

/// The sessions folder of a project: `<root>/.theos/sessions`.
pub(super) fn folder(project_root: &Path) -> PathBuf {
    project_root.join(".theos").join("sessions")
}

/// Creates the sessions folder and, when missing, its `.gitignore` (`*`), before any other file.
pub(super) fn ensure_folder(project_root: &Path) -> Result<(), SessionError> {
    let dir = folder(project_root);
    std::fs::create_dir_all(&dir).map_err(SessionError::io(&dir))?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n").map_err(SessionError::io(&ignore))?;
    }
    Ok(())
}

/// The registry of one project.
#[derive(Clone, Debug)]
pub struct Registry {
    dir: PathBuf,
    root: PathBuf,
}

impl Registry {
    /// The registry of the project at `project_root`; nothing is created yet.
    #[must_use]
    pub fn at(project_root: &Path) -> Registry {
        Registry {
            dir: folder(project_root),
            root: project_root.to_path_buf(),
        }
    }

    fn path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    /// Reads session `id`. A file that fails to read or parse is read once more, as a writer may
    /// be replacing it.
    ///
    /// # Errors
    ///
    /// [`SessionError::NotFound`] when there is no such file; [`SessionError::Registry`] naming
    /// the file when it cannot be parsed; [`SessionError::Io`] otherwise.
    pub fn read(&self, id: &str) -> Result<SessionFile, SessionError> {
        match read_json(&self.path_of(id)) {
            Err(SessionError::NotFound { .. }) => Err(SessionError::NotFound { id: id.to_owned() }),
            Err(SessionError::Registry { .. } | SessionError::Io { .. }) => {
                std::thread::sleep(RETRY_PAUSE);
                match read_json(&self.path_of(id)) {
                    Err(SessionError::NotFound { .. }) => {
                        Err(SessionError::NotFound { id: id.to_owned() })
                    }
                    other => other,
                }
            }
            other => other,
        }
    }

    /// Writes the session file whole (a temporary file in the folder, then `persist`). Writes
    /// the folder's `.gitignore` first when it is missing.
    ///
    /// # Errors
    ///
    /// [`SessionError::Io`] when the folder or a file cannot be used.
    pub fn write(&self, file: &SessionFile) -> Result<(), SessionError> {
        self.replace(&self.path_of(&file.id), file)
    }

    /// Deletes the registry file of session `id`. The lock file stays: it is never deleted
    /// while it may be held.
    ///
    /// # Errors
    ///
    /// [`SessionError::NotFound`] when there is no such file; [`SessionError::Io`] otherwise.
    pub fn remove(&self, id: &str) -> Result<(), SessionError> {
        let path = self.path_of(id);
        std::fs::remove_file(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                SessionError::NotFound { id: id.to_owned() }
            } else {
                SessionError::Io {
                    path,
                    source: error,
                }
            }
        })
    }

    /// Every session file, by id, each as its own result so that one unreadable file does not
    /// hide the others. An empty list when the folder does not exist.
    ///
    /// # Errors
    ///
    /// [`SessionError::Io`] when the folder cannot be listed.
    pub fn all(&self) -> Result<Vec<Result<SessionFile, SessionError>>, SessionError> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(SessionError::Io {
                    path: self.dir.clone(),
                    source,
                });
            }
        };
        let mut ids = Vec::new();
        for entry in entries {
            let path = entry.map_err(SessionError::io(&self.dir))?.path();
            if path.extension().is_some_and(|e| e == "json")
                && path.file_name().is_some_and(|n| n != HIGH_WATER)
                && let Some(stem) = path.file_stem()
            {
                ids.push(stem.to_string_lossy().into_owned());
            }
        }
        ids.sort();
        Ok(ids.iter().map(|id| self.read(id)).collect())
    }

    /// The high-water mark `ids.json`: per prefix, the highest number ever reserved, and under
    /// the key `s` the highest session number ever opened. Empty when the file does not exist.
    ///
    /// # Errors
    ///
    /// [`SessionError::Registry`] naming the file when it cannot be parsed;
    /// [`SessionError::Io`] otherwise.
    pub fn high_water(&self) -> Result<BTreeMap<String, u64>, SessionError> {
        match read_json(&self.dir.join(HIGH_WATER)) {
            Err(SessionError::NotFound { .. }) => Ok(BTreeMap::new()),
            other => other,
        }
    }

    /// Raises the mark of `prefix` to `to`; a lower value changes nothing. The caller holds the
    /// repo lock.
    ///
    /// # Errors
    ///
    /// As [`Registry::high_water`], and [`SessionError::Io`] when the file cannot be written.
    pub fn raise_high_water(&self, prefix: &str, to: u64) -> Result<(), SessionError> {
        let mut water = self.high_water()?;
        if water.get(prefix).is_some_and(|mark| *mark >= to) {
            return Ok(());
        }
        water.insert(prefix.to_owned(), to);
        self.replace(&self.dir.join(HIGH_WATER), &water)
    }

    /// Writes `value` as JSON (with a final LF) over `path` through a temporary file.
    fn replace(&self, path: &Path, value: &impl Serialize) -> Result<(), SessionError> {
        ensure_folder(&self.root)?;
        let mut text = serde_json::to_string_pretty(value).map_err(|e| SessionError::Registry {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        text.push('\n');
        let mut temp =
            tempfile::NamedTempFile::new_in(&self.dir).map_err(SessionError::io(&self.dir))?;
        temp.write_all(text.as_bytes())
            .map_err(SessionError::io(temp.path()))?;
        temp.persist(path).map_err(|e| SessionError::Io {
            path: path.to_path_buf(),
            source: e.error,
        })?;
        Ok(())
    }
}

/// Reads and parses the JSON file `path`; a missing file is [`SessionError::NotFound`] with an
/// empty id, which the callers replace.
fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, SessionError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(SessionError::NotFound { id: String::new() });
        }
        Err(source) => {
            return Err(SessionError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    serde_json::from_str(&text).map_err(|e| SessionError::Registry {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}
