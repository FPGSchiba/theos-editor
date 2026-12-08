//! The parent's open notes, as a generator receives them.

use theos_content::{CalloutTitle, NoteState};
use theos_gen_protocol::Note;

use super::read_by_id;
use crate::Workspace;
use crate::generate::GenError;

/// The notes of `parent` whose state is `open`, in document order. `about` is the version the
/// note's title links, else the parent's id; `text` is P02's text without title and caption.
pub(super) fn open_notes(workspace: &Workspace, parent: &str) -> Result<Vec<Note>, GenError> {
    let (record, _) = read_by_id(workspace, parent)?;
    Ok(record
        .body()
        .callouts()
        .iter()
        .filter_map(|callout| match &callout.title {
            Some(CalloutTitle::Note(note)) if note.state == NoteState::Open => Some(Note {
                id: note.id.text.clone(),
                about: note
                    .version
                    .as_ref()
                    .map_or_else(|| parent.to_owned(), |link| link.target.clone()),
                text: note.text.clone(),
            }),
            _ => None,
        })
        .collect())
}
