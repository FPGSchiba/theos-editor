//! Checks an unsaved record text and returns everything the editor draws over it, in two passes
//! (spec ruling 16): the index preview for the findings, which rolls its rows back, and a parse
//! of the text for the links, fields, block tree and regions, resolved by the records on disk.

use serde::Serialize;
use theos_content::index::{Change, links_with_slots};
use theos_content::{Finding, Record, Severity, TextIndex};

use super::fields::{DraftField, FieldSlot, fields};
use super::kind::kind_spec;
use super::offsets::{Range16, range16};
use super::open::front_range;
use super::regions::{BeatRegion, CalloutRegion, beats, callouts, design_notes};
use crate::codex_view::ViewNode;
use crate::codex_view::body;
use crate::codex_view::resolve::Resolver;
use crate::{RecordRef, StudioError, Workspace};

/// Everything the editor draws over a draft. A text that does not parse as a record has only
/// its findings.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Draft {
    /// The links, in file order.
    pub links: Vec<DraftLink>,
    /// The record's own findings, errors first.
    pub findings: Vec<DraftFinding>,
    /// The front-matter fields, in file order.
    pub fields: Vec<DraftField>,
    /// The fields of the record's kind that it lacks, in the kind's order.
    pub missing: Vec<FieldSlot>,
    /// P11's block tree of the draft.
    pub blocks: Vec<ViewNode>,
    /// The callouts at any depth, in document order.
    pub callouts: Vec<CalloutRegion>,
    /// The `Design note:` paragraphs, each from its marker to the paragraph's end.
    pub design_notes: Vec<Range16>,
    /// The beats of a script, in order.
    pub beats: Vec<BeatRegion>,
    /// The front matter's lines with both `---`.
    pub front: Option<Range16>,
}

/// A link of a draft.
#[derive(Clone, Debug, Serialize)]
pub struct DraftLink {
    /// The scalar in the front matter, or the whole `[[…]]` in the body.
    pub range: Range16,
    /// The id it names.
    pub id: String,
    /// The text after `#`, if any.
    pub fragment: Option<String>,
    /// The text after `|` of a body link, if any.
    pub shown: Option<String>,
    /// The slot it fills, as text (`` `home` ``, `a mention`).
    pub slot: String,
    /// The record the id names; `None` when it dangles.
    pub target: Option<RecordRef>,
}

/// A finding of a draft.
#[derive(Clone, Debug, Serialize)]
pub struct DraftFinding {
    /// The rule, `<group>/<name>`.
    pub rule: String,
    /// The severity, configured ones applied.
    pub severity: Severity,
    /// What is wrong.
    pub message: String,
    /// Where, in the draft's text; `None` for a finding on the whole record.
    pub range: Option<Range16>,
}

/// Checks the unsaved `text` of the record at `path`. Nothing is written: the preview rolls its
/// rows back, and the file is not touched.
///
/// # Errors
/// [`StudioError::Index`] when the index fails, and the errors of [`Resolver::load`] when the
/// records on disk cannot be listed.
pub fn check(ws: &mut Workspace, path: &str, text: &str) -> Result<Draft, StudioError> {
    let slashed = path.replace('\\', "/");
    let findings = own_findings(ws, &slashed, text)?;
    let Ok(record) = Record::parse(text) else {
        return Ok(Draft {
            findings,
            ..Draft::default()
        });
    };
    let resolver = Resolver::load(ws)?;
    let registry = ws.registry();
    let spec = kind_spec(&record, registry);
    let index = record.index();
    let blocks = body::nodes(&theos_content::body::tree::tree(&record), &resolver);
    let (fields, missing) = match record.front_matter() {
        Ok(front) => fields(front, spec, index, registry, &resolver),
        Err(_) => (Vec::new(), Vec::new()),
    };
    let body_links = record.body().links();
    let links = links_with_slots(&slashed, record.text(), registry)
        .into_iter()
        .map(|link| DraftLink {
            range: range16(index, link.span),
            shown: body_links
                .iter()
                .find(|body_link| body_link.span == link.span)
                .and_then(|body_link| body_link.shown.clone()),
            target: resolver.record(&link.target),
            slot: link.slot.to_string(),
            id: link.target,
            fragment: link.fragment,
        })
        .collect();
    Ok(Draft {
        links,
        findings,
        fields,
        missing,
        callouts: callouts(&record, &resolver),
        design_notes: design_notes(&record),
        beats: beats(&record, &blocks),
        blocks,
        front: Some(front_range(&record)),
    })
}

/// The findings the index would hold for `path` (with `/`) with `text` as its content, errors
/// first, their ranges in UTF-16 units of `text`.
fn own_findings(
    ws: &mut Workspace,
    path: &str,
    text: &str,
) -> Result<Vec<DraftFinding>, StudioError> {
    let preview = ws.index_mut().preview(&[Change::text(path, text)])?;
    let index = TextIndex::new(text.to_owned());
    let mut findings: Vec<DraftFinding> = preview
        .findings
        .into_iter()
        .filter(|finding| finding.path == path)
        .map(|finding: Finding| DraftFinding {
            range: finding.span.map(|span| range16(&index, span)),
            rule: finding.rule,
            severity: finding.severity,
            message: finding.message,
        })
        .collect();
    findings.sort_by_key(|finding| finding.severity);
    Ok(findings)
}
