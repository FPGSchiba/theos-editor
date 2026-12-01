//! The state file: what the app remembers between runs, `editor-state.json` in the data folder.
//!
//! It is app state, not a setting: the settings layers (P14) stay untouched (P11 ruling 8). It is
//! the only file the app writes.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The name of the state file in the data folder.
pub const FILE_NAME: &str = "editor-state.json";

/// The data folder: the platform's data folder joined with `theos`. `None` when the platform
/// has no data folder.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("theos"))
}

/// How many unpinned projects the recent list keeps.
pub const RECENT_MAX: usize = 20;

/// A project opened before, as Start lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    /// The project folder, in the form of [`canonical`].
    pub path: PathBuf,
    /// The project's name when it was opened.
    pub name: String,
    /// `[project] kind` when it was opened.
    #[serde(default)]
    pub kind: Option<String>,
    /// How many records the index held when it was opened.
    #[serde(default)]
    pub records: u32,
    /// When it was opened, in seconds since the Unix epoch.
    #[serde(default)]
    pub opened_at: u64,
}

/// What the state file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorState {
    /// The folder of the project opened last; it is `recent[0].path` after every open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_project: Option<PathBuf>,
    /// The projects opened, the latest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<Recent>,
    /// The pinned project folders, in the form of [`canonical`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<PathBuf>,
}

/// `path` as the state compares and stores it: canonical, without the `\\?\` prefix Windows
/// adds, and the path as given when it cannot be canonicalised (a folder that is gone).
#[must_use]
pub fn canonical(path: &Path) -> PathBuf {
    let Ok(canonical) = std::fs::canonicalize(path) else {
        return path.to_path_buf();
    };
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => canonical,
    }
}

impl EditorState {
    /// Records that `entry`'s project was opened: it moves to the top of `recent` and becomes
    /// `last_project`. Unpinned entries beyond [`RECENT_MAX`] are dropped, pinned ones never.
    pub fn opened(&mut self, entry: Recent) {
        let path = canonical(&entry.path);
        self.seen(entry);
        self.last_project = Some(path);
    }

    /// Lists a project that was tried but did not open (a game or tool project): like
    /// [`EditorState::opened`], but `last_project` stays, so a start-up auto-open never hits the
    /// refusal.
    pub fn seen(&mut self, mut entry: Recent) {
        entry.path = canonical(&entry.path);
        self.recent
            .retain(|recent| canonical(&recent.path) != entry.path);
        self.recent.insert(0, entry);
        let pinned: Vec<PathBuf> = self.pinned.iter().map(|path| canonical(path)).collect();
        let mut unpinned = 0;
        self.recent.retain(|recent| {
            if pinned.contains(&canonical(&recent.path)) {
                return true;
            }
            unpinned += 1;
            unpinned <= RECENT_MAX
        });
    }

    /// Pins the project in `path`; pinning twice changes nothing.
    pub fn pin(&mut self, path: &Path) {
        let path = canonical(path);
        if !self.pinned.iter().any(|pinned| canonical(pinned) == path) {
            self.pinned.push(path);
        }
    }

    /// Unpins the project in `path`.
    pub fn unpin(&mut self, path: &Path) {
        let path = canonical(path);
        self.pinned.retain(|pinned| canonical(pinned) != path);
    }

    /// Takes the project in `path` off both lists.
    pub fn remove(&mut self, path: &Path) {
        let path = canonical(path);
        self.unpin(&path);
        self.recent.retain(|recent| canonical(&recent.path) != path);
        // A removed project is not opened again at start-up.
        if self.last_project.as_deref().map(canonical) == Some(path) {
            self.last_project = None;
        }
    }

    /// Empties the recent list; pinned projects stay. The last project goes too, so nothing
    /// cleared is opened again at start-up.
    pub fn clear_recent(&mut self) {
        self.recent.clear();
        self.last_project = None;
    }
}

/// The state file in one data folder, or none at all.
#[derive(Clone, Debug)]
pub struct StateFile {
    folder: Option<PathBuf>,
}

impl StateFile {
    /// The state file in `folder`; with `None`, nothing is read or written.
    #[must_use]
    pub fn in_folder(folder: Option<PathBuf>) -> StateFile {
        StateFile { folder }
    }

    /// The file, when there is a data folder.
    #[must_use]
    pub fn path(&self) -> Option<PathBuf> {
        self.folder.as_deref().map(|folder| folder.join(FILE_NAME))
    }

