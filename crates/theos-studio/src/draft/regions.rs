//! The callout and beat regions of a draft: where the editor draws a voice block, a note or a
//! design remark, a `Design note:` paragraph, and a beat's attribute rows. The regions come from
//! P02's body ([`theos_content::body::Body::callouts`], [`theos_content::body::Body::design_notes`]
//! and [`theos_content::body::Body::beats`]); voice heads resolve through the [`Resolver`], and
//! beat values are the rows of the block tree.

use serde::Serialize;
use theos_content::body::{CalloutTitle, DesignNoteForm};
use theos_content::{Record, Span};

use super::offsets::{Range16, range16, without_line_break};
use crate::codex_view::resolve::{Resolver, ViewLink};
use crate::codex_view::{BeatRow, ViewInline, ViewNode};

/// A callout of the draft.
#[derive(Clone, Debug, Serialize)]
pub struct CalloutRegion {
    /// The type in lower case.
    pub name: String,
    /// The whole block quote, without its final line break.
    pub range: Range16,
    /// The head line (`> [!type] title`), without its line break.
    pub head: Range16,
    /// The parsed head of a voice block; `None` for another type or a malformed title.
    pub voice: Option<VoiceHead>,
    /// The state of a note as written; `None` for another type or a malformed title.
    pub state: Option<String>,
}

/// The head of a voice block, its links resolved.
#[derive(Clone, Debug, Serialize)]
pub struct VoiceHead {
    /// Who speaks.
    pub speaker: ViewLink,
    /// The beliefs voiced.
    pub beliefs: Vec<ViewLink>,
    /// The tier, when the title names one.
    pub tier: Option<String>,
}

/// A beat of a script draft.
#[derive(Clone, Debug, Serialize)]
pub struct BeatRegion {
    /// The heading, without its final line break.
    pub heading: Range16,
    /// The attribute lines that parse, in order.
    pub lines: Vec<BeatLine>,
}

/// One `key:: value` line of a beat.
#[derive(Clone, Debug, Serialize)]
pub struct BeatLine {
    /// The whole line without its line break.
    pub range: Range16,
    /// The key before `::`.
    pub key: String,
    /// The value, as the block tree's row shows it.
    pub value: Vec<ViewInline>,
}

/// The callouts of `record` at any depth, in document order.
#[must_use]
pub(crate) fn callouts(record: &Record, resolver: &Resolver) -> Vec<CalloutRegion> {
    let index = record.index();
    record
        .body()
        .callouts()
        .iter()
        .map(|callout| {
            let (voice, state) = match &callout.title {
                Some(CalloutTitle::Voice(voice)) => (
                    Some(VoiceHead {
                        speaker: resolver.body_link(&voice.speaker),
                        beliefs: voice
                            .beliefs
                            .iter()
                            .map(|b| resolver.body_link(b))
                            .collect(),
                        tier: voice.tier.as_ref().map(|t| t.text.clone()),
                    }),
                    None,
                ),
                Some(CalloutTitle::Note(note)) => (None, Some(note.state.spelling())),
                _ => (None, None),
            };
            CalloutRegion {
                name: callout.name.clone(),
                range: range16(index, without_line_break(record.text(), callout.span)),
                head: range16(index, head_line(record.text(), callout.span)),
                voice,
                state,
            }
        })
        .collect()
}

/// The `Design note:` paragraphs of `record` (data model §9.2), each from its marker to the
/// paragraph's end, without a final line break, in document order. `[!design]` callouts are
/// [`callouts`]' regions.
#[must_use]
pub(crate) fn design_notes(record: &Record) -> Vec<Range16> {
    let index = record.index();
    record
        .body()
        .design_notes()
        .iter()
        .filter(|note| matches!(note.form, DesignNoteForm::Paragraph { .. }))
        .map(|note| range16(index, without_line_break(record.text(), note.span)))
        .collect()
}

/// The first line of `span` in `text`, without its line break.
fn head_line(text: &str, span: Span) -> Span {
    let end = text[span.start..span.end]
        .find('\n')
        .map_or(span.end, |at| span.start + at);
    Span::new(span.start, end)
}

/// The beats of `record`, each line's value taken from the beat's row in `blocks`, the block
/// tree of the same record (P11's `body::nodes`), so values are built once, the way the Read
/// view builds them.
#[must_use]
pub(crate) fn beats(record: &Record, blocks: &[ViewNode]) -> Vec<BeatRegion> {
    let index = record.index();
    let mut rows = blocks.iter().filter_map(|node| match node {
        ViewNode::Beat { attributes, .. } => Some(attributes.as_slice()),
        _ => None,
    });
    record
        .body()
        .beats()
        .iter()
        .map(|beat| {
            let row_list: &[BeatRow] = rows.next().unwrap_or_default();
            let lines = beat
                .attributes
                .iter()
                .enumerate()
                .map(|(at, attribute)| BeatLine {
                    range: range16(index, attribute.line_span),
                    key: attribute.key.clone(),
                    value: row_value(row_list, at, &attribute.key),
                })
                .collect();
            BeatRegion {
                heading: range16(index, beat.heading_span),
                lines,
            }
        })
        .collect()
}

/// The value of the attribute `at` with `key` of a beat: the tree's row at the same place, which
/// the tree builds from the same attribute lines. Empty, with a warning, when the rows do not
/// line up (which the tree, built from the same beat, never does).
fn row_value(rows: &[BeatRow], at: usize, key: &str) -> Vec<ViewInline> {
    rows.get(at).filter(|row| row.key == key).map_or_else(
        || {
            tracing::warn!(key, "beat attribute without a row in the block tree");
            Vec::new()
        },
        |row| row.value.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_line_stops_at_the_line_break() {
        let text = "> [!design] T\n> body\n";
        let span = Span::new(0, text.len() - 1);
        assert_eq!(head_line(text, span), Span::new(0, 13));
        let one = Span::new(0, 13);
        assert_eq!(head_line(text, one), one);
    }
}
