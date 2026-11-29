//! Patches front-matter fields of an unsaved text, leaving every other byte as it is.

use theos_content::yaml::Value;
use theos_content::{Order, PatchError, PatchOp, Record, RecordEditError};

use crate::{StudioError, Workspace};

/// Applies `ops` to the record text `text` at `path` and returns the new LF text. New fields are
/// placed by the order of the record's kind (an unknown kind has no order of its own).
///
/// # Errors
/// [`StudioError::Patch`] when the text is not a record or an op is refused; the text is not
/// changed then.
pub fn patch(
    ws: &Workspace,
    path: &str,
    text: &str,
    ops: &[PatchOp],
) -> Result<String, StudioError> {
    let fail = |source| StudioError::Patch {
        path: path.to_owned(),
        source,
    };
    let record =
        Record::parse(text).map_err(|e| fail(PatchError::Edit(RecordEditError::Record(e))))?;
    let order = order_of(&record, ws);
    let patched = record.patch(ops, &order).map_err(fail)?;
    Ok(patched.text().to_owned())
}

/// The order of the kind named by the `kind` field, or the default order.
fn order_of(record: &Record, ws: &Workspace) -> Order {
    let kind = record
        .front_matter()
        .ok()
        .and_then(|front| front.get("kind"))
        .and_then(|field| match &field.value {
            Value::Scalar(scalar) => ws.registry().kind(&scalar.text),
            _ => None,
        });
    kind.map_or_else(Order::default, theos_content::KindSpec::order)
}

#[cfg(test)]
mod tests {
    use theos_content::yaml::RawValue;

    use super::*;
    use crate::test_support::{TestResult, editor_codex_workspace};

    const CHOIR: &str = "world/hearth/f04-choir-hall.md";

    fn set(key: &str, value: &str) -> PatchOp {
        PatchOp::Set {
            key: key.to_owned(),
            value: RawValue::Text(value.to_owned()),
        }
    }

    #[test]
    fn patch_changes_only_the_field() -> TestResult {
        // AC: CE-34.1
        let (_dir, ws) = editor_codex_workspace()?;
        let before = String::from_utf8(ws.read(CHOIR)?.ok_or("missing")?.0)?;
        let after = patch(&ws, CHOIR, &before, &[set("status", "canon")])?;
        assert_ne!(before, after);
        let prefix = before
            .bytes()
            .zip(after.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = before.as_bytes()[prefix..]
            .iter()
            .rev()
            .zip(after.as_bytes()[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let changed_before = &before[prefix..before.len() - suffix];
        let changed_after = &after[prefix..after.len() - suffix];
        // Only the status line differs: neither side spans a line break.
        assert!(!changed_before.contains('\n'), "{changed_before:?}");
        assert!(!changed_after.contains('\n'), "{changed_after:?}");
        let line = after
            .lines()
            .find(|l| l.starts_with("status:"))
            .ok_or("no status")?;
        assert_eq!(line, "status: canon");
        Ok(())
    }

    #[test]
    fn patch_refused_value_is_an_error() -> TestResult {
        let (_dir, ws) = editor_codex_workspace()?;
        let before = String::from_utf8(ws.read(CHOIR)?.ok_or("missing")?.0)?;
        let refused = patch(&ws, CHOIR, &before, &[set("status", "two\nlines")]);
        assert!(
            matches!(refused, Err(StudioError::Patch { .. })),
            "{refused:?}"
        );
        let broken = patch(&ws, CHOIR, "no front matter", &[set("status", "canon")]);
        assert!(
            matches!(broken, Err(StudioError::Patch { .. })),
            "{broken:?}"
        );
        Ok(())
    }
}
