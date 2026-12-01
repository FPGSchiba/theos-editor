//! Writes beats (data model §9.4) as text that the beat parser reads back.

use thiserror::Error;

use super::{HEADING_DASH, HEADING_START, SEPARATOR};

#[cfg(test)]
mod tests;

/// A beat to write: its name, its attribute values and its prose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BeatDraft {
    /// The name after the dash of the heading.
    pub name: String,
    /// `at::` record id.
    pub at: Option<String>,
    /// `with::` record ids.
    pub with: Vec<String>,
    /// `says::` record ids.
    pub says: Vec<String>,
    /// `reveals::` record ids.
    pub reveals: Vec<String>,
    /// `when::` bare word.
    pub when: Option<String>,
    /// The prose after the attribute lines; empty writes none.
    pub text: String,
}

/// Why beats cannot be written.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RenderError {
    /// A single-line field holds a line break.
    #[error("beat {beat}: `{field}` must be one line")]
    LineBreak {
        /// The field name.
        field: &'static str,
        /// The 1-based number of the beat.
        beat: usize,
    },
    /// An id is empty or holds whitespace, `[`, `]`, `|` or `#`.
    #[error("beat {beat}: `{id}` is not a record id")]
    BadId {
        /// The id as given.
        id: String,
        /// The 1-based number of the beat.
        beat: usize,
    },
    /// A line of the prose starts with `## `: read back, it would start a new section and
    /// renumber the beats.
    #[error("beat {beat}: the text has a line starting `## `, which would start a new beat")]
    Heading {
        /// The 1-based number of the beat.
        beat: usize,
    },
}

/// Writes the beats as `## Beat <n> — <name>` sections numbered from 1, separated by one blank
/// line; the text ends with one newline.
///
/// # Errors
/// [`RenderError`] when a name or `when` holds a line break, an id is not an id, or the prose
/// has a line starting `## `.
pub fn render_beats(beats: &[BeatDraft]) -> Result<String, RenderError> {
    let sections = beats
        .iter()
        .enumerate()
        .map(|(i, draft)| render_one(draft, i + 1))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(sections.join("\n"))
}

fn render_one(draft: &BeatDraft, beat: usize) -> Result<String, RenderError> {
    single_line("name", &draft.name, beat)?;
    let mut out = String::new();
    push_line(
        &mut out,
        &format!("## {HEADING_START}{beat}{HEADING_DASH}{}", draft.name),
    );
    let at: Vec<String> = draft.at.iter().cloned().collect();
    for (key, ids) in [
        ("at", &at),
        ("with", &draft.with),
        ("says", &draft.says),
        ("reveals", &draft.reveals),
    ] {
        if ids.is_empty() {
            continue;
        }
        let links = ids
            .iter()
            .map(|id| check_id(id, beat).map(|id| format!("[[{id}]]")))
            .collect::<Result<Vec<_>, _>>()?;
        push_line(&mut out, &format!("{key}:: {}", links.join(SEPARATOR)));
    }
    if let Some(when) = &draft.when {
        single_line("when", when, beat)?;
        push_line(&mut out, &format!("when:: {when}"));
    }
    let text = draft.text.trim_end_matches(['\n', '\r']);
    if text.lines().any(|line| line.starts_with("## ")) {
        return Err(RenderError::Heading { beat });
    }
    if !text.is_empty() {
        out.push('\n');
        out.push_str(&text.replace("\r\n", "\n"));
        out.push('\n');
    }
    Ok(out)
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

fn single_line(field: &'static str, value: &str, beat: usize) -> Result<(), RenderError> {
    if value.contains(['\n', '\r']) {
        return Err(RenderError::LineBreak { field, beat });
    }
    Ok(())
}

fn check_id(id: &str, beat: usize) -> Result<&str, RenderError> {
    let bad = id.is_empty() || id.contains(|c: char| c.is_whitespace() || "[]|#".contains(c));
    if bad {
        return Err(RenderError::BadId {
            id: id.to_owned(),
            beat,
        });
    }
    Ok(id)
}
