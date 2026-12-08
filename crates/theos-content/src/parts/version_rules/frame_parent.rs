//! `version/frame-parent`: `frame.parent` of a map version names a map version (data model §8:
//! the map-version the child map sits in).
//!
//! `frame` is an open map, so its `parent` is no link of the index; this rule reads the value and
//! resolves the id itself.

use crate::finding::{Finding, Severity};
use crate::lore::{Context, FactError, LoreRule, On, Subject};
use crate::rules::RuleClass;

/// The rule with the id and severity of the findings.
const RULE: LoreRule = frame_parent(&[]);

/// The rule on the versions `on`: `frame.parent` names no record or none of the version's kind.
pub(crate) const fn frame_parent(on: &'static [&'static str]) -> LoreRule {
    LoreRule {
        id: "version/frame-parent",
        severity: Severity::Error,
        class: RuleClass::Fixed,
        on: On::Kinds(on),
        run: check,
    }
}

/// Skips a version without a valid scalar `frame.parent`.
fn check(ctx: &mut Context<'_>, subject: &Subject) -> Result<Vec<Finding>, FactError> {
    let Subject::Record(record) = subject else {
        return Ok(Vec::new());
    };
    let Some(kind) = record.kind.as_deref() else {
        return Ok(Vec::new());
    };
    let Some(value) = record.values.iter().find(|value| {
        value.field == "frame"
            && value.entry.as_deref() == Some("parent")
            && value.item.is_none()
            && value.valid
    }) else {
        return Ok(Vec::new());
    };
    let Some(target) = value.text.as_deref().filter(|text| !text.is_empty()) else {
        return Ok(Vec::new());
    };
    let found = ctx.records(target)?;
    let message = if found.is_empty() {
        format!("`frame.parent` `{target}` names no record")
    } else if found.iter().any(|f| f.kind.as_deref() == Some(kind)) {
        return Ok(Vec::new());
    } else {
        format!("`frame.parent` `{target}` is not a map version")
    };
    Ok(vec![subject.finding(
        &RULE,
        value.span,
        value.position,
        message,
    )])
}
