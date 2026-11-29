//! The links of a record text with the slots they fill, for callers that hold text, not an index.

use crate::check::check_record;
use crate::index::rows::rows;
use crate::index::slots::Slot;
use crate::kinds::KindRegistry;
use crate::text::Span;

/// A link of a record with the slot it fills.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlottedLink {
    /// Where the link sits.
    pub slot: Slot,
    /// The id it points at.
    pub target: String,
    /// The text after `#`.
    pub fragment: Option<String>,
    /// The scalar in the front matter, or the whole `[[…]]` in the body.
    pub span: Span,
}

/// The links of the record text `text` at `path`, in file order (front matter first, then body),
/// with their slots: the same slots the index stores (P03 `index::rows`). A text that does not
/// parse gives no links.
#[must_use]
pub fn links_with_slots(path: &str, text: &str, registry: &KindRegistry) -> Vec<SlottedLink> {
    let checked = check_record(registry, path, text.as_bytes());
    rows(path, checked, registry)
        .links
        .into_iter()
        .map(|link| SlottedLink {
            slot: link.slot,
            target: link.target,
            fragment: link.fragment,
            span: link.span,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::builtin;

    type Res = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn slots_match_the_index_rows() -> Res {
        // AC: CE-35.1
        let text = "---\n# synthetic fixture (P12), not canon\nid: x\nkind: npc\n\
            title: Synthetic\nhome: \"[[f04]]\"\nlens:\n  rejects: [B-016]\n---\n\
            > [!voice] [[mother-ilse]] · [[B-016]]\n> Words.\n\nprose [[T-012]]\n";
        let links = links_with_slots("codex/x.md", text, &builtin()?);
        let slots: Vec<_> = links.iter().map(|l| l.slot.clone()).collect();
        assert_eq!(
            slots,
            [
                Slot::Field("home".to_owned()),
                Slot::LensEntry("rejects".to_owned()),
                Slot::VoiceSpeaker,
                Slot::VoiceBelief,
                Slot::Mention,
            ]
        );
        assert_eq!(links[4].target, "T-012");
        Ok(())
    }

    #[test]
    fn beat_attribute_slot() -> Res {
        // AC: CE-35.1
        let text = "---\n# synthetic fixture (P12), not canon\nid: S-930\nkind: script\n\
            title: synthetic script\n---\n## Beat 1 — Arrival\nat:: [[f04]]\n";
        let links = links_with_slots("story/scripts/S-930.md", text, &builtin()?);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].slot, Slot::Beat("at".to_owned()));
        assert_eq!(links[0].span.get(text), Some("[[f04]]"));
        Ok(())
    }

    #[test]
    fn broken_text_gives_no_links() -> Res {
        // AC: CE-35.1
        let text = "---\nid: x\nkind: npc\nhome: \"[[f04]]\"\n";
        assert_eq!(links_with_slots("codex/x.md", text, &builtin()?), vec![]);
        Ok(())
    }
}
