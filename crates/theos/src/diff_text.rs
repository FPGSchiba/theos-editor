//! The text form of `theos review show`: per file a header, the field diff lines and the word
//! diff in `git diff --word-diff` style (`[-old-]{+new+}`), then the findings of the merged
//! result. It reads the same views the JSON prints, so both say the same.

use std::io::{self, Write};

use theos_studio::review::{MergedResult, Shown};
use theos_studio::views::review::{
    DiffKind, DiffView, FieldChangeKind, FieldChangeView, WordKind, WordView,
};

use crate::output;

/// Writes `shown` to `out`; a wait or a conflict is a note on `err` instead of the findings.
///
/// # Errors
///
/// Fails when `out` or `err` cannot be written.
pub(crate) fn write_shown(
    out: &mut impl Write,
    err: &mut impl Write,
    shown: &Shown,
) -> io::Result<()> {
    let entry = &shown.entry;
    writeln!(
        out,
        "{}  {}  {}  {}",
        entry.id,
        entry.significance.word(),
        entry.state.word(),
        entry.summary
    )?;
    for (path, diff) in &shown.files {
        let id = entry
            .records
            .iter()
            .find(|record| &record.path == path)
            .and_then(|record| record.id.as_deref())
            .unwrap_or(path);
        writeln!(out, "{path} ({id})")?;
        write_diff(out, &DiffView::new(diff))?;
    }
    match &shown.merged {
        MergedResult::Findings(check) => output::findings(out, &check.findings),
        MergedResult::Waiting(records) => writeln!(
            err,
            "approval waits: uncommitted edits to {}; commit or discard them, then approve again",
            records.join(", ")
        ),
        MergedResult::Conflict(records) => writeln!(
            err,
            "conflict: the proposal conflicts with the human's branch in {}",
            records.join(", ")
        ),
        MergedResult::AlreadyApplied => writeln!(
            err,
            "already applied: the human's branch holds the changes of this entry"
        ),
    }
}

fn write_diff(out: &mut impl Write, diff: &DiffView) -> io::Result<()> {
    if diff.kind == DiffKind::Binary {
        return writeln!(out, "  binary file");
    }
    if diff.layout_only {
        writeln!(out, "  layout change only")?;
    }
    for field in &diff.fields {
        writeln!(out, "  {}", field_line(field))?;
    }
    if !diff.front_words.is_empty() {
        writeln!(out, "  front matter: {}", word_line(&diff.front_words))?;
    }
    if diff.words.iter().any(|word| word.op != WordKind::Equal) {
        writeln!(out, "  {}", word_line(&diff.words))?;
    }
    Ok(())
}

/// `+ key: new`, `- key: old` or `~ key: old -> new`, with the items of a list.
fn field_line(field: &FieldChangeView) -> String {
    let old = field.old.as_deref().unwrap_or_default();
    let new = field.new.as_deref().unwrap_or_default();
    match field.change {
        FieldChangeKind::Added => format!("+ {}: {new}", field.key),
        FieldChangeKind::Removed => format!("- {}: {old}", field.key),
        FieldChangeKind::Changed if field.added.is_empty() && field.removed.is_empty() => {
            format!("~ {}: {old} -> {new}", field.key)
        }
        FieldChangeKind::Changed => format!(
            "~ {}: {old} -> {new}  (+{}; -{})",
            field.key,
            field.added.join(", "),
            field.removed.join(", ")
        ),
    }
}

/// The runs joined by single spaces, a deleted run as `[-words-]` and an added one as `{+words+}`.
fn word_line(words: &[WordView]) -> String {
    let runs: Vec<String> = words
        .iter()
        .map(|run| match run.op {
            WordKind::Delete => format!("[-{}-]", run.text),
            WordKind::Insert => format!("{{+{}+}}", run.text),
            WordKind::Equal => run.text.clone(),
        })
        .collect();
    runs.join(" ")
}
