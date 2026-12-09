//! Run ids: `r-<yyyymmdd>-<hhmmss>-<4 hex>` in UTC, sortable by time.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::session::rfc3339;

/// A new run id for `now`. The hex comes from std's `RandomState`, whose keys the OS random
/// source seeds, hashing the time; a clash within one second is handled by the caller, which
/// takes another id when the folder exists.
#[must_use]
pub(super) fn new_id(now: SystemTime) -> String {
    let digits: String = rfc3339(now).chars().filter(char::is_ascii_digit).collect();
    let (date, time) = digits.split_at(8.min(digits.len()));
    let nanos = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let hash = RandomState::new().hash_one(nanos);
    format!("r-{date}-{time}-{:04x}", hash & 0xffff)
}

/// Whether `id` can name a run folder: letters, digits and `-` only, so it never leaves the runs
/// folder.
#[must_use]
pub(super) fn is_valid(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn ids_carry_the_utc_time_and_four_hex() {
        let id = new_id(UNIX_EPOCH + Duration::from_secs(1_700_000_000));
        assert!(id.starts_with("r-20231114-221320-"), "{id}");
        let hex = id.rsplit('-').next().unwrap_or_default();
        assert_eq!(hex.len(), 4);
        assert!(hex.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(is_valid(&id));
    }

    #[test]
    fn ids_that_leave_the_folder_are_invalid() {
        for id in ["", "..", "../x", "a/b", "a\\b", "r-1 2"] {
            assert!(!is_valid(id), "{id}");
        }
    }
}
