//! The `edit` step's text changes as P06 span edits: each `old` must occur exactly once in the
//! record's text with LF line ends.

use theos_content::{Span, TextEdit};

use super::error::ProposeError;
use super::steps::TextChange;

/// The span edits of `changes` on `text`, the LF text of the record `id`.
///
/// # Errors
///
/// [`ProposeError::EditNotFound`] when an `old` does not occur, [`ProposeError::EditAmbiguous`]
/// when it occurs more than once (overlapping occurrences count) or is empty.
pub(crate) fn text_edits(
    id: &str,
    text: &str,
    changes: &[TextChange],
) -> Result<Vec<TextEdit>, ProposeError> {
    changes
        .iter()
        .map(|change| {
            let start = only_occurrence(text, &change.old).map_err(|missing| {
                let (id, old) = (id.to_owned(), change.old.clone());
                if missing {
                    ProposeError::EditNotFound { id, old }
                } else {
                    ProposeError::EditAmbiguous { id, old }
                }
            })?;
            Ok(TextEdit {
                span: Span {
                    start,
                    end: start + change.old.len(),
                },
                replacement: change.new.clone(),
            })
        })
        .collect()
}

/// The byte offset of the one occurrence of `old` in `text`; `Err(true)` when there is none,
/// `Err(false)` when there are several or `old` is empty.
fn only_occurrence(text: &str, old: &str) -> Result<usize, bool> {
    let Some(first) = old.chars().next() else {
        return Err(false);
    };
    let start = text.find(old).ok_or(true)?;
    let after = start + first.len_utf8();
    if text[after..].contains(old) {
        return Err(false);
    }
    Ok(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(old: &str, new: &str) -> TextChange {
        TextChange {
            old: old.to_owned(),
            new: new.to_owned(),
        }
    }

    #[test]
    fn one_occurrence_becomes_a_span() -> Result<(), ProposeError> {
        let edits = text_edits("x", "ab cd ef", &[change("cd", "XY"), change("ef", "")])?;
        assert_eq!(edits[0].span, Span { start: 3, end: 5 });
        assert_eq!(edits[0].replacement, "XY");
        assert_eq!(edits[1].span, Span { start: 6, end: 8 });
        Ok(())
    }

    #[test]
    fn missing_twice_overlapping_and_empty_are_refused() {
        let error = |old: &str| text_edits("x", "aaa bé bé", &[change(old, "")]).err();
        assert!(matches!(
            error("zz"),
            Some(ProposeError::EditNotFound { .. })
        ));
        assert!(matches!(
            error("bé"),
            Some(ProposeError::EditAmbiguous { .. })
        ));
        assert!(matches!(
            error("aa"),
            Some(ProposeError::EditAmbiguous { .. })
        ));
        assert!(matches!(
            error(""),
            Some(ProposeError::EditAmbiguous { .. })
        ));
        assert!(error("aaa").is_none());
        assert!(error("é b").is_none());
    }
}
