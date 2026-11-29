//! The records an agent may not touch (spec §5.7, CE-26.2).

use std::fmt;

use crate::marks::{LockReason, Marks, formalism_prefix};
use crate::propose::Touch;
use crate::propose::touch::Fields;

/// A touched record that is locked, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedRecord {
    /// The record's id (the file stem when the text has none).
    pub id: String,
    /// The project-relative path.
    pub path: String,
    /// Why it is locked.
    pub reasons: Vec<LockReason>,
    /// Whether the change locks or unlocks a style (not merely edits a locked one).
    pub flips_style: bool,
}

impl fmt::Display for LockedRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words: Vec<&str> = self.reasons.iter().map(|reason| reason.word()).collect();
        write!(
            f,
            "{} ({}) is locked: {}",
            self.id,
            self.path,
            words.join(", ")
        )?;
        if self.flips_style {
            write!(f, "; {STYLE_NOTE}")?;
        }
        Ok(())
    }
}

/// Why a style is not locked or unlocked by a proposal (architecture §9).
const STYLE_NOTE: &str = "locking or unlocking a style is never done over MCP";

/// The touches that hit a locked record: a change or deletion of a record locked before the
/// change (P48's [`Marks`]), a creation under the formalism mirror, and a style whose `state`
/// is `locked` after the change but not before, or the other way round.
#[must_use]
pub fn locked_touches(marks: &Marks, touches: &[Touch]) -> Vec<LockedRecord> {
    let mirror = formalism_prefix();
    touches
        .iter()
        .filter_map(|touch| {
            let mut reasons = marks.of_path(&touch.path).locked;
            if touch.before.is_none() && touch.path.starts_with(&mirror) {
                reasons.push(LockReason::Formalism);
            }
            let flips_style =
                is_locked_style(touch.before.as_deref()) != is_locked_style(touch.after.as_deref());
            if flips_style {
                reasons.push(LockReason::Style);
            }
            reasons.sort();
            reasons.dedup();
            (!reasons.is_empty()).then(|| LockedRecord {
                id: id_of(touch),
                path: touch.path.clone(),
                reasons,
                flips_style,
            })
        })
        .collect()
}

/// Whether `text` is a style record whose `state` is `locked`.
fn is_locked_style(text: Option<&str>) -> bool {
    text.is_some_and(|text| {
        let fields = Fields::of(text);
        fields.is("kind", "style") && fields.is("state", "locked")
    })
}

