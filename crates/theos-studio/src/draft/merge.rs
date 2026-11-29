//! The three-way merge of a dirty tab with a file that changed on disk. `git merge-file` merges;
//! this module reads its conflict markers and seeds each conflict from the tab's own text.

use theos_content::{Span, TextIndex};
use theos_vcs::{FileMerge, Git, MARKER_SIZE, merge_file};

use super::offsets::{Range16, range16, without_line_break};
use crate::StudioError;

/// The result of merging a tab's text with the text on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Merged {
    /// The changes did not overlap; the merged text.
    Clean(String),
    /// Some changes overlap. Each conflict of `text` holds the tab's own version of it.
    Conflicts {
        /// The merged text, every conflict replaced by its `mine` part.
        text: String,
        /// The conflicts in `text`, in UTF-16 code units of the LF text.
        regions: Vec<Range16>,
    },
}

/// Which part of a conflict the scan is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Outside,
    Mine,
    Base,
    Theirs,
}

/// Merges `mine` (the tab) and `theirs` (the disk), which both changed `base` (what the tab was
/// opened from). Conflicts are seeded from `mine` (spec section 5.9).
///
/// # Errors
/// [`StudioError::Git`] when git is missing or `git merge-file` fails.
pub fn merge(base: &str, mine: &str, theirs: &str) -> Result<Merged, StudioError> {
    let git = Git::find()?;
    Ok(match merge_file(&git, base, mine, theirs)? {
        FileMerge::Clean(text) => Merged::Clean(text),
        FileMerge::Conflicts { text, count } => {
            let merged = seed_from_mine(&text, mine);
            if let Merged::Conflicts { regions, .. } = &merged
                && regions.len() != count as usize
            {
                tracing::warn!(
                    found = regions.len(),
                    git = count,
                    "conflict regions differ from git's conflict count"
                );
            }
            merged
        }
    })
}

/// A marker line: `run` repeated [`MARKER_SIZE`] times, then `label` if there is one.
fn marker(run: char, label: &str) -> String {
    let mut line = run.to_string().repeat(MARKER_SIZE);
    if !label.is_empty() {
        line.push(' ');
        line.push_str(label);
    }
    line
}

/// Replaces every conflict of `marked` by its `mine` part and returns the ranges of those parts.
/// `mine` is the tab's text: git ends a part that is last in the file with a line break even
/// when the text has none, and that break is dropped again.
fn seed_from_mine(marked: &str, mine: &str) -> Merged {
    let [open, base, middle, close] = [
        marker('<', "mine"),
        marker('|', "base"),
        marker('=', ""),
        marker('>', "theirs"),
    ];
    let mut out = String::with_capacity(marked.len());
    let mut spans = Vec::new();
    let (mut part, mut start) = (Part::Outside, 0);
    let mut lines = marked.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let text = line.trim_end_matches('\n');
        match part {
            Part::Outside if text == open => (part, start) = (Part::Mine, out.len()),
            Part::Mine if text == base => part = Part::Base,
            Part::Mine | Part::Base if text == middle => part = Part::Theirs,
            Part::Theirs if text == close => {
                if lines.peek().is_none() && !mine.is_empty() && !mine.ends_with('\n') {
                    out.pop();
                }
                spans.push(Span::new(start, out.len()));
                part = Part::Outside;
            }
            Part::Outside | Part::Mine => out.push_str(line),
            Part::Base | Part::Theirs => {}
        }
    }
    if part != Part::Outside {
        tracing::warn!("the merged text ends inside a conflict");
    }
    let index = TextIndex::new(out);
    let regions = spans
        .into_iter()
        .map(|span| range16(&index, without_line_break(index.text(), span)))
        .collect();
    Merged::Conflicts {
        text: index.text().to_owned(),
        regions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;

    const BASE: &str = "one\n\ntwo\n\nthree\n";

    #[test]
    fn non_overlapping_changes_merge_clean() -> TestResult {
        // AC: CE-34.2
        let merged = merge(BASE, "ONE\n\ntwo\n\nthree\n", "one\n\ntwo\n\nTHREE\n")?;
        assert_eq!(merged, Merged::Clean("ONE\n\ntwo\n\nTHREE\n".to_owned()));
        Ok(())
    }

    #[test]
    fn overlap_gives_conflicts_seeded_from_mine() -> TestResult {
        // AC: CE-34.2
        let merged = merge(
            BASE,
            "one\n\nmine two\n\nthree\n",
            "one\n\ntheirs two\n\nthree\n",
        )?;
        let Merged::Conflicts { text, regions } = merged else {
            return Err("expected conflicts".into());
        };
        assert_eq!(text, "one\n\nmine two\n\nthree\n");
        assert_eq!(regions, vec![Range16 { from: 5, to: 13 }]);
        Ok(())
    }

    #[test]
    fn setext_underline_in_mine_is_kept() -> TestResult {
        let mine = "one

mine two
=======
more

three
";
        let merged = merge(
            BASE,
            mine,
            "one

theirs two

three
",
        )?;
        let Merged::Conflicts { text, regions } = merged else {
            return Err("expected conflicts".into());
        };
        assert_eq!(text, mine);
        assert_eq!(regions.len(), 1);
        Ok(())
    }

    #[test]
    fn conflict_at_eof_keeps_mines_missing_newline() -> TestResult {
        let merged = merge(
            "a

b",
            "a

mine",
            "a

theirs",
        )?;
        let Merged::Conflicts { text, regions } = merged else {
            return Err("expected conflicts".into());
        };
        assert_eq!(
            text,
            "a

mine"
        );
        assert_eq!(regions, vec![Range16 { from: 3, to: 7 }]);
        Ok(())
    }

    #[test]
    fn no_final_newline_is_kept() -> TestResult {
        let merged = merge("a\n\nb", "A\n\nb", "a\n\nB")?;
        assert_eq!(merged, Merged::Clean("A\n\nB".to_owned()));
        Ok(())
    }
}
