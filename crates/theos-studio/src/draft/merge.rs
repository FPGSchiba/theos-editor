//! The three-way merge of a dirty tab with a file that changed on disk. `git merge-file` merges;
//! this module reads its conflict markers and seeds each conflict from the tab's own text.

use theos_content::{Span, TextIndex};
use theos_vcs::{FileMerge, Git, merge_file};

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
        FileMerge::Conflicts { text, .. } => seed_from_mine(&text),
    })
}

/// Replaces every conflict of `marked` by its `mine` part and returns the ranges of those parts.
fn seed_from_mine(marked: &str) -> Merged {
    let mut out = String::with_capacity(marked.len());
    let mut spans = Vec::new();
    let (mut part, mut start) = (Part::Outside, 0);
    for line in marked.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        match (part, bare) {
            (Part::Outside, "<<<<<<< mine") => (part, start) = (Part::Mine, out.len()),
            (Part::Mine, "||||||| base") => part = Part::Base,
            (Part::Mine | Part::Base, "=======") => part = Part::Theirs,
            (Part::Theirs, ">>>>>>> theirs") => {
                spans.push(Span::new(start, out.len()));
                part = Part::Outside;
            }
            (Part::Outside | Part::Mine, _) => out.push_str(line),
            (Part::Base | Part::Theirs, _) => {}
        }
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
    fn no_final_newline_is_kept() -> TestResult {
        let merged = merge("a\n\nb", "A\n\nb", "a\n\nB")?;
        assert_eq!(merged, Merged::Clean("A\n\nB".to_owned()));
        Ok(())
    }
}