/// The id of the touched record: from the text before, else after, else the file stem.
fn id_of(touch: &Touch) -> String {
    [&touch.before, &touch.after]
        .into_iter()
        .flatten()
        .find_map(|text| Fields::of(text).get("id").map(str::to_owned))
        .unwrap_or_else(|| {
            let name = touch.path.rsplit('/').next().unwrap_or(&touch.path);
            name.strip_suffix(".md").unwrap_or(name).to_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestResult, review_workspace, style_index, touch};

    const T001: &str =
        "---\nid: T-001\nkind: truth\ntitle: t\nstatus: draft\ntarget: hinted\n---\nB\n";
    const T001_CANON: &str =
        "---\nid: T-001\nkind: truth\ntitle: t\nstatus: canon\ntarget: hinted\n---\nB\n";
    const T001_NEVER: &str =
        "---\nid: T-001\nkind: truth\ntitle: t\nstatus: draft\ntarget: never\n---\nB\n";
    const T002: &str =
        "---\nid: T-002\nkind: truth\ntitle: t\nstatus: canon\ntarget: confirmed\n---\nB\n";
    const T003: &str =
        "---\nid: T-003\nkind: truth\ntitle: t\nstatus: draft\ntarget: never\n---\nB\n";
    const E7: &str = "---\nid: E7\nkind: equation\ntitle: e\ngenerated: true\n---\nx\n";

    fn locked(id: &str, path: &str, reasons: &[LockReason]) -> LockedRecord {
        LockedRecord {
            id: id.to_owned(),
            path: path.to_owned(),
            reasons: reasons.to_vec(),
            flips_style: false,
        }
    }

    fn flipped(id: &str, path: &str) -> LockedRecord {
        LockedRecord {
            flips_style: true,
            ..locked(id, path, &[LockReason::Style])
        }
    }

    // AC: CE-26.2
    #[test]
    fn canon_never_formalism_locked() -> TestResult {
        let (_dir, workspace) = review_workspace()?;
        let marks = Marks::load(workspace.index())?;
        let found = locked_touches(
            &marks,
            &[
                touch("lore/truths/T-001.md", Some(T001), Some(T001)),
                touch("lore/truths/T-002.md", Some(T002), Some(T002)),
                touch("lore/truths/T-003.md", Some(T003), None),
                touch("canon/formalism/E7.md", Some(E7), Some(E7)),
            ],
        );
        assert_eq!(
            found,
            [
                locked("T-002", "lore/truths/T-002.md", &[LockReason::Canon]),
                locked("T-003", "lore/truths/T-003.md", &[LockReason::Never]),
                locked("E7", "canon/formalism/E7.md", &[LockReason::Formalism]),
            ]
        );
        Ok(())
    }

    // AC: CE-26.2
    #[test]
    fn creating_in_the_mirror_is_locked() -> TestResult {
        let (_dir, workspace) = review_workspace()?;
        let marks = Marks::load(workspace.index())?;
        let found = locked_touches(&marks, &[touch("canon/formalism/E8.md", None, Some(E7))]);
        assert_eq!(
            found,
            [locked(
                "E7",
                "canon/formalism/E8.md",
                &[LockReason::Formalism]
            )]
        );
        let near = locked_touches(
            &marks,
            &[touch("canon/formalism-notes/n.md", None, Some(E7))],
        );
        assert_eq!(near, []);
        Ok(())
    }

    // AC: CE-26.2
    #[test]
    fn style_flip_locked() -> TestResult {
        let (_dir, _registry, index) = style_index()?;
        let marks = Marks::load(&index)?;
        let style = |name: &str, state: &str| {
            format!("---\nid: {name}\nkind: style\nstate: {state}\n---\nText\n")
        };
        let found = locked_touches(
            &marks,
            &[
                // locking a draft style
                touch(
                    "style/draft.md",
                    Some(&style("draft", "draft")),
                    Some(&style("draft", "locked")),
                ),
                // unlocking a locked style
                touch(
                    "style/voice.md",
                    Some(&style("voice", "locked")),
                    Some(&style("voice", "draft")),
                ),
                // creating a style that is locked at once
                touch("style/new.md", None, Some(&style("new", "locked"))),
                // an edit of a draft style that stays a draft
                touch(
                    "style/draft.md",
                    Some(&style("draft", "draft")),
                    Some(&format!("{}more\n", style("draft", "draft"))),
                ),
            ],
        );
        assert_eq!(
            found,
            [
                flipped("draft", "style/draft.md"),
                flipped("voice", "style/voice.md"),
                flipped("new", "style/new.md"),
            ]
        );
        assert!(
            found[0]
                .to_string()
                .contains("locking or unlocking a style is never done over MCP"),
            "{}",
            found[0]
        );
        Ok(())
    }

    // AC: CE-26.2
    #[test]
    fn plain_edit_of_a_locked_style_is_locked_without_the_flip_note() -> TestResult {
        let (_dir, _registry, index) = style_index()?;
        let marks = Marks::load(&index)?;
        let locked_style = "---
id: voice
kind: style
state: locked
---
Text
";
        let edited = "---
id: voice
kind: style
state: locked
---
Other
";
        let found = locked_touches(
            &marks,
            &[touch("style/voice.md", Some(locked_style), Some(edited))],
        );
        assert_eq!(
            found,
            [locked("voice", "style/voice.md", &[LockReason::Style])]
        );
        assert!(!found[0].to_string().contains("never done over MCP"));
        Ok(())
    }

    // AC: CE-26.2
    #[test]
    fn draft_to_canon_allowed() -> TestResult {
        let (_dir, workspace) = review_workspace()?;
        let marks = Marks::load(workspace.index())?;
        let found = locked_touches(
            &marks,
            &[
                touch("lore/truths/T-001.md", Some(T001), Some(T001_CANON)),
                touch("lore/truths/T-001.md", Some(T001), Some(T001_NEVER)),
            ],
        );
        assert_eq!(found, []);
        Ok(())
    }

    // AC: CE-26.2
    #[test]
    fn message_names_the_reasons() {
        let record = locked(
            "T-002",
            "lore/truths/T-002.md",
            &[LockReason::Canon, LockReason::Never],
        );
        assert_eq!(
            record.to_string(),
            "T-002 (lore/truths/T-002.md) is locked: canon, never"
        );
    }
}
