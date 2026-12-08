//! Adding and resolving notes on a concept or map record (P09 §5.9).
//!
//! The text functions build the record's new text from P02's parsed notes and spans; they never
//! scan Markdown themselves. The human wrappers run the result as one P06 `Write` based on the
//! bytes just read.

use theos_content::yaml::Value;
use theos_content::{BlockKind, CalloutTitle, Note, NoteState, Record, decode};

use super::GenError;
use crate::command::{Base, Write};
use crate::error::StudioError;
use crate::workspace::Workspace;

/// How a note is closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// `resolved by [[<version id>]]`; the version must be a version of the record.
    ResolvedBy(String),
    /// `dropped`.
    Dropped,
}

/// The record's text with the note added: the new text and the note's id.
///
/// # Errors
/// [`GenError::Refused`] for an empty text or a record that does not parse.
pub fn add_note_text(
    record_text: &str,
    text: &str,
    about: Option<&str>,
) -> Result<(String, String), GenError> {
    let record = parse(record_text)?;
    let eol = if record_text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lines: Vec<&str> = text.trim().lines().map(str::trim_end).collect();
    if lines.is_empty() {
        return Err(GenError::Refused("a note needs a text".into()));
    }
    let number = notes(&record).map(|note| note.number).max().unwrap_or(0) + 1;
    let id = format!("n{number}");
    let title = match about {
        Some(version) => format!("> [!note] {id} · [[{version}]] · open"),
        None => format!("> [!note] {id} · open"),
    };
    let mut callout = vec![title];
    callout.extend(lines.iter().map(|line| {
        if line.is_empty() {
            ">".to_owned()
        } else {
            format!("> {line}")
        }
    }));

    let (lo, hi, heading_found) = notes_section(&record);
    let end = content_end(record.text(), lo, hi);
    let at = OffsetMap::new(record_text).original(end);
    let (before, after) = record_text.split_at(at);
    let mut out = String::from(before);
    if !before.ends_with('\n') {
        out.push_str(eol);
    }
    // A body without any content has no line to separate the section from.
    if end != record.body_span().start {
        out.push_str(eol);
    }
    if !heading_found {
        out.push_str("## Notes");
        out.push_str(eol);
        out.push_str(eol);
    }
    for line in &callout {
        out.push_str(line);
        out.push_str(eol);
    }
    out.push_str(after);
    Ok((out, id))
}

/// The record's text with the open note `note` closed by `resolution`; only the state's bytes
/// change.
///
/// # Errors
/// [`GenError::Refused`] when the record has no such note, the note is not `open`, or the version
/// is not a version of the record.
pub fn resolve_note_text(
    record_text: &str,
    note: &str,
    resolution: &Resolution,
) -> Result<String, GenError> {
    let record = parse(record_text)?;
    let found = notes(&record)
        .find(|candidate| candidate.id.text == note)
        .ok_or_else(|| GenError::Refused(format!("no note {note}")))?;
    if found.state != NoteState::Open {
        return Err(GenError::Refused(format!(
            "note {note} is {}; only an open note can be resolved",
            found.state.spelling()
        )));
    }
    let state = match resolution {
        Resolution::Dropped => "dropped".to_owned(),
        Resolution::ResolvedBy(version) => {
            check_version(&record, version)?;
            format!("resolved by [[{version}]]")
        }
    };
    let map = OffsetMap::new(record_text);
    let span = found.state_span;
    let mut out = String::from(&record_text[..map.original(span.start)]);
    out.push_str(&state);
    out.push_str(&record_text[map.original(span.end)..]);
    Ok(out)
}

/// Adds a note to `record` as one `Write`; returns the note's id.
///
/// # Errors
/// [`StudioError::UnknownRecord`], and the refusals of [`add_note_text`] and of the write.
pub fn add_note(
    workspace: &mut Workspace,
    record: &str,
    text: &str,
    about: Option<&str>,
) -> Result<String, StudioError> {
    let (path, record_text, base) = read(workspace, record)?;
    let (new_text, id) = add_note_text(&record_text, text, about).map_err(|e| refused(&e))?;
    workspace.run(&Write {
        path,
        base,
        text: new_text,
    })?;
    Ok(id)
}

