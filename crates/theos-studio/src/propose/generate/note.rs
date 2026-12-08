//! `note_add` and `note_resolve` (P09 §5.9, §5.10): a note added to or closed on a record, each
//! one `edit` of the record's text as `generate::notes` builds it, read in the session's worktree
//! after the catch-up.

use schemars::JsonSchema;
use serde::Deserialize;
use theos_content::{Record, decode};
use theos_vcs::Git;

use super::text_change::text_change;
use crate::generate::GenError;
use crate::generate::notes::{Resolution, add_note_text, resolve_note_text};
use crate::propose::run::{Proposed, propose_built};
use crate::propose::step_command::record_path;
use crate::propose::{ProposeError, Step};
use crate::session::Session;

/// A new note as an agent sends it.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NoteAddRequest {
    /// The `map` or `concept` record.
    pub record: String,
    /// The note's text; its lines become the callout's lines.
    pub text: String,
    /// The version of the record the note is about (`<record>-v<N>`); absent for the record.
    pub about: Option<String>,
    /// The commit's subject; the review list shows it.
    pub summary: String,
}

/// A closed note as an agent sends it: exactly one of `resolved_by` and `dropped`.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NoteResolveRequest {
    /// The record.
    pub record: String,
    /// The open note (`n4`).
    pub note: String,
    /// The version of the record that resolves the note.
    pub resolved_by: Option<String>,
    /// `true` to drop the note instead.
    #[serde(default)]
    pub dropped: bool,
    /// The commit's subject; the review list shows it.
    pub summary: String,
}

impl NoteResolveRequest {
    /// How the note is closed.
    ///
    /// # Errors
    ///
    /// [`ProposeError::Generate`] unless exactly one of `resolved_by` and `dropped` is given.
    pub fn resolution(&self) -> Result<Resolution, ProposeError> {
        match (&self.resolved_by, self.dropped) {
            (Some(version), false) => Ok(Resolution::ResolvedBy(version.clone())),
            (None, true) => Ok(Resolution::Dropped),
            _ => Err(GenError::Refused(
                "give exactly one of `resolved_by` (a version id) and `dropped: true`".to_owned(),
            )
            .into()),
        }
    }
}

/// Proposes the note of `request` as one `edit` of the record, as
/// [`propose`](crate::propose::propose) does, with the tool name `note_add`.
///
/// # Errors
///
/// As [`propose`](crate::propose::propose); [`ProposeError::UnknownRecord`] for a record that is
/// not in the session's worktree; [`ProposeError::Generate`] for an empty text or an `about` that
/// is no version id of the record.
pub fn note_add_propose(
    session: &mut Session,
    git: &Git,
    request: &NoteAddRequest,
) -> Result<Proposed, ProposeError> {
    propose_built(session, git, "note_add", &request.summary, &|session| {
        let text = record_text(session, &request.record)?;
        let (new, _) = add_note_text(&text, &request.text, request.about.as_deref())?;
        Ok(vec![edit(&request.record, &text, &new)])
    })
}

/// Proposes closing the note of `request` as one `edit` of the record, as
/// [`propose`](crate::propose::propose) does, with the tool name `note_resolve`.
///
/// # Errors
///
/// As [`propose`](crate::propose::propose); [`ProposeError::UnknownRecord`] for a record, or a
/// resolving version, that is not in the session's worktree; [`ProposeError::Generate`] unless
/// exactly one of `resolved_by` and `dropped` is given, or when the note is missing, not open, or
/// the version is no version of the record.
pub fn note_resolve_propose(
    session: &mut Session,
    git: &Git,
    request: &NoteResolveRequest,
) -> Result<Proposed, ProposeError> {
    propose_built(session, git, "note_resolve", &request.summary, &|session| {
        let resolution = request.resolution()?;
        if let Resolution::ResolvedBy(version) = &resolution {
            record_path(session.workspace()?, version, 0)?;
        }
        let text = record_text(session, &request.record)?;
        let new = resolve_note_text(&text, &request.note, &resolution)?;
        Ok(vec![edit(&request.record, &text, &new)])
    })
}

/// The `edit` step that turns the record's `text` into `new`.
fn edit(id: &str, text: &str, new: &str) -> Step {
    Step::Edit {
        id: id.to_owned(),
        edits: vec![text_change(text, new)],
    }
}

/// The text of the record `id` in the session's worktree with LF line ends, as the `edit` step
/// reads it.
fn record_text(session: &mut Session, id: &str) -> Result<String, ProposeError> {
    let bad = |message: String| ProposeError::Generate(GenError::Refused(message));
    let workspace = session.workspace()?;
    let path = record_path(workspace, id, 0)?;
    let (bytes, _) = workspace
        .read(&path)
        .map_err(|source| ProposeError::Command { step: 0, source })?
        .ok_or_else(|| ProposeError::UnknownRecord { id: id.to_owned() })?;
    let text = decode(&bytes).map_err(|error| bad(format!("{path}: {error}")))?;
    let record = Record::parse(text).map_err(|error| bad(format!("{path}: {error}")))?;
    Ok(record.text().to_owned())
}
