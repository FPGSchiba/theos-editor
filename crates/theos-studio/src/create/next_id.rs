//! The id of a new record: the given one when it fits, else the next number of a numbered kind.

use std::ops::RangeInclusive;
use std::path::Path;

use theos_content::{Index, KindRegistry, KindSpec};

use crate::session::ids;

use super::{CreateError, IdSource, RecordRequest};

/// The id of the new record of `spec` under `request` and `source`.
///
/// # Errors
///
/// [`CreateError::IdDoesNotFit`] when a given id breaks the id rule, [`CreateError::NeedsId`] when
/// there is nothing to count on, [`CreateError::Index`] when the index fails.
pub(super) fn choose_id(
    root: &Path,
    registry: &KindRegistry,
    index: &Index,
    spec: &KindSpec,
    request: &RecordRequest,
    source: IdSource,
) -> Result<String, CreateError> {
    let needs_id = || CreateError::NeedsId {
        kind: spec.name.to_owned(),
    };
    match source {
        IdSource::Given => {
            let id = request.id.as_deref().ok_or_else(needs_id)?;
            if !registry.id_fits(spec.name, id) {
                return Err(CreateError::IdDoesNotFit {
                    kind: spec.name.to_owned(),
                    id: id.to_owned(),
                    says: spec.id.says.to_owned(),
                });
            }
            Ok(id.to_owned())
        }
        IdSource::NextFree => {
            let prefix = spec.id.number_prefix().ok_or_else(needs_id)?;
            let records = index.records()?;
            Ok(next_id(
                records.iter().map(|r| r.id.as_str()),
                prefix,
                &skipped(root, prefix)?,
            ))
        }
    }
}

/// The numbers of `prefix` (`T-`) that nobody may take, as ranges: the blocks sessions hold and
/// everything up to the high-water mark of sessions' reservations.
fn skipped(root: &Path, prefix: &str) -> Result<Vec<RangeInclusive<u64>>, CreateError> {
    let key = prefix.trim_end_matches('-');
    Ok(ids::reserved(root)?
        .into_iter()
        .filter(|(held, _)| held == key)
        .map(|(_, [first, last])| first..=last)
        .collect())
}

/// One above the highest number among `ids` that are `prefix` and digits, padded to the widest of
/// them and at least three digits, moved past every range of `skip`; `<prefix>001` when there is
/// none.
pub(super) fn next_id<'a>(
    ids: impl Iterator<Item = &'a str>,
    prefix: &str,
    skip: &[RangeInclusive<u64>],
) -> String {
    let mut highest = 0_u64;
    let mut width = 3;
    for number in ids.filter_map(|id| id.strip_prefix(prefix)) {
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(value) = number.parse::<u64>() {
            highest = highest.max(value);
            width = width.max(number.len());
        }
    }
    let mut next = highest + 1;
    while let Some(range) = skip.iter().find(|range| range.contains(&next)) {
        next = range.end() + 1;
    }
    format!("{prefix}{next:0width$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_id_is_one_above_the_highest() {
        let next = |ids: &[&str], prefix: &str| next_id(ids.iter().copied(), prefix, &[]);
        assert_eq!(next(&["T-001", "T-012", "T-003"], "T-"), "T-013");
        assert_eq!(next(&["T-999"], "T-"), "T-1000");
        assert_eq!(next(&["T-0099"], "T-"), "T-0100");
        assert_eq!(next(&[], "T-"), "T-001");
        assert_eq!(next(&["C-040", "x"], "T-"), "T-001");
        assert_eq!(next(&["T-01a", "T-", "T-002"], "T-"), "T-003");
    }

    #[test]
    fn next_id_moves_past_skipped_ranges() {
        let next =
            |ids: &[&str], skip: &[RangeInclusive<u64>]| next_id(ids.iter().copied(), "T-", skip);
        assert_eq!(next(&["T-004"], &[5..=104, 300..=310]), "T-105");
        assert_eq!(next(&["T-004"], &[5..=104, 105..=110]), "T-111");
        assert_eq!(next(&["T-004"], &[50..=60, 70..=80]), "T-005");
        // The high-water mark `[1, mark]` with overlapping and adjacent blocks, in any order.
        let ranges = [301..=400, 1..=100, 50..=300];
        assert_eq!(next(&["T-004"], &ranges), "T-401");
    }
}
