//! The kind of a record text: the one place that reads the `kind` field and looks it up.

use theos_content::yaml::Value;
use theos_content::{KindRegistry, KindSpec, Record};

/// The spec of the kind the `kind` scalar of `record` names; `None` when the front matter does
/// not parse, has no `kind` scalar, or names a kind `registry` does not know.
#[must_use]
pub(crate) fn kind_spec<'r>(record: &Record, registry: &'r KindRegistry) -> Option<&'r KindSpec> {
    let front = record.front_matter().ok()?;
    match &front.get("kind")?.value {
        Value::Scalar(scalar) => registry.kind(&scalar.text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;

    #[test]
    fn kind_spec_reads_the_kind_scalar() -> TestResult {
        let registry = theos_content::parts::builtin()?;
        let npc = Record::parse("---\nid: x\nkind: npc\n---\n")?;
        assert_eq!(kind_spec(&npc, &registry).map(|s| s.name), Some("npc"));
        let unknown = Record::parse("---\nid: x\nkind: nothing-such\n---\n")?;
        assert!(kind_spec(&unknown, &registry).is_none());
        let listed = Record::parse("---\nid: x\nkind: [npc]\n---\n")?;
        assert!(kind_spec(&listed, &registry).is_none());
        Ok(())
    }
}
