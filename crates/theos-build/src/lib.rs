//! Build-script code shared by the binaries (G4: a build-dependency of the binaries only).
//!
//! The gate allows build-script code only in a crate's own `build.rs` or `src/` (no `include!`),
//! so the binaries share it through this crate. [`emit_commit`] gives `--version` its commit
//! (P49 §5.9): a binary's `build.rs` is `fn main() { theos_build::emit_commit(); }` and its code
//! reads `env!("THEOS_COMMIT")`.
//!
//! The decisions live in the private module `commit` as pure functions over a git runner and an
//! existence check; this file only wires the real `git` program (G6) and prints. Build scripts
//! run on the host, so the crate uses only `std`.

mod commit;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Sets `THEOS_COMMIT` for `env!` and tells cargo when to run the build script again.
///
/// The commit is a non-blank `THEOS_COMMIT` from the environment, else `git rev-parse HEAD` in
/// `CARGO_MANIFEST_DIR`, else `unknown`. Cargo reruns the script when `THEOS_COMMIT` changes and
/// when the existing files that `git rev-parse --git-path` names for `HEAD`, `packed-refs`,
/// `logs/HEAD` and an attached `HEAD`'s ref (or that ref's folder while it is packed) change.
/// Never panics and never fails the build.
pub fn emit_commit() {
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let env_commit = std::env::var("THEOS_COMMIT").ok();
    let lines = commit::cargo_lines(&dir, env_commit.as_deref(), &run_git, &|path| path.exists());
    write_lines(&mut std::io::stdout(), &lines);
}

/// Writes one line each; a closed output is not worth failing the build.
fn write_lines(out: &mut impl Write, lines: &[String]) {
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
}

/// Runs git in `dir` and returns its trimmed stdout, or `None` on any failure or empty output.
fn run_git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn the_real_git_names_a_forty_hex_commit_of_this_checkout() {
        let commit = commit::commit(&manifest_dir(), None, &run_git);
        assert_eq!(commit.len(), 40, "{commit}");
        assert!(commit.chars().all(|c| c.is_ascii_hexdigit()), "{commit}");
    }

    #[test]
    fn the_real_git_watches_an_existing_head() {
        let lines = commit::cargo_lines(&manifest_dir(), None, &run_git, &|path| path.exists());
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("cargo:rerun-if-changed=") && line.ends_with("HEAD")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_failing_git_command_gives_none() {
        let folder = manifest_dir();
        // An unknown command fails, and so does a missing git.
        assert_eq!(run_git(&folder, &["no-such-command-xyz"]), None);
    }

    #[test]
    fn a_missing_folder_gives_none() {
        let missing = manifest_dir().join("no-such-folder");
        assert_eq!(run_git(&missing, &["rev-parse", "HEAD"]), None);
    }

    #[test]
    fn the_lines_are_written_one_per_line() {
        let mut out = Vec::new();
        write_lines(&mut out, &["a".to_owned(), "b".to_owned()]);
        assert_eq!(out, b"a\nb\n");
    }

    #[test]
    fn emit_commit_does_not_panic() {
        emit_commit();
    }
}
