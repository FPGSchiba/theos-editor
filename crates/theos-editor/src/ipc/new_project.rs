//! New project and adopt a folder: the commands of the New project panel (spec §5.9). Each
//! maps onto `theos_studio::new_project` and then opens the project like `project_open`.

use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::State;
use theos_studio::new_project::{self, NewProject, Start};

use super::error::IpcError;
use super::logged;
use super::project::{ProjectView, open};
use super::start::theos_program;
use crate::app_state::AppState;
use crate::watching::Notifier;

/// What a new project starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StartKind {
    /// Only the manifest files.
    Empty,
    /// The manifest files and the Tower skeleton's folders.
    Skeleton,
}

/// The form of the New project panel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct NewProjectSpec {
    /// The project name, also the folder name below the location.
    pub name: String,
    /// The kind; only `content` is built.
    pub kind: String,
    /// The parts to enable.
    pub parts: Vec<String>,
    /// What to start with.
    pub start: StartKind,
    /// Whether to make a repository with a first commit.
    pub git: bool,
    /// A remote URL, added as `origin`.
    pub remote: Option<String>,
}

impl From<NewProjectSpec> for NewProject {
    fn from(spec: NewProjectSpec) -> NewProject {
        NewProject {
            name: spec.name,
            kind: spec.kind,
            parts: spec.parts,
            start: match spec.start {
                StartKind::Empty => Start::Empty,
                StartKind::Skeleton => Start::Skeleton,
            },
            git: spec.git,
            remote: spec.remote.filter(|url| !url.trim().is_empty()),
        }
    }
}

/// The answer of `project_create`: the project, now open, and whether git's pre-commit hook was
/// installed in it (it needs git and the `theos` program).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct ProjectCreated {
    /// The new project, open.
    pub project: ProjectView,
    /// Whether the hook was installed.
    pub hook_installed: bool,
}

/// The exact `theos.toml` that [`project_create`] would write for `spec`.
///
/// # Errors
///
/// [`IpcError::NewProject`] when the form is refused.
#[tauri::command]
#[specta::specta]
pub async fn project_manifest(spec: NewProjectSpec) -> Result<String, IpcError> {
    let started = Instant::now();
    let result = new_project::manifest(&spec.into()).map_err(IpcError::from);
    logged("project_manifest", started, result)
}

/// Creates the project `<location>/<spec.name>` and opens it.
///
/// # Errors
///
/// [`IpcError::NewProject`] when the form is refused or writing fails, else as `project_open`.
#[tauri::command]
#[specta::specta]
pub async fn project_create(
    state: State<'_, AppState>,
    notifier: State<'_, Notifier>,
    location: String,
    spec: NewProjectSpec,
) -> Result<ProjectCreated, IpcError> {
    let started = Instant::now();
    let result = create(&state, &notifier, Path::new(&location), &spec.into());
    logged("project_create", started, result)
}

fn create(
    state: &AppState,
    notifier: &Notifier,
    location: &Path,
    spec: &NewProject,
) -> Result<ProjectCreated, IpcError> {
    let created = new_project::create(location, spec, theos_program().as_deref())?;
    let project = open(state, notifier, &created.root)?;
    Ok(ProjectCreated {
        project,
        hook_installed: created.hook,
    })
}

/// Adopts the folder as a project, which writes only the files a project needs and never
/// changes an existing one, and opens it. A folder that has a `theos.toml` just opens.
///
/// # Errors
///
/// [`IpcError::NewProject`] when adopting fails, else as `project_open`.
#[tauri::command]
#[specta::specta]
pub async fn project_adopt(
    state: State<'_, AppState>,
    notifier: State<'_, Notifier>,
    folder: String,
    name: String,
    parts: Vec<String>,
) -> Result<ProjectView, IpcError> {
    let started = Instant::now();
    let result = adopt(&state, &notifier, Path::new(&folder), &name, &parts);
    logged("project_adopt", started, result)
}

fn adopt(
    state: &AppState,
    notifier: &Notifier,
    folder: &Path,
    name: &str,
    parts: &[String],
) -> Result<ProjectView, IpcError> {
    new_project::adopt(folder, name, parts)?;
    open(state, notifier, folder)
}
