//! The text form of `theos review show`: per file a header, the field diff lines and the word
//! diff in `git diff --word-diff` style (`[-old-]{+new+}`), line by line with only the changed
//! lines and their context, then the findings of the merged result. It reads the same views and
//! diffs the JSON prints, so both say the same.

use std::io::{self, Write};

use theos_content::diff::{RecordDiff, WordDiff};
use theos_studio::diff::FileDiff;

use theos_studio::review::{MergedResult, Shown};
use theos_studio::views::review::{
    DiffKind, DiffView, FieldChangeKind, FieldChangeView, WordKind, WordView,
};

use crate::output;
use crate::word_lines::word_lines;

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
        write_diff(out, &DiffView::new(diff), diff)?;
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

fn write_diff(out: &mut impl Write, diff: &DiffView, file: &FileDiff) -> io::Result<()> {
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
    if let Some((words, old, new)) = body_words(file) {
        for line in word_lines(words, old, new) {
            writeln!(out, "  {line}")?;
        }
    }
    Ok(())
}

/// The word diff of the body (of the whole text for a file that is no record) and the texts its
/// spans point into.
fn body_words(file: &FileDiff) -> Option<(&WordDiff, &str, &str)> {
    match file {
        FileDiff::Record(RecordDiff::Record { old, new, body, .. }) => Some((body, old, new)),
        FileDiff::Record(RecordDiff::Text { old, new, words })
        | FileDiff::Text { old, new, words } => Some((words, old, new)),
        FileDiff::Binary => None,
    }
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

#[cfg(test)]
mod tests {
    use theos_content::diff::words;
    use theos_studio::review::{ContentEntry, EntryRecord, EntryState, Significance};

    use super::*;

    fn view(kind: DiffKind) -> DiffView {
        DiffView {
            kind,
            layout_only: false,
            fields: Vec::new(),
            front_words: Vec::new(),
            words: Vec::new(),
        }
    }

    fn field(change: FieldChangeKind, old: Option<&str>, new: Option<&str>) -> FieldChangeView {
        FieldChangeView {
            key: "tags".to_owned(),
            change,
            old: old.map(str::to_owned),
            new: new.map(str::to_owned),
            added: Vec::new(),
            removed: Vec::new(),
        }
    }

    fn entry(records: Vec<EntryRecord>) -> ContentEntry {
        ContentEntry {
            id: "s-0001.1".to_owned(),
            session: "s-0001".to_owned(),
            commit: "abc".to_owned(),
            summary: "Synthetic summary".to_owned(),
            significance: Significance::Low,
            records,
            state: EntryState::Pending,
        }
    }

    fn shown(merged: MergedResult, files: Vec<(String, FileDiff)>) -> Shown {
        Shown {
            entry: entry(Vec::new()),
            files,
            merged,
        }
    }

    fn text_of(shown: &Shown) -> (String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        write_shown(&mut out, &mut err, shown).expect("a vector is written");
        (
            String::from_utf8(out).expect("utf-8"),
            String::from_utf8(err).expect("utf-8"),
        )
    }

    #[test]
    fn field_lines_name_each_kind_of_change() {
        let added = field(FieldChangeKind::Added, None, Some("a"));
        let removed = field(FieldChangeKind::Removed, Some("b"), None);
        let changed = field(FieldChangeKind::Changed, Some("x"), Some("y"));
        let mut list = field(FieldChangeKind::Changed, Some("[a]"), Some("[b]"));
        list.added = vec!["b".to_owned(), "c".to_owned()];
        list.removed = vec!["a".to_owned()];

        assert_eq!(field_line(&added), "+ tags: a");
        assert_eq!(field_line(&removed), "- tags: b");
        assert_eq!(field_line(&changed), "~ tags: x -> y");
        assert_eq!(field_line(&list), "~ tags: [a] -> [b]  (+b, c; -a)");
    }

    #[test]
    fn word_line_marks_deleted_and_added_runs() {
        let diff = words("old keep", "new keep");
        let runs = DiffView::new(&FileDiff::Text {
            old: "old keep".to_owned(),
            new: "new keep".to_owned(),
            words: diff,
        })
        .words;

        assert_eq!(word_line(&runs), "[-old-] {+new+} keep");
    }

    #[test]
    fn a_binary_file_says_so() -> io::Result<()> {
        let mut out = Vec::new();
        write_diff(&mut out, &view(DiffKind::Binary), &FileDiff::Binary)?;
        assert_eq!(String::from_utf8_lossy(&out), "  binary file\n");
        Ok(())
    }

    #[test]
    fn a_diff_writes_layout_fields_front_words_and_body_lines() -> io::Result<()> {
        let mut diff = view(DiffKind::Text);
        diff.layout_only = true;
        diff.fields = vec![field(FieldChangeKind::Added, None, Some("a"))];
        diff.front_words = vec![WordView {
            op: WordKind::Insert,
            text: "x".to_owned(),
        }];
        let file = FileDiff::Text {
            old: "one old\n".to_owned(),
            new: "one new\n".to_owned(),
            words: words("one old\n", "one new\n"),
        };
        let mut out = Vec::new();

        write_diff(&mut out, &diff, &file)?;

        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("  layout change only\n"), "{text}");
        assert!(text.contains("  + tags: a\n"), "{text}");
        assert!(text.contains("  front matter: {+x+}\n"), "{text}");
        assert!(text.contains("  one [-old-] {+new+}\n"), "{text}");
        Ok(())
    }

    #[test]
    fn a_non_record_text_has_body_words_and_a_binary_has_none() {
        let text = FileDiff::Record(RecordDiff::Text {
            old: "a".to_owned(),
            new: "b".to_owned(),
            words: words("a", "b"),
        });
        assert!(body_words(&text).is_some());
        assert!(body_words(&FileDiff::Binary).is_none());
    }

    #[test]
    fn the_merged_notes_go_to_the_error_stream() {
        let waiting = text_of(&shown(
            MergedResult::Waiting(vec!["T-001".to_owned(), "T-002".to_owned()]),
            Vec::new(),
        ));
        let conflict = text_of(&shown(
            MergedResult::Conflict(vec!["T-001".to_owned()]),
            Vec::new(),
        ));
        let applied = text_of(&shown(MergedResult::AlreadyApplied, Vec::new()));

        assert!(
            waiting
                .0
                .starts_with("s-0001.1  low  pending  Synthetic summary")
        );
        assert!(
            waiting.1.contains("uncommitted edits to T-001, T-002"),
            "{}",
            waiting.1
        );
        assert!(
            conflict.1.contains("conflict: the proposal conflicts"),
            "{}",
            conflict.1
        );
        assert!(applied.1.contains("already applied"), "{}", applied.1);
    }

    #[test]
    fn a_file_is_named_by_its_record_id_or_its_path() {
        let mut shown = shown(
            MergedResult::AlreadyApplied,
            vec![
                ("lore/a.md".to_owned(), FileDiff::Binary),
                ("notes.bin".to_owned(), FileDiff::Binary),
            ],
        );
        shown.entry.records = vec![EntryRecord {
            id: Some("a".to_owned()),
            path: "lore/a.md".to_owned(),
            change: "added".to_owned(),
            kind: None,
            title: None,
            status: None,
        }];

        let (out, _) = text_of(&shown);

        assert!(out.contains("lore/a.md (a)\n  binary file\n"), "{out}");
        assert!(
            out.contains("notes.bin (notes.bin)\n  binary file\n"),
            "{out}"
        );
    }
}
