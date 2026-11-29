//! Suggestions for a `[[` typed in an unsaved text: the slot the link sits in, the kinds that
//! slot allows, and the records of those kinds that fit the query.

use theos_content::index::{RecordSummary, links_with_slots};
use theos_content::{Record, TextIndex};

use super::kind::kind_spec;
use super::offsets::byte_offset;
use crate::codex_view::resolve::Resolver;
use crate::{RecordRef, StudioError, Workspace};

/// What a `[[` may name at a place.
#[derive(Clone, Debug)]
pub struct Suggestions {
    /// The slot the link fills, as text (`` the `at::` link ``); empty when the caret is in no
    /// link.
    pub slot: String,
    /// The kinds the slot allows.
    pub kinds: Vec<String>,
    /// The records of those kinds that fit the query, best first, at most `limit`.
    pub hits: Vec<RecordRef>,
}

/// Suggests records for the link the caret at `offset16` (UTF-16 units of `text`) sits in, after
/// the typed `query`. The link is closed in a copy of `text` the way the editor will write it
/// (`]]` after the caret; in the front matter the value is quoted as well), and the slot comes
/// from the same code the index uses for the saved record.
///
/// # Errors
/// [`StudioError::Offset`] when `offset16` is not a position of `text`, [`StudioError::Index`]
/// when the index fails.
pub fn suggest(
    ws: &Workspace,
    path: &str,
    text: &str,
    offset16: u32,
    query: &str,
    limit: u32,
) -> Result<Suggestions, StudioError> {
    let caret = byte_offset(&TextIndex::new(text.to_owned()), offset16)?;
    let (closed, caret) = close_link(text, caret);
    let registry = ws.registry();
    let record = Record::parse(&closed).ok();
    let spec = record
        .as_ref()
        .and_then(|record| kind_spec(record, registry));
    // The caret is in a link when it lies after the link's start and before its end: a caret
    // right after a closed `]]` is not in it.
    let link = links_with_slots(path, &closed, registry)
        .into_iter()
        .find(|link| link.span.start < caret && caret < link.span.end);
    let (slot, targets) = match &link {
        Some(link) => (link.slot.to_string(), link.slot.targets(spec)),
        None => (String::new(), None),
    };
    let kinds: Vec<String> = match targets {
        Some(targets) => targets.iter().map(|t| t.kind.to_owned()).collect(),
        None => registry.kinds().map(|k| k.name.to_owned()).collect(),
    };
    let summaries = ws.index().records()?;
    let resolver = Resolver::load(ws)?;
    let hits = rank(&summaries, &kinds, query, limit as usize)
        .into_iter()
        .filter_map(|id| resolver.record(id))
        .collect();
    Ok(Suggestions { slot, kinds, hits })
}

/// `text` with the link at `caret` closed, and the caret in that text. The closing `]]` goes in
/// unless it follows already; a link in the front matter is also quoted, since a bare `[[` is
/// not a YAML scalar. The nearest `[[` before the caret on its line opens the link only when no
/// `]]` lies between it and the caret; otherwise the caret is after a closed link and the text
/// stays as it is.
fn close_link(text: &str, caret: usize) -> (String, usize) {
    let line_start = text[..caret].rfind('\n').map_or(0, |at| at + 1);
    let Some(open) = text[line_start..caret]
        .rfind("[[")
        .map(|at| line_start + at)
    else {
        return (text.to_owned(), caret);
    };
    if text[open..caret].contains("]]") {
        return (text.to_owned(), caret);
    }
    let quote =
        in_front_matter(text, caret) && !text[line_start..open].trim_end().ends_with(['"', '\'']);
    let q = if quote { "\"" } else { "" };
    let rest = &text[caret..];
    let rest = rest.strip_prefix("]]").unwrap_or(rest);
    // A flow list that the caret is in and the line does not close gets its `]`.
    let before = &text[line_start..open];
    let line_rest = rest.lines().next().unwrap_or_default();
    let list_end = if quote
        && before.matches('[').count() > before.matches(']').count()
        && !line_rest.contains(']')
    {
        "]"
    } else {
        ""
    };
    let closed = format!(
        "{}{q}{}]]{q}{list_end}{rest}",
        &text[..open],
        &text[open..caret]
    );
    let new_caret = caret + q.len();
    (closed, new_caret)
}

/// Whether `caret` is before the closing `---` line of the front matter.
fn in_front_matter(text: &str, caret: usize) -> bool {
    text.starts_with("---\n")
        && text[4..]
            .find("\n---")
            .is_some_and(|closing| caret <= closing + 4)
}