/// Resolves a note of `record` as one `Write`.
///
/// # Errors
/// As [`add_note`]; a version that is not in the workspace's index is refused too.
pub fn resolve_note(
    workspace: &mut Workspace,
    record: &str,
    note: &str,
    resolution: &Resolution,
) -> Result<(), StudioError> {
    if let Resolution::ResolvedBy(version) = resolution
        && workspace.index().record(version)?.is_empty()
    {
        return Err(StudioError::UnknownRecord {
            what: version.clone(),
        });
    }
    let (path, record_text, base) = read(workspace, record)?;
    let new_text = resolve_note_text(&record_text, note, resolution).map_err(|e| refused(&e))?;
    workspace.run(&Write {
        path,
        base,
        text: new_text,
    })?;
    Ok(())
}

fn refused(error: &GenError) -> StudioError {
    StudioError::Generate {
        message: error.to_string(),
    }
}

/// The path, text and base of the record `id` as the workspace holds it now.
fn read(workspace: &Workspace, id: &str) -> Result<(String, String, Base), StudioError> {
    let unknown = || StudioError::UnknownRecord {
        what: id.to_owned(),
    };
    let summary = workspace
        .index()
        .record(id)?
        .into_iter()
        .next()
        .ok_or_else(unknown)?;
    let (bytes, base) = workspace.read(&summary.path)?.ok_or_else(unknown)?;
    let text = decode(&bytes)
        .map_err(|source| StudioError::Read {
            path: summary.path.clone().into(),
            source,
        })?
        .to_owned();
    Ok((summary.path, text, base))
}

fn parse(text: &str) -> Result<Record, GenError> {
    Record::parse(text).map_err(|e| GenError::Refused(format!("the record does not parse: {e}")))
}

/// The record's notes in document order.
fn notes(record: &Record) -> impl Iterator<Item = &Note> {
    record
        .body()
        .callouts()
        .iter()
        .filter_map(|callout| match &callout.title {
            Some(CalloutTitle::Note(note)) => Some(note),
            _ => None,
        })
}

/// The bytes (in P02's LF text) of the `## Notes` section and whether its heading exists;
/// without one, the whole body.
fn notes_section(record: &Record) -> (usize, usize, bool) {
    let text = record.text();
    let body = record.body();
    let blocks = body.blocks();
    let heading = blocks.iter().position(|block| {
        block.kind == BlockKind::Heading(2)
            && text[block.span.start..block.span.end]
                .trim()
                .trim_start_matches('#')
                .trim()
                == "Notes"
    });
    let Some(first) = heading else {
        return (body.span().start, body.span().end, false);
    };
    let end = blocks[first + 1..]
        .iter()
        .find(|block| matches!(block.kind, BlockKind::Heading(level) if level <= 2))
        .map_or(body.span().end, |block| block.span.start);
    (blocks[first].span.start, end, true)
}

/// Where the content of `lo..hi` ends: after the line end of its last non-blank line.
fn content_end(text: &str, lo: usize, hi: usize) -> usize {
    let trimmed = lo + text[lo..hi].trim_end().len();
    match text[trimmed..hi].find('\n') {
        Some(newline) => trimmed + newline + 1,
        None => trimmed,
    }
}

/// `version` must be `<record id>-v<N>`.
fn check_version(record: &Record, version: &str) -> Result<(), GenError> {
    let id = record
        .front_matter()
        .ok()
        .and_then(|front| front.get("id"))
        .and_then(|field| match &field.value {
            Value::Scalar(scalar) => Some(scalar.as_text().to_owned()),
            _ => None,
        })
        .ok_or_else(|| GenError::Refused("the record has no id".into()))?;
    let number = version
        .strip_prefix(&id)
        .and_then(|rest| rest.strip_prefix("-v"));
    if number.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
        Ok(())
    } else {
        Err(GenError::Refused(format!(
            "{version} is not a version of {id}"
        )))
    }
}

/// Maps offsets of the LF text P02 parses to offsets of the original text, whose `\r\n` and
/// lone `\r` line ends P02 turned into `\n`.
struct OffsetMap {
    original: Vec<usize>,
}

impl OffsetMap {
    fn new(text: &str) -> OffsetMap {
        let bytes = text.as_bytes();
        let mut original = Vec::with_capacity(bytes.len() + 1);
        let mut i = 0;
        while i < bytes.len() {
            original.push(i);
            if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            i += 1;
        }
        original.push(bytes.len());
        OffsetMap { original }
    }

    fn original(&self, lf_offset: usize) -> usize {
        self.original[lf_offset.min(self.original.len() - 1)]
    }
}

#[cfg(test)]
mod tests;
