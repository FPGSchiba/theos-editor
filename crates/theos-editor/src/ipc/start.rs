//! What the Start screen shows and does: the pinned and recent projects, what this machine has,
//! and the program that installs a new project's git hook (spec §5.8).

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::State;
use theos_content::Project;
use theos_studio::parts;
use theos_studio::settings::{generators, resolve};
use theos_studio::user_settings;
use theos_vcs::Git;

use super::timed;
use crate::app_state::{AppState, lock};
use crate::state::{EditorState, Recent, canonical};

/// The kinds that need the engine extension and so do not open (CE-38.4).
pub const ENGINE_KINDS: [&str; 2] = ["game", "tool"];

/// Whether a row can be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum RowState {
    /// The folder is a project that opens.
    Openable,
    /// The folder does not exist or has no `theos.toml`: the row offers Remove, not Open.
    Missing,
    /// A `game` or `tool` project: it shows its tag and "needs the engine extension".
    NeedsEngine,
}

/// One project of the pinned or the recent list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct ProjectRow {
    /// The project folder.
    pub path: String,
    /// The name; the folder's name for a pinned project that was never opened.
    pub name: String,
    /// `[project] kind`, when known.
    pub kind: Option<String>,
    /// How many records the index held at the last open; 0 when never opened.
    pub records: u32,
    /// The last open, in seconds since the Unix epoch (the UI's numbers are 32-bit here, good
    /// until 2106); 0 when never opened.
    pub opened_at: u32,
    /// Whether the row opens.
    pub state: RowState,
}

/// What the machine has, for the "this machine" card of Start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct MachineView {
    /// The version of git, or `null` when git is not found.
    pub git: Option<String>,
    /// The `url` of the first `comfyui` generator of the open project, or `null`.
    pub comfyui: Option<String>,
    /// Whether `llm.endpoint` has a value.
    pub llm: bool,
    /// Whether the engine extension is built in; it is not.
    pub engine: bool,
}

/// A part the New project form lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct PartOption {
    /// The name a project lists in `[parts] enabled`.
    pub id: String,
    /// The label of the part's box: its rail label.
    pub label: String,
    /// Whether the part is on in every project.
    pub always: bool,
}

/// What Start shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct StartView {
    /// The pinned projects, in the order they were pinned.
    pub pinned: Vec<ProjectRow>,
    /// The recent projects that are not pinned, the latest first.
    pub recent: Vec<ProjectRow>,
    /// What the machine has.
    pub machine: MachineView,
    /// The parts a new project can enable, in the registry's order.
    pub parts: Vec<PartOption>,
}

/// The `theos` program that installs the git hook: next to this program when it is there, else
/// the one on the `PATH`.
#[must_use]
pub fn theos_program() -> Option<PathBuf> {
    let name = format!("theos{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|folder| folder.join(&name)))
        .filter(|path| path.is_file());
    beside.or_else(|| which::which("theos").ok())
}

/// The pinned and the recent projects, each checked against the disk, and the machine.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
#[must_use]
pub fn start_view(state: State<'_, AppState>) -> StartView {
    timed("start_view", || view(&state))
}

fn view(state: &AppState) -> StartView {
    let saved = state.state_file.load();
    let pinned = saved
        .pinned
        .iter()
        .map(|path| row(path, recent_of(&saved, path)))
        .collect();
    let recent = saved
        .recent
        .iter()
        .filter(|entry| !is_pinned(&saved, &entry.path))
        .map(|entry| row(&entry.path, Some(entry)))
        .collect();
    StartView {
        pinned,
        recent,
        machine: machine(state),
        parts: part_options(),
    }
}

/// The parts of the content build for the New project form. A part with a rail button is
/// labelled as the rail is; one without (today only `mcp`) is named here.
fn part_options() -> Vec<PartOption> {
    parts::content()
        .into_iter()
        .map(|part| PartOption {
            label: part.rail.map_or_else(
                || match part.id {
                    "mcp" => "MCP server".to_owned(),
                    other => other.to_owned(),
                },
                |rail| rail.label.to_owned(),
            ),
            id: part.id.to_owned(),
            always: part.always,
        })
        .collect()
}

/// Whether `path` is pinned, however either is spelled.
fn is_pinned(saved: &EditorState, path: &Path) -> bool {
    let path = canonical(path);
    saved.pinned.iter().any(|pinned| canonical(pinned) == path)
}

fn recent_of<'a>(saved: &'a EditorState, path: &Path) -> Option<&'a Recent> {
    let path = canonical(path);
    saved
        .recent
        .iter()
        .find(|entry| canonical(&entry.path) == path)
}

