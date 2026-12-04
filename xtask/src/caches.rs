//! `cargo xtask prune-caches`: of every family of Actions caches on `main`, keep the newest entry
//! and delete the older ones.
//!
//! A cache key is `<family><hash>`: the same job and OS save under a new key whenever their
//! inputs change, and the entry they replace is of no use any more. GitHub deletes entries only
//! when the repository is over its size limit, and then the least recently used first, which can
//! be the one a job needs. Entries of other refs (pull requests) are not touched.

use std::io::Write;

use crate::github::{ActionsCaches, CacheEntry};
use crate::{Error, Result};

/// The ref whose caches are pruned.
pub const MAIN_REF: &str = "refs/heads/main";

/// The key prefix of every family of caches the workflows save, one per job and OS. No family is
/// a prefix of another.
pub const FAMILIES: [&str; 15] = [
    "v0-rust-gate-",
    "v0-rust-test-",
    "v0-rust-coverage-",
    "v0-rust-slow-",
    "v0-rust-windows-build-",
    "v0-rust-windows-checks-",
    "v0-rust-macos-build-",
    "v0-rust-macos-checks-",
    "v0-rust-macos-intel-build-",
    "v0-rust-macos-intel-checks-",
    "xtask-bin-Linux-",
    "ui-Linux-",
    "ui-Windows-",
    "ui-macOS-",
    "linux-packages-Linux-",
];

/// The entries of `family` that a newer entry of it replaces: all but the newest by `created_at`.
#[must_use]
pub fn stale<'a>(family: &str, entries: &'a [CacheEntry]) -> Vec<&'a CacheEntry> {
    let mut own: Vec<&CacheEntry> = entries
        .iter()
        .filter(|entry| entry.key.starts_with(family))
        .collect();
    own.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    own.into_iter().skip(1).collect()
}

/// Prunes every family on [`MAIN_REF`] and says what it kept and deleted, one line per entry.
/// A delete that fails is reported and the others still run. Returns `false` if any failed.
///
/// # Errors
///
/// Fails when a list cannot be read or the output cannot be written.
pub fn run(caches: &dyn ActionsCaches, out: &mut dyn Write) -> Result<bool> {
    let mut clean = true;
    for family in FAMILIES {
        let entries = caches.list_caches(MAIN_REF, family)?;
        let old = stale(family, &entries);
        for entry in entries.iter().filter(|entry| !old.contains(entry)) {
            say(out, &format!("kept {}", entry.key))?;
        }
        for entry in old {
            match caches.delete_cache(entry.id) {
                Ok(()) => say(out, &format!("deleted {}", entry.key))?,
                Err(error) => {
                    clean = false;
                    say(out, &format!("failed {}: {error}", entry.key))?;
                }
            }
        }
    }
    Ok(clean)
}

fn say(out: &mut dyn Write, line: &str) -> Result<()> {
    writeln!(out, "{line}").map_err(|source| Error::Io {
        path: "stdout".into(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::fake::{Call, FakeGitHub};

    fn entry(id: u64, key: &str, created_at: &str) -> CacheEntry {
        CacheEntry {
            id,
            key: key.to_owned(),
            created_at: created_at.to_owned(),
        }
    }

    fn ids(entries: &[&CacheEntry]) -> Vec<u64> {
        entries.iter().map(|entry| entry.id).collect()
    }

    // AC: CE-08T.1
    #[test]
    fn only_the_older_entries_of_a_family_go() {
        let entries = [
            entry(1, "v0-rust-gate-a", "2026-12-01T10:00:00Z"),
            entry(2, "v0-rust-gate-c", "2026-12-03T10:00:00Z"),
            entry(3, "v0-rust-gate-b", "2026-12-02T10:00:00Z"),
        ];
        assert_eq!(ids(&stale("v0-rust-gate-", &entries)), [3, 1]);
    }

    // AC: CE-08T.1
    #[test]
    fn an_entry_of_another_family_is_untouched() {
        let entries = [
            entry(1, "v0-rust-macos-build-a", "2026-12-01T10:00:00Z"),
            entry(2, "v0-rust-macos-intel-build-a", "2026-12-02T10:00:00Z"),
        ];
        let none = Vec::<u64>::new();
        assert_eq!(ids(&stale("v0-rust-macos-build-", &entries)), none);
        assert_eq!(ids(&stale("v0-rust-macos-intel-build-", &entries)), none);
    }

    // AC: CE-08T.1
    #[test]
    fn no_family_is_a_prefix_of_another() {
        for a in FAMILIES {
            for b in FAMILIES {
                assert!(a == b || !b.starts_with(a), "{a} is a prefix of {b}");
            }
        }
    }

    fn two_gate_entries() -> FakeGitHub {
        FakeGitHub::new()
            .with_cache(MAIN_REF, 1, "v0-rust-gate-old", "2026-12-01T10:00:00Z")
            .with_cache(MAIN_REF, 2, "v0-rust-gate-new", "2026-12-02T10:00:00Z")
    }

    // AC: CE-08T.1
    #[test]
    fn run_lists_main_only() -> Result<()> {
        let gh = two_gate_entries().with_cache(
            "refs/pull/5/merge",
            3,
            "v0-rust-gate-pr",
            "2026-12-01T09:00:00Z",
        );
        let mut out = Vec::new();
        assert!(run(&gh, &mut out)?);
        let lists: Vec<Call> = gh
            .calls()
            .into_iter()
            .filter(|call| matches!(call, Call::ListCaches(..)))
            .collect();
        assert_eq!(lists.len(), FAMILIES.len());
        for (call, family) in lists.iter().zip(FAMILIES) {
            let expected = Call::ListCaches(MAIN_REF.to_owned(), family.to_owned());
            assert_eq!(*call, expected);
        }
        assert_eq!(gh.current_cache_ids(), [2, 3], "a pull request's stays");
        assert_eq!(
            String::from_utf8_lossy(&out),
            "kept v0-rust-gate-new\ndeleted v0-rust-gate-old\n"
        );
        Ok(())
    }

    // AC: CE-08T.1
    #[test]
    fn a_failed_delete_fails_the_run_but_not_the_rest() -> Result<()> {
        let gh = two_gate_entries()
            .with_cache(MAIN_REF, 4, "v0-rust-test-old", "2026-12-01T10:00:00Z")
            .with_cache(MAIN_REF, 5, "v0-rust-test-new", "2026-12-02T10:00:00Z")
            .with_undeletable_cache(1);
        let mut out = Vec::new();
        assert!(!run(&gh, &mut out)?);
        assert_eq!(gh.current_cache_ids(), [1, 2, 5], "the test entry went");
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("failed v0-rust-gate-old"), "{text}");
        assert!(text.contains("deleted v0-rust-test-old"), "{text}");
        Ok(())
    }
}
