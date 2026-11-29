//! The significance of a review entry (spec §5.10, CE-24.2).

use schemars::JsonSchema;
use serde::Serialize;
use theos_content::KindRegistry;
use theos_content::lore::{REVEAL_FIELDS, TRUTH_TARGET};

use crate::marks::formalism_prefix;
use crate::propose::Touch;
use crate::propose::touch::Fields;

/// How much attention an entry needs: the highest level any touched record reaches.
#[derive(Serialize, JsonSchema, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Significance {
    /// Everything else.
    Low,
    /// A record deleted or renamed, or reveal fields changed.
    Medium,
    /// A canon or `never` truth, a canon record, a locked style or the formalism mirror.
    High,
}

impl Significance {
    /// The word of the level, as the `Significance` trailer and the JSON spell it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Significance::Low => "low",
            Significance::Medium => "medium",
            Significance::High => "high",
        }
    }
}

/// The significance of `touches`, the highest level any touched record reaches, before or after
/// the change; `renamed` says the change renames a record. Front matter of a kind the registry
/// does not know carries no kind-specific rule.
#[must_use]
pub fn significance(registry: &KindRegistry, touches: &[Touch], renamed: bool) -> Significance {
    let base = if renamed {
        Significance::Medium
    } else {
        Significance::Low
    };
    touches
        .iter()
        .map(|touch| of_touch(registry, touch))
        .fold(base, Significance::max)
}

/// The level of one touch.
fn of_touch(registry: &KindRegistry, touch: &Touch) -> Significance {
    let before = touch.before.as_deref().map(Fields::of);
    let after = touch.after.as_deref().map(Fields::of);
    let sides = || before.iter().chain(after.iter());
    if touch.path.starts_with(&formalism_prefix())
        || sides().any(|fields| is_high(registry, fields))
    {
        return Significance::High;
    }
    if touch.before.is_some() && touch.after.is_none() {
        return Significance::Medium;
    }
    let empty = Fields::default();
    let (old, new) = (
        before.as_ref().unwrap_or(&empty),
        after.as_ref().unwrap_or(&empty),
    );
    if reveal_fields_differ(registry, old, new) {
        Significance::Medium
    } else {
        Significance::Low
    }
}

/// A canon record, a truth with target `never`, or a locked style.
fn is_high(registry: &KindRegistry, fields: &Fields) -> bool {
    let known = fields
        .get("kind")
        .is_some_and(|kind| registry.kind(kind).is_some());
    fields.is("status", "canon")
        || (known && fields.is("kind", "truth") && fields.is(TRUTH_TARGET, "never"))
        || (known && fields.is("kind", "style") && fields.is("state", "locked"))
}