    /// What the file holds. A missing file is the empty state; an unreadable or damaged one is
    /// too, with a warning, since the state only saves the user a step.
    #[must_use]
    pub fn load(&self) -> EditorState {
        let Some(path) = self.path() else {
            return EditorState::default();
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return EditorState::default();
            }
            Err(error) => {
                tracing::warn!(file = %path.display(), %error, "cannot read the state file");
                return EditorState::default();
            }
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!(file = %path.display(), %error, "the state file is damaged; ignored");
            EditorState::default()
        })
    }

    /// Writes `state`, creating the data folder. It writes a sibling file first and renames it,
    /// so a crash never leaves half a file.
    ///
    /// # Errors
    ///
    /// When the folder or the file cannot be written.
    pub fn save(&self, state: &EditorState) -> std::io::Result<()> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        std::fs::create_dir_all(folder)?;
        let path = folder.join(FILE_NAME);
        let mut text = serde_json::to_string_pretty(state)?;
        text.push('\n');
        let partial = path.with_extension("json.partial");
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn the_folder_is_theos_in_the_platform_data_folder() {
        assert_eq!(folder(), dirs::data_dir().map(|dir| dir.join("theos")));
    }

    #[test]
    fn no_folder_reads_empty_and_writes_nothing() -> TestResult {
        let file = StateFile::in_folder(None);
        assert_eq!(file.path(), None);
        assert_eq!(file.load(), EditorState::default());
        file.save(&EditorState {
            last_project: Some(PathBuf::from("synthetic")),
            ..EditorState::default()
        })?;
        Ok(())
    }

    #[test]
    fn a_missing_file_reads_empty() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = StateFile::in_folder(Some(dir.path().join("missing")));
        assert_eq!(
            file.path(),
            Some(dir.path().join("missing").join(FILE_NAME))
        );
        assert_eq!(file.load(), EditorState::default());
        Ok(())
    }

    #[test]
    fn a_damaged_file_reads_empty() -> TestResult {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join(FILE_NAME), "{ not json")?;
        let file = StateFile::in_folder(Some(dir.path().to_path_buf()));
        assert_eq!(file.load(), EditorState::default());
        Ok(())
    }

    #[test]
    fn an_unreadable_file_reads_empty_and_a_blocked_folder_does_not_save() -> TestResult {
        let dir = tempfile::tempdir()?;
        // A folder where the file should be cannot be read as one.
        std::fs::create_dir(dir.path().join(FILE_NAME))?;
        let file = StateFile::in_folder(Some(dir.path().to_path_buf()));
        assert_eq!(file.load(), EditorState::default());
        // A file where the data folder should be cannot hold the state file.
        let blocked = dir.path().join("synthetic-file");
        std::fs::write(&blocked, "")?;
        let file = StateFile::in_folder(Some(blocked.join("theos")));
        assert!(file.save(&EditorState::default()).is_err());
        Ok(())
    }

    #[test]
    fn saved_state_reads_back_with_lf() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = StateFile::in_folder(Some(dir.path().join("nested")));
        let state = EditorState {
            last_project: Some(PathBuf::from("synthetic project")),
            ..EditorState::default()
        };
        file.save(&state)?;
        assert_eq!(file.load(), state);
        let text = std::fs::read_to_string(dir.path().join("nested").join(FILE_NAME))?;
        assert!(text.ends_with("}\n") && !text.contains('\r'), "{text:?}");
        Ok(())
    }

    fn entry(path: &Path, opened_at: u64) -> Recent {
        Recent {
            path: path.to_path_buf(),
            name: "Synthetic".to_owned(),
            kind: Some("content".to_owned()),
            records: 3,
            opened_at,
        }
    }

    #[test]
    fn open_moves_to_top_and_caps_at_20_unpinned() -> TestResult {
        let dir = tempfile::tempdir()?;
        let mut state = EditorState::default();
        for number in 0..25u64 {
            let folder = dir.path().join(format!("p{number}"));
            std::fs::create_dir(&folder)?;
            state.opened(entry(&folder, number));
        }
        assert_eq!(state.recent.len(), RECENT_MAX);
        assert_eq!(state.recent[0].opened_at, 24);
        // Opening an older one again moves it to the top, without a second entry.
        let again = dir.path().join("p10");
        state.opened(entry(&again, 99));
        assert_eq!(state.recent.len(), RECENT_MAX);
        assert_eq!(state.recent[0].opened_at, 99);
        assert_eq!(
            state.last_project.as_deref(),
            Some(state.recent[0].path.as_path())
        );
        Ok(())
    }

    #[test]
    fn pinned_never_dropped() -> TestResult {
        let dir = tempfile::tempdir()?;
        let first = dir.path().join("first");
        std::fs::create_dir(&first)?;
        let mut state = EditorState::default();
        state.opened(entry(&first, 0));
        state.pin(&first);
        for number in 1..=25u64 {
            let folder = dir.path().join(format!("p{number}"));
            std::fs::create_dir(&folder)?;
            state.opened(entry(&folder, number));
        }
        assert_eq!(state.pinned.len(), 1);
        assert!(
            state.recent.iter().any(|r| r.opened_at == 0),
            "pinned entry kept"
        );
        assert_eq!(state.recent.len(), RECENT_MAX + 1);
        state.unpin(&first);
        assert_eq!(state.pinned, Vec::<PathBuf>::new());
        Ok(())
    }

    // AC: CE-38.1
    #[test]
    fn same_project_two_spellings_one_entry() -> TestResult {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("project");
        std::fs::create_dir(&folder)?;
        let spelled = dir.path().join("project").join("..").join("project");
        let mut state = EditorState::default();
        state.opened(entry(&folder, 1));
        state.opened(entry(&spelled, 2));
        assert_eq!(state.recent.len(), 1);
        state.pin(&folder);
        state.pin(&spelled);
        assert_eq!(state.pinned.len(), 1);
        state.remove(&spelled);
        assert!(state.recent.is_empty() && state.pinned.is_empty());
        Ok(())
    }

    #[test]
    fn clear_recent_keeps_the_pinned_ones() -> TestResult {
        let dir = tempfile::tempdir()?;
        let mut state = EditorState::default();
        state.opened(entry(dir.path(), 1));
        state.pin(dir.path());
        state.clear_recent();
        assert_eq!(state.recent, Vec::<Recent>::new());
        assert_eq!(state.pinned.len(), 1);
        Ok(())
    }

    #[test]
    fn the_canonical_form_has_no_verbatim_prefix() -> TestResult {
        let dir = tempfile::tempdir()?;
        assert!(!canonical(dir.path()).to_string_lossy().starts_with(r"\\?\"));
        assert_eq!(
            canonical(Path::new("synthetic-missing")),
            Path::new("synthetic-missing")
        );
        Ok(())
    }

    #[test]
    fn old_state_file_still_loads() -> TestResult {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join(FILE_NAME), r#"{ "last_project": "old" }"#)?;
        let state = StateFile::in_folder(Some(dir.path().to_path_buf())).load();
        assert_eq!(state.last_project, Some(PathBuf::from("old")));
        assert!(state.recent.is_empty() && state.pinned.is_empty());
        Ok(())
    }

    #[test]
    fn seen_lists_a_project_without_making_it_the_last() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (kept, seen) = (dir.path().join("kept"), dir.path().join("seen"));
        std::fs::create_dir(&kept)?;
        std::fs::create_dir(&seen)?;
        let mut state = EditorState::default();
        state.opened(entry(&kept, 1));
        state.seen(entry(&seen, 2));
        assert_eq!(state.recent[0].opened_at, 2);
        assert_eq!(state.last_project, Some(canonical(&kept)));
        Ok(())
    }

    #[test]
    fn pinned_missing_then_present_not_duplicated() -> TestResult {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("later");
        let spelled = dir.path().join("later").join("..").join("later");
        let mut state = EditorState::default();
        // Pinned while the folder is gone: the raw spelling is stored.
        state.pin(&spelled);
        std::fs::create_dir(&folder)?;
        state.pin(&folder);
        assert_eq!(state.pinned.len(), 1, "{:?}", state.pinned);
        // The pin is still found when the entry is opened and the list is full.
        state.opened(entry(&folder, 0));
        for number in 1..=25u64 {
            let other = dir.path().join(format!("p{number}"));
            std::fs::create_dir(&other)?;
            state.opened(entry(&other, number));
        }
        assert!(state.recent.iter().any(|r| r.opened_at == 0));
        Ok(())
    }

    #[test]
    fn removed_project_is_not_auto_opened() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (one, two) = (dir.path().join("one"), dir.path().join("two"));
        std::fs::create_dir(&one)?;
        std::fs::create_dir(&two)?;
        let mut state = EditorState::default();
        state.opened(entry(&one, 1));
        state.opened(entry(&two, 2));
        state.remove(&one);
        assert_eq!(state.last_project, Some(canonical(&two)), "another stays");
        state.remove(&two);
        assert_eq!(state.last_project, None);
        state.opened(entry(&one, 3));
        state.clear_recent();
        assert_eq!(state.last_project, None);
        Ok(())
    }
}
