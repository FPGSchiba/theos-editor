//! The manuscript editor's commands: open a record file, check a draft, suggest links, patch
//! fields, save, undo, redo and merge. Each is a thin map onto `theos_studio::draft`; the studio
//! decides what a draft means, these commands move it across the IPC.

use std::sync::{Mutex, TryLockError};
use std::time::Instant;

use tauri::State;
use theos_content::IndexError;
use theos_studio::draft;
use theos_studio::{Base, StudioError, Workspace};

use super::codex::with_workspace;
use super::error::IpcError;
use super::logged;
use super::record_views::{
    DraftView, MergedView, OpenedView, PatchOpView, SavedView, SuggestView, UndoneView,
};
use crate::app_state::{AppState, lock};

/// How many suggestions a `[[` lists at most.
const SUGGEST_LIMIT: u32 = 20;

/// Runs `change` on the open project, which it may change.
fn with_workspace_mut<T>(
    state: &AppState,
    change: impl FnOnce(&mut Workspace) -> Result<T, IpcError>,
) -> Result<T, IpcError> {
    let mut guard = lock(&state.workspace);
    change(guard.as_mut().ok_or(IpcError::NoProject)?)
}

/// Reads the record file `path` as LF text with the base a save hands back.
///
/// # Errors
///
/// [`IpcError::NoProject`] without an open project, [`IpcError::Io`] when the file cannot be
/// read.
#[tauri::command]
#[specta::specta]
pub async fn record_open(state: State<'_, AppState>, path: String) -> Result<OpenedView, IpcError> {
    let started = Instant::now();
    let result = with_workspace(&state, |ws| Ok(draft::open(ws, &path)?.into()));
    logged("record_open", started, result)
}

/// Checks the unsaved `text` of the record at `path`. `null` when the project is busy with
/// another command or its index is held by another program: the editor asks again after the next
/// change (spec ruling 8).
///
/// # Errors
///
/// [`IpcError::NoProject`] without an open project, else as the index fails.
#[tauri::command]
#[specta::specta]
pub async fn record_draft(
    state: State<'_, AppState>,
    path: String,
    text: String,
) -> Result<Option<DraftView>, IpcError> {
    let started = Instant::now();
    let result = draft_unless_busy(&state.workspace, &path, &text);
    logged("record_draft", started, result)
}

/// Checks a draft on the project in `workspace` unless another command holds it, or the index is
/// busy: then `None`, so a check never waits behind a save or a sync.
///
/// # Errors
///
/// [`IpcError::NoProject`] when no project is open, else as the check fails.
pub fn draft_unless_busy(
    workspace: &Mutex<Option<Workspace>>,
    path: &str,
    text: &str,
) -> Result<Option<DraftView>, IpcError> {
    let mut guard = match workspace.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        Err(TryLockError::WouldBlock) => {
            tracing::debug!(path, "workspace busy; draft check skipped");
            return Ok(None);
        }
    };
    let workspace = guard.as_mut().ok_or(IpcError::NoProject)?;
    match draft::check(workspace, path, text) {
        Ok(draft) => Ok(Some(draft.into())),
        Err(StudioError::Index(IndexError::Contended { .. } | IndexError::Busy { .. })) => {
            tracing::debug!(path, "index busy; draft check skipped");
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// The records a `[[` at `offset` (UTF-16 code units of `text`) may name after the typed `query`.
///
/// # Errors
///
/// [`IpcError::NoProject`] without an open project, else as the offset or the index fails.
#[tauri::command]
#[specta::specta]
pub async fn record_suggest(
    state: State<'_, AppState>,
    path: String,
    text: String,
    offset: u32,
    query: String,
) -> Result<SuggestView, IpcError> {
    let started = Instant::now();
    let result = with_workspace(&state, |ws| {
        Ok(draft::suggest(ws, &path, &text, offset, &query, SUGGEST_LIMIT)?.into())
    });
    logged("record_suggest", started, result)
}

/// Applies front-matter changes to `text` and returns the new text; nothing is written.
///
/// # Errors
///
/// [`IpcError::NoProject`] without an open project, [`IpcError::Patch`] when an op does not
/// apply.
#[tauri::command]
#[specta::specta]
pub async fn record_patch(
    state: State<'_, AppState>,
    path: String,
    text: String,
    ops: Vec<PatchOpView>,
) -> Result<String, IpcError> {
    let started = Instant::now();
    let result = with_workspace(&state, |ws| {
        let ops: Vec<_> = ops.into_iter().map(Into::into).collect();
        Ok(draft::patch(ws, &path, &text, &ops)?)
    });
    logged("record_patch", started, result)
}

/// Saves `text` as the record `path`, which the editor read with `base`.
///
/// # Errors
///
/// [`IpcError::Stale`] when the file changed since `base`, [`IpcError::Rejected`] when the text
/// introduces errors, [`IpcError::Deleted`] when the file is gone.
#[tauri::command]
#[specta::specta]
pub async fn record_save(
    state: State<'_, AppState>,
    path: String,
    base: String,
    text: String,
) -> Result<SavedView, IpcError> {
    let started = Instant::now();
    let result = with_workspace_mut(&state, |ws| {
        Ok(draft::save(ws, &path, &Base::from_hex(base), &text)?.into())
    });
    logged("record_save", started, result)
}

/// Takes back the newest command that changed the record `path`.
///
/// # Errors
///
/// [`IpcError::NothingToUndo`], [`IpcError::Changed`] when the file changed after that command.
#[tauri::command]
#[specta::specta]
pub async fn record_undo(state: State<'_, AppState>, path: String) -> Result<UndoneView, IpcError> {
    let started = Instant::now();
    let result = with_workspace_mut(&state, |ws| Ok(draft::undo(ws, &path)?.into()));
    logged("record_undo", started, result)
}

/// Applies the command most recently taken back for the record `path` again.
///
/// # Errors
///
/// [`IpcError::NothingToRedo`], [`IpcError::Changed`] when the file changed after the undo.
#[tauri::command]
#[specta::specta]
pub async fn record_redo(state: State<'_, AppState>, path: String) -> Result<UndoneView, IpcError> {
    let started = Instant::now();
    let result = with_workspace_mut(&state, |ws| Ok(draft::redo(ws, &path)?.into()));
    logged("record_redo", started, result)
}

/// Merges a dirty tab (`mine`) with the file on disk (`theirs`), which both changed `base`.
///
/// # Errors
///
/// [`IpcError::Index`] when git is missing or `git merge-file` fails.
#[tauri::command]
#[specta::specta]
pub async fn record_merge(
    base: String,
    mine: String,
    theirs: String,
) -> Result<MergedView, IpcError> {
    let started = Instant::now();
    let result = draft::merge(&base, &mine, &theirs)
        .map(MergedView::from)
        .map_err(IpcError::from);
    logged("record_merge", started, result)
}