/// Whether a reveal field of the record's kind (`theos_content::lore::REVEAL_FIELDS`) differs.
fn reveal_fields_differ(registry: &KindRegistry, old: &Fields, new: &Fields) -> bool {
    [old, new].into_iter().any(|fields| {
        let kind = fields
            .get("kind")
            .filter(|kind| registry.kind(kind).is_some());
        REVEAL_FIELDS
            .iter()
            .filter(|(name, _)| Some(*name) == kind)
            .flat_map(|(_, keys)| keys.iter())
            .any(|key| old.get(key) != new.get(key))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestResult, style_index, touch};

    const P: &str = "lore/truths/T-1.md";

    fn truth(status: &str, target: &str) -> String {
        format!("---\nid: T-1\nkind: truth\ntitle: t\nstatus: {status}\ntarget: {target}\n---\nB\n")
    }

    fn clue(moves_to: &str, title: &str) -> String {
        format!(
            "---\nid: C-1\nkind: clue\ntitle: {title}\nstatus: draft\nreveals: T-1\nmoves_to: {moves_to}\nwhere: [x]\ngate: T1\nvector: v\n---\nB\n"
        )
    }

    fn belief(held_by: &str) -> String {
        format!(
            "---\nid: B-1\nkind: belief\ntitle: b\nstatus: draft\nheld_by: [{held_by}]\n---\nB\n"
        )
    }

    fn level(touches: &[Touch], renamed: bool) -> Result<Significance, Box<dyn std::error::Error>> {
        let (_dir, registry, _index) = style_index()?;
        Ok(significance(&registry, touches, renamed))
    }

    // AC: CE-24.2
    #[test]
    fn canon_truth_before_is_high() -> TestResult {
        let t = [touch(
            P,
            Some(&truth("canon", "hinted")),
            Some(&truth("draft", "hinted")),
        )];
        assert_eq!(level(&t, false)?, Significance::High);
        Ok(())
    }

    #[test]
    fn draft_made_canon_is_high() -> TestResult {
        let t = [touch(
            P,
            Some(&truth("draft", "hinted")),
            Some(&truth("canon", "hinted")),
        )];
        assert_eq!(level(&t, false)?, Significance::High);
        Ok(())
    }

    // AC: CE-24.2
    #[test]
    fn never_truth_after_is_high() -> TestResult {
        let t = [touch(
            P,
            Some(&truth("draft", "hinted")),
            Some(&truth("draft", "never")),
        )];
        assert_eq!(level(&t, false)?, Significance::High);
        Ok(())
    }

    #[test]
    fn never_truth_before_is_high() -> TestResult {
        let t = [touch(P, Some(&truth("draft", "never")), None)];
        assert_eq!(level(&t, false)?, Significance::High);
        Ok(())
    }

    #[test]
    fn canon_record_of_any_kind_is_high() -> TestResult {
        let canon = "---\nid: C-1\nkind: clue\ntitle: c\nstatus: canon\n---\nB\n";
        let t = [touch("lore/clues/C-1.md", Some(canon), Some(canon))];
        assert_eq!(level(&t, false)?, Significance::High);
        Ok(())
    }

    #[test]
    fn locked_style_is_high() -> TestResult {
        let style = |state: &str| format!("---\nid: v\nkind: style\nstate: {state}\n---\nT\n");
        let t = [touch(
            "style/v.md",
            Some(&style("locked")),
            Some(&style("draft")),
        )];
        assert_eq!(level(&t, false)?, Significance::High);
        let draft = [touch(
            "style/v.md",
            Some(&style("draft")),
            Some(&style("draft")),
        )];
        assert_eq!(level(&draft, false)?, Significance::Low);
        Ok(())
    }

    #[test]
    fn formalism_path_is_high() -> TestResult {
        let t = [touch(
            "canon/formalism/E8.md",
            None,
            Some("---\nid: E8\n---\n"),
        )];
        assert_eq!(level(&t, false)?, Significance::High);
        Ok(())
    }

    #[test]
    fn deleted_record_is_medium() -> TestResult {
        let t = [touch("lore/clues/C-1.md", Some(&clue("hinted", "t")), None)];
        assert_eq!(level(&t, false)?, Significance::Medium);
        Ok(())
    }

    #[test]
    fn renamed_is_medium() -> TestResult {
        let text = clue("hinted", "t");
        let t = [touch("lore/clues/C-1.md", Some(&text), Some(&text))];
        assert_eq!(level(&t, true)?, Significance::Medium);
        assert_eq!(level(&t, false)?, Significance::Low);
        Ok(())
    }

    #[test]
    fn reveal_fields_change_is_medium() -> TestResult {
        let moved = [touch(
            "lore/clues/C-1.md",
            Some(&clue("hinted", "t")),
            Some(&clue("suspected", "t")),
        )];
        assert_eq!(level(&moved, false)?, Significance::Medium);
        let held = [touch(
            "lore/beliefs/B-1.md",
            Some(&belief("a")),
            Some(&belief("a, b")),
        )];
        assert_eq!(level(&held, false)?, Significance::Medium);
        let aim = [touch(
            P,
            Some(&truth("draft", "hinted")),
            Some(&truth("draft", "confirmed")),
        )];
        assert_eq!(level(&aim, false)?, Significance::Medium);
        Ok(())
    }

    #[test]
    fn everything_else_is_low() -> TestResult {
        let t = [
            touch(
                "lore/clues/C-1.md",
                Some(&clue("hinted", "old")),
                Some(&clue("hinted", "new")),
            ),
            touch("notes/n.md", None, Some("no front matter")),
        ];
        assert_eq!(level(&t, false)?, Significance::Low);
        Ok(())
    }

    #[test]
    fn highest_touch_wins() -> TestResult {
        let t = [
            touch("lore/clues/C-1.md", Some(&clue("hinted", "t")), None),
            touch(
                P,
                Some(&truth("canon", "hinted")),
                Some(&truth("canon", "hinted")),
            ),
        ];
        assert_eq!(level(&t, false)?, Significance::High);
        Ok(())
    }
}