/// The ids to offer, best first: ids that start with the query, then titles with a word that
/// does, each group by id.
fn rank<'a>(
    summaries: &'a [RecordSummary],
    kinds: &[String],
    query: &str,
    limit: usize,
) -> Vec<&'a str> {
    let query = query.to_lowercase();
    let mut by_id: Vec<&RecordSummary> = summaries
        .iter()
        .filter(|s| s.kind.as_ref().is_some_and(|kind| kinds.contains(kind)))
        .collect();
    by_id.sort_by(|a, b| a.id.cmp(&b.id));
    by_id.dedup_by(|a, b| a.id == b.id);
    let starts = |s: &&RecordSummary| s.id.to_lowercase().starts_with(&query);
    let word = |s: &&RecordSummary| {
        s.title.as_ref().is_some_and(|title| {
            title
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| !w.is_empty() && w.starts_with(&query))
        })
    };
    let first = by_id.iter().filter(|s| starts(s));
    let second = by_id.iter().filter(|s| !starts(s) && word(s));
    first
        .chain(second)
        .take(limit)
        .map(|s| s.id.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestResult, editor_codex_workspace};

    const ILSE: &str = "people/hearth-folk/fates-cult/mother-ilse.md";
    const S004: &str = "story/scripts/S-004.md";

    fn at_end(text: &str) -> u32 {
        u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
    }

    fn kinds(s: &Suggestions) -> Vec<&str> {
        s.kinds.iter().map(String::as_str).collect()
    }

    #[test]
    fn suggest_closes_the_typed_link_in_front_matter_and_body() -> TestResult {
        // AC: CE-35.1
        let (_dir, ws) = editor_codex_workspace()?;
        // Front matter: `home: [[f0` at the end of the value.
        let front = "---\nid: x\nkind: npc\ntitle: X\nhome: [[f0";
        let text = format!("{front}\n---\nBody\n");
        let got = suggest(&ws, ILSE, &text, at_end(front), "f0", 10)?;
        assert_eq!(got.slot, "`home`");
        assert_eq!(kinds(&got), ["location", "floor"]);
        assert_eq!(
            got.hits.first().map(|h| h.id.as_str()),
            Some("f04-choir-hall")
        );
        // A beat attribute.
        let head = "---\nid: S-004\nkind: script\ntitle: T\n---\n## Beat 1 — Arrival\nat:: [[f0";
        let text = format!("{head}\n");
        let got = suggest(&ws, S004, &text, at_end(head), "f0", 10)?;
        assert_eq!(got.slot, "the `at::` link");
        let at: Vec<&str> = ws
            .registry()
            .kind("script")
            .and_then(|spec| spec.body.beats)
            .and_then(|beats| beats.iter().find(|a| a.key == "at"))
            .ok_or("no at:: attribute")?
            .targets
            .iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(kinds(&got), at);
        // Prose: every kind, and the npc first for `Mot`.
        let head = "---\nid: S-004\nkind: script\ntitle: T\n---\nSome [[Mot";
        let text = format!("{head} and more\n");
        let got = suggest(&ws, S004, &text, at_end(head), "Mot", 10)?;
        assert_eq!(got.slot, "a mention");
        let every: Vec<&str> = ws.registry().kinds().map(|k| k.name).collect();
        assert_eq!(kinds(&got), every);
        assert_eq!(got.hits.first().map(|h| h.id.as_str()), Some("mother-ilse"));
        Ok(())
    }

    #[test]
    fn suggest_lens_entry() -> TestResult {
        // AC: CE-35.1
        let (_dir, ws) = editor_codex_workspace()?;
        let head = "---\nid: x\nkind: npc\ntitle: X\nlens:\n  rejects: [[[B-01";
        let text = format!("{head}\n---\nBody\n");
        let got = suggest(&ws, ILSE, &text, at_end(head), "B-01", 10)?;
        assert_eq!(got.slot, "`lens.rejects`");
        assert_eq!(kinds(&got), ["belief"]);
        let ids: Vec<&str> = got.hits.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["B-016", "B-017"]);
        Ok(())
    }

    #[test]
    fn suggest_voice_speaker() -> TestResult {
        // AC: CE-35.1
        let (_dir, ws) = editor_codex_workspace()?;
        let head = "---\nid: S-004\nkind: script\ntitle: T\n---\n> [!voice] [[mot";
        let text = format!("{head}\n> Words.\n");
        let got = suggest(&ws, S004, &text, at_end(head), "mot", 10)?;
        assert_eq!(got.slot, "a voice speaker");
        let expected: Vec<&str> = theos_content::kinds::VOICE_SPEAKER
            .iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(kinds(&got), expected);
        assert_eq!(got.hits.first().map(|h| h.id.as_str()), Some("mother-ilse"));
        Ok(())
    }

    #[test]
    fn suggest_does_not_double_a_closing_bracket_pair() -> TestResult {
        let (_dir, ws) = editor_codex_workspace()?;
        let text = "---\nid: S-004\nkind: script\ntitle: T\n---\nSome [[Mot]] more\n";
        let caret = at_end("---\nid: S-004\nkind: script\ntitle: T\n---\nSome [[Mot");
        let got = suggest(&ws, S004, text, caret, "Mot", 10)?;
        assert_eq!(got.slot, "a mention");
        Ok(())
    }

    #[test]
    fn closed_link_before_caret_is_not_reopened() -> TestResult {
        let (_dir, ws) = editor_codex_workspace()?;
        let head = "---
id: S-004
kind: script
title: T
---
Some [[Mot]]";
        let text = format!(
            "{head} more
"
        );
        let got = suggest(&ws, S004, &text, at_end(head), "", 10)?;
        assert_eq!(got.slot, "");
        let (closed, caret) = close_link(&text, head.len());
        assert_eq!((closed.as_str(), caret), (text.as_str(), head.len()));
        Ok(())
    }

    #[test]
    fn suggest_rejects_an_offset_past_the_text() -> TestResult {
        let (_dir, ws) = editor_codex_workspace()?;
        let got = suggest(&ws, S004, "abc", 99, "", 5);
        assert!(matches!(got, Err(StudioError::Offset { offset: 99 })));
        Ok(())
    }
}
