//! Offsets on the wire: UTF-16 code units of the LF text. Every conversion goes through here.

use serde::Serialize;
use theos_content::Span;
use theos_content::TextIndex;

use crate::StudioError;

/// A range of the text in UTF-16 code units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Range16 {
    /// First code unit.
    pub from: u32,
    /// One past the last code unit.
    pub to: u32,
}

/// The range of a byte `span` of the text `index` holds. A span that is not on character
/// boundaries of the text (which spans of the parser never are) is clamped to the text.
#[must_use]
pub(crate) fn range16(index: &TextIndex, span: Span) -> Range16 {
    let end = |byte: usize| {
        let at = index.utf16_offset(byte).unwrap_or_else(|_| {
            tracing::warn!(
                byte,
                len = index.text().len(),
                "span off the text; clamped to its end"
            );
            index.utf16_offset(index.text().len()).unwrap_or_default()
        });
        u32::try_from(at).unwrap_or(u32::MAX)
    };
    Range16 {
        from: end(span.start),
        to: end(span.end),
    }
}

/// The byte offset of a UTF-16 offset of the text `index` holds.
///
/// # Errors
/// [`StudioError::Offset`] past the end of the text or inside a surrogate pair.
pub(crate) fn byte_offset(index: &TextIndex, utf16: u32) -> Result<usize, StudioError> {
    index
        .offset_from_utf16(utf16 as usize)
        .map_err(|_| StudioError::Offset { offset: utf16 })
}

/// `span` of `text` without its final line break, if it ends in one: the ranges the editor gets
/// end on the last line of what they cover.
#[must_use]
pub(crate) fn without_line_break(text: &str, span: Span) -> Span {
    if text
        .get(span.start..span.end)
        .is_some_and(|s| s.ends_with('\n'))
    {
        Span::new(span.start, span.end - 1)
    } else {
        span
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;
    use theos_content::index::links_with_slots;

    #[test]
    fn without_line_break_drops_one_final_break() {
        let text = "a\n\n";
        assert_eq!(without_line_break(text, Span::new(0, 3)), Span::new(0, 2));
        assert_eq!(without_line_break(text, Span::new(0, 1)), Span::new(0, 1));
    }

    #[test]
    fn offsets_count_utf16() -> TestResult {
        // AC: CE-35.1
        let text = "ä😀[[x]]";
        let registry = theos_content::parts::builtin()?;
        let index = TextIndex::new(text.to_owned());
        // A body without front matter gives no links; find the span by hand through a record.
        let record = format!("---\nid: x\nkind: npc\n---\n{text}\n");
        let links = links_with_slots("codex/x.md", &record, &registry);
        let index_full = TextIndex::new(record.clone());
        let link = links.first().ok_or("no link")?;
        let range = range16(&index_full, link.span);
        let front_len = u32::try_from("---\nid: x\nkind: npc\n---\n".encode_utf16().count())?;
        assert_eq!(
            range,
            Range16 {
                from: front_len + 3,
                to: front_len + 8
            }
        );
        assert_eq!(byte_offset(&index_full, front_len + 3)?, link.span.start);
        // inside the surrogate pair of the emoji
        assert!(matches!(
            byte_offset(&index_full, front_len + 2),
            Err(StudioError::Offset { offset }) if offset == front_len + 2
        ));
        // the plain text, too
        let plain = Span::new(0, text.len());
        assert_eq!(range16(&index, plain), Range16 { from: 0, to: 8 });
        Ok(())
    }
}
