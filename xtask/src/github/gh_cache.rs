//! The Actions caches through `gh cache list` and `gh cache delete`.
//!
//! The list is asked for already sorted and as JSON; the answer is read by `serde_json`. An error
//! names the call and the exit status of `gh`, never what it printed.

use std::ffi::OsStr;

use serde::Deserialize;

use super::gh_cli::run_program;
use super::{CacheEntry, failed};
use crate::Result;

/// The most entries one family is asked for: more than any family keeps.
const LIMIT: &str = "100";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: u64,
    key: String,
    created_at: String,
}

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

/// The arguments after `gh` that list the caches of `git_ref` whose key starts with `prefix`,
/// newest first.
pub(super) fn list_args(repo: &str, git_ref: &str, prefix: &str) -> Vec<String> {
    args(&[
        "cache",
        "list",
        "-R",
        repo,
        "--ref",
        git_ref,
        "--key",
        prefix,
        "--sort",
        "created_at",
        "--order",
        "desc",
        "--limit",
        LIMIT,
        "--json",
        "id,key,createdAt",
    ])
}

/// The arguments after `gh` that delete the cache `id`.
pub(super) fn delete_args(repo: &str, id: u64) -> Vec<String> {
    args(&["cache", "delete", &id.to_string(), "-R", repo])
}

/// The entries in `json`, which is the output of `gh cache list --json id,key,createdAt`.
pub(super) fn read_list(request: &str, json: &str) -> Result<Vec<CacheEntry>> {
    let items: Vec<Item> = serde_json::from_str(json)
        .map_err(|_| failed(request, "the answer is not what was asked for"))?;
    Ok(items
        .into_iter()
        .map(|item| CacheEntry {
            id: item.id,
            key: item.key,
            created_at: item.created_at,
        })
        .collect())
}

/// The caches of `git_ref` in `repo` whose key starts with `prefix`.
pub(super) fn list(repo: &str, git_ref: &str, prefix: &str) -> Result<Vec<CacheEntry>> {
    let request = "gh cache list";
    let json = run_program(
        OsStr::new("gh"),
        &list_args(repo, git_ref, prefix),
        request,
        None,
    )?;
    read_list(request, &json)
}

/// Deletes the cache `id` of `repo`.
pub(super) fn delete(repo: &str, id: u64) -> Result<()> {
    run_program(
        OsStr::new("gh"),
        &delete_args(repo, id),
        "gh cache delete",
        None,
    )
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC: CE-08T.1
    #[test]
    fn the_list_is_read_with_its_ids_keys_and_times() -> Result<()> {
        let json = r#"[{"id":7,"key":"v0-rust-gate-abc","createdAt":"2026-12-01T10:00:00Z"}]"#;
        let entries = read_list("gh cache list", json)?;
        assert_eq!(
            entries,
            [CacheEntry {
                id: 7,
                key: "v0-rust-gate-abc".to_owned(),
                created_at: "2026-12-01T10:00:00Z".to_owned(),
            }]
        );
        Ok(())
    }

    #[test]
    fn an_answer_that_is_not_a_list_is_an_error_that_quotes_nothing() {
        let error = read_list("gh cache list", "secret words").map(drop);
        let text = error.map_or_else(|e| e.to_string(), |()| String::new());
        assert!(text.contains("gh cache list"), "{text}");
        assert!(!text.contains("secret"), "{text}");
    }
}
