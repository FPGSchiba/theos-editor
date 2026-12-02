//! A word diff as lines, as `git diff --word-diff` prints it: the text in its own lines with a
//! deleted run marked `[-words-]` and an added one `{+words+}` (R16), only the changed lines
//! with one line of context on each side, and `…` for the equal lines left out.

use theos_content::diff::{WordDiff, WordOp};

/// How many equal lines are kept on each side of a changed line.
const CONTEXT: usize = 1;

/// The line that stands for equal lines left out.
const ELIDED: &str = "…";

/// The lines of `diff` between `old` and `new` (the texts its spans point into): the changed
/// lines, their context and `…` where lines are left out. Empty when nothing changed.
pub(crate) fn word_lines(diff: &WordDiff, old: &str, new: &str) -> Vec<String> {
    let lines = marked_lines(diff, old, new);
    if !lines.iter().any(|(_, changed)| *changed) {
        return Vec::new();
    }
    let keep: Vec<bool> = (0..lines.len())
        .map(|i| {
            let from = i.saturating_sub(CONTEXT);
            let to = (i + CONTEXT).min(lines.len() - 1);
            lines[from..=to].iter().any(|(_, changed)| *changed)
        })
        .collect();
    let mut out = Vec::new();
    let mut skipped = false;
    for ((line, _), kept) in lines.into_iter().zip(keep) {
        if kept {
            if skipped {
                out.push(ELIDED.to_owned());
                skipped = false;
            }
            out.push(line);
        } else {
            skipped = true;
        }
    }
    if skipped {
        out.push(ELIDED.to_owned());
    }
    out
}

/// The text of `diff` with its marks, split into lines, each with whether a mark touches it.
fn marked_lines(diff: &WordDiff, old: &str, new: &str) -> Vec<(String, bool)> {
    let mut segments: Vec<(String, bool)> = Vec::new();
    let (mut old_at, mut new_at): (Option<usize>, Option<usize>) = (None, None);
    let mut after_delete = false;
    let slice =
        |text: &str, from: usize, to: usize| text.get(from..to).unwrap_or_default().to_owned();
    for op in &diff.ops {
        match *op {
            WordOp::Equal { old: o, new: n } => {
                segments.push((gap(new, new_at, n.start), false));
                segments.push((slice(new, n.start, n.end), false));
                (old_at, new_at) = (Some(o.end), Some(n.end));
                after_delete = false;
            }
            WordOp::Delete { old: o } => {
                segments.push((gap(old, old_at, o.start), false));
                segments.push((format!("[-{}-]", slice(old, o.start, o.end)), true));
                old_at = Some(o.end);
                after_delete = true;
            }
            WordOp::Insert { new: n } => {
                let before = if after_delete {
                    " ".to_owned()
                } else {
                    gap(new, new_at, n.start)
                };
                segments.push((before, false));
                segments.push((format!("{{+{}+}}", slice(new, n.start, n.end)), true));
                new_at = Some(n.end);
                after_delete = false;
            }
        }
    }
    let mut lines: Vec<(String, bool)> = vec![(String::new(), false)];
    for (text, changed) in segments {
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                lines.push((String::new(), false));
            }
            if let Some(last) = lines.last_mut() {
                last.0.push_str(part.trim_end_matches('\r'));
                last.1 |= changed;
            }
        }
    }
    lines
}

/// The text of `text` between the end of the last run (`at`) and `start`; nothing before the
/// first run.
fn gap(text: &str, at: Option<usize>, start: usize) -> String {
    at.and_then(|at| text.get(at..start))
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use theos_content::diff::words;

    use super::*;

    fn lines_of(old: &str, new: &str) -> Vec<String> {
        word_lines(&words(old, new), old, new)
    }

    #[test]
    fn keeps_changed_lines_and_one_line_of_context() {
        let old = "one\ntwo\nthree\nfour old word\nfive\nsix\nseven\n";
        let new = "one\ntwo\nthree\nfour new word\nfive\nsix\nseven\n";
        assert_eq!(
            lines_of(old, new),
            ["…", "three", "four [-old-] {+new+} word", "five", "…"]
        );
    }

    #[test]
    fn a_change_across_lines_marks_each_line() {
        let old = "a\nb\nc\n";
        let new = "a\nB\nC\n";
        assert_eq!(lines_of(old, new), ["a", "[-b", "c-] {+B", "C+}"]);
    }

    #[test]
    fn no_change_has_no_lines() {
        assert_eq!(lines_of("same text\n", "same text\n"), Vec::<String>::new());
    }
}