/// The row of `path`, from its recent entry when it has one, else from the folder itself.
fn row(path: &Path, entry: Option<&Recent>) -> ProjectRow {
    let kind = match entry {
        Some(entry) => entry.kind.clone(),
        None => Project::open(path)
            .ok()
            .and_then(|project| project.kind().map(str::to_owned)),
    };
    let state = if !path.is_dir() || !path.join("theos.toml").is_file() {
        RowState::Missing
    } else if kind.as_deref().is_some_and(|k| ENGINE_KINDS.contains(&k)) {
        RowState::NeedsEngine
    } else {
        RowState::Openable
    };
    ProjectRow {
        path: path.display().to_string(),
        name: entry.map_or_else(|| folder_name(path), |entry| entry.name.clone()),
        kind,
        records: entry.map_or(0, |entry| entry.records),
        opened_at: entry.map_or(0, |entry| {
            u32::try_from(entry.opened_at).unwrap_or(u32::MAX)
        }),
        state,
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// What the machine has: git, the open project's `ComfyUI` and the `LLM` endpoint of the settings.
fn machine(state: &AppState) -> MachineView {
    let guard = lock(&state.workspace);
    let root = guard.as_ref().map(|workspace| workspace.project().root());
    let layered = resolve::load(user_settings::folder().as_deref(), root).ok();
    let comfyui = guard
        .as_ref()
        .zip(layered.as_ref())
        .and_then(|(workspace, layered)| {
            let project = workspace.project();
            let rows = generators::rows(layered, project.enabled_parts(), Some(project.root()));
            let id = &rows.iter().find(|row| row.adapter == "comfyui")?.id;
            let url = layered
                .project
                .as_ref()?
                .get(&format!("generators.{id}.url"))?;
            url.as_str().map(str::to_owned)
        });
    MachineView {
        git: Git::find().ok().map(|git| git.version().to_string()),
        comfyui,
        llm: layered
            .as_ref()
            .is_some_and(|layered| resolve::get_text(layered, "llm.endpoint").is_some()),
        engine: false,
    }
}

/// Pins the project in `path`.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn project_pin(state: State<'_, AppState>, path: String) {
    change("project_pin", &state, |saved| saved.pin(Path::new(&path)));
}

/// Unpins the project in `path`.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn project_unpin(state: State<'_, AppState>, path: String) {
    change("project_unpin", &state, |saved| {
        saved.unpin(Path::new(&path));
    });
}

/// Takes the project in `path` off the pinned and the recent list. The folder stays.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn recent_remove(state: State<'_, AppState>, path: String) {
    change("recent_remove", &state, |saved| {
        saved.remove(Path::new(&path));
    });
}

/// Empties the recent list; pinned projects stay.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn recent_clear(state: State<'_, AppState>) {
    change("recent_clear", &state, EditorState::clear_recent);
}

/// Times the command and saves the state file after `edit`.
fn change(command: &'static str, state: &AppState, edit: impl FnOnce(&mut EditorState)) {
    timed(command, || save(state, edit));
}

/// Loads the state file, applies `edit` and saves it. A failed save is logged only: the lists
/// are a convenience, like the last project.
pub(crate) fn save(state: &AppState, edit: impl FnOnce(&mut EditorState)) {
    let _cycle = lock(&state.state_cycle);
    let mut saved = state.state_file.load();
    edit(&mut saved);
    if let Err(error) = state.state_file.save(&saved) {
        tracing::warn!(file = ?state.state_file.path(), %error, "cannot write the state file");
    }
}

/// Drops the open project; the window shows Start.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State and AppHandle by value"
)]
pub fn project_close(state: State<'_, AppState>) {
    timed("project_close", || {
        *lock(&state.workspace) = None;
        *lock(&state.last_sync) = None;
    });
}
