//! The input hash of the slow tests (spec §5.5): SHA-256 over a sorted, canonical text of every
//! input that can change a slow test's outcome. CI skips the slow tests on a pull request whose
//! hash equals that of an earlier full pass, so a missed input would let a stale pass hide a
//! failure; an input that is hashed but cannot change the outcome only reruns the tests.
//!
//! The lines, one per input:
//!
//! 1. `version <HASH_VERSION>`;
//! 2. `blob <path> <blob id>` for every file tracked at `HEAD` (`git ls-tree -r`) under the
//!    folder of each member with slow tests and each member they depend on ([`watched_dirs`]),
//!    every file they include by literal path ([`watched_includes`]), every path of [`ALWAYS`],
//!    and every path of [`CI_FILES`]; the paths are git's, with `/`, on every OS;
//! 3. `manifest <text>`: the root `Cargo.toml` as [`manifest::canonical`] writes it, with `\`
//!    and line ends escaped as `\\` and `\n`; `manifest none` without the file and
//!    `manifest unparsable` when it does not parse;
//! 4. `graph <package> <entry>` for every entry of the build graph of each member with slow tests
//!    ([`graph::read`]), `graph <package> none` for one the metadata lacks;
//! 5. `tool cargo-nextest <pin>` from `gate/tools.toml` ([`tools::load_pins`]);
//! 6. `runner <os> <arch>`, the `RUNNER_OS` and `RUNNER_ARCH` of the runner ([`Runner`]).
//!
//! The manifest and the graph are read from the checkout at `root`, the blobs from its `HEAD`:
//! in CI both are the commit under test.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::io::ErrorKind;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::{ALWAYS, Member, graph, manifest, slow_packages, watched_dirs, watched_includes};
use crate::git::Git;
use crate::tools;
use crate::{Error, Result};

/// Raised whenever the hash scheme, or the way the slow tests are built and run, changes.
pub const HASH_VERSION: u32 = 1;

/// The CI files that build and run the slow tests, hashed as blobs.
pub const CI_FILES: [&str; 3] = [
    ".github/workflows/ci.yml",
    ".github/actions/setup/",
    ".github/actions/xtask/",
];

/// The nextest pin of `gate/tools.toml` the slow tests run with.
const NEXTEST: &str = "cargo-nextest";

/// Where the hash runs: `RUNNER_OS` and `RUNNER_ARCH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runner {
    /// The operating system, such as `Linux`.
    pub os: String,
    /// The architecture, such as `X64`.
    pub arch: String,
}

/// The canonical lines of spec §5.5 for the workspace at `root` on `runner`, sorted and without
/// duplicates.
///
/// # Errors
///
/// Fails when git cannot list the files at `HEAD`, the root `Cargo.toml` exists but cannot be
/// read, cargo cannot give the metadata, or `gate/tools.toml` cannot be read or lacks the
/// nextest pin.
pub fn input_lines(root: &Path, members: &[Member], runner: &Runner) -> Result<Vec<String>> {
    let mut lines = BTreeSet::new();
    lines.insert(format!("version {HASH_VERSION}"));
    lines.extend(blob_lines(root, members)?);
    lines.insert(manifest_line(root)?);
    lines.extend(graph_lines(root, members)?);
    lines.insert(tool_line(root)?);
    lines.insert(format!("runner {} {}", runner.os, runner.arch));
    Ok(lines.into_iter().collect())
}

/// SHA-256 over the sorted lines joined with `\n`, as 64 lower-case hex digits.
#[must_use]
pub fn hash_of(lines: &[String]) -> String {
    let mut sorted: Vec<&str> = lines.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    let digest = Sha256::digest(sorted.join("\n").as_bytes());
    digest
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// The input hash of the slow tests: [`hash_of`] the [`input_lines`].
///
/// # Errors
///
/// As [`input_lines`].
pub fn input_hash(root: &Path, members: &[Member], runner: &Runner) -> Result<String> {
    Ok(hash_of(&input_lines(root, members, runner)?))
}

/// The `blob` lines: every file at `HEAD` under the watched folders, the watched includes,
/// [`ALWAYS`] and [`CI_FILES`], listed by one `git ls-tree`.
fn blob_lines(root: &Path, members: &[Member]) -> Result<Vec<String>> {
    let dirs = watched_dirs(members);
    let includes = watched_includes(members, &dirs);
    let paths: Vec<String> = dirs
        .iter()
        .map(|dir| {
            if dir.is_empty() {
                ".".to_owned()
            } else {
                format!("{dir}/")
            }
        })
        .chain(includes)
        .chain(ALWAYS.iter().map(|path| (*path).to_owned()))
        .chain(CI_FILES.iter().map(|path| (*path).to_owned()))
        .collect();
    Ok(Git::new(root)
        .ls_tree("HEAD", &paths)?
        .into_iter()
        .map(|(path, id)| format!("blob {path} {id}"))
        .collect())
}

/// The `manifest` line of the root `Cargo.toml`.
fn manifest_line(root: &Path) -> Result<String> {
    let path = root.join("Cargo.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(source) if source.kind() == ErrorKind::NotFound => {
            return Ok("manifest none".to_owned());
        }
        Err(source) => return Err(Error::Io { path, source }),
    };
    Ok(match manifest::canonical(&text) {
        // The escapes keep the line one line, and different texts different lines.
        Some(canonical) => format!(
            "manifest {}",
            canonical.replace('\\', "\\\\").replace('\n', "\\n")
        ),
        None => "manifest unparsable".to_owned(),
    })
}

/// The `graph` lines of the members with slow tests.
fn graph_lines(root: &Path, members: &[Member]) -> Result<Vec<String>> {
    let graphs = graph::read(root, &slow_packages(members))?;
    Ok(graphs
        .into_iter()
        .flat_map(|(package, entries)| match entries {
            Some(entries) => entries
                .into_iter()
                .map(|entry| format!("graph {package} {entry}"))
                .collect::<Vec<_>>(),
            None => vec![format!("graph {package} none")],
        })
        .collect())
}

/// The `tool` line of the nextest pin.
fn tool_line(root: &Path) -> Result<String> {
    let pin = tools::load_pins(root)?
        .into_iter()
        .find(|pin| pin.name == NEXTEST)
        .ok_or_else(|| Error::Missing {
            what: format!("the {NEXTEST} pin in gate/tools.toml"),
        })?;
    Ok(format!("tool {NEXTEST} {}", pin.version))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    // AC: CE-08S.4
    #[test]
    fn a_hash_is_64_lower_case_hex_digits() {
        let hash = hash_of(&lines(&["version 1"]));
        assert_eq!(hash.len(), 64, "{hash}");
        assert!(
            hash.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "{hash}"
        );
    }

    // AC: CE-08S.4
    #[test]
    fn a_hash_does_not_depend_on_the_order_of_the_lines() {
        assert_eq!(
            hash_of(&lines(&["version 1", "runner Linux X64"])),
            hash_of(&lines(&["runner Linux X64", "version 1"]))
        );
    }

    // AC: CE-08S.4
    #[test]
    fn a_hash_changes_with_any_line() {
        assert_ne!(
            hash_of(&lines(&["version 1", "runner Linux X64"])),
            hash_of(&lines(&["version 2", "runner Linux X64"]))
        );
    }
}
