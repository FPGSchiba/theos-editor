// The commit that `--version` reports. Not a module of `theos-studio`: the `build.rs` of each
// binary includes this file (`include!("../theos-studio/build_commit.rs");`) and calls
// `emit_commit()`. Build scripts run on the host and use only `std`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs git in `dir` and returns its trimmed stdout, or `None` on any failure.
fn git_output(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).current_dir(dir).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// `git rev-parse --git-path <name>`, joined to `dir` because git answers relative to it.
fn git_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(git_output(dir, &["rev-parse", "--git-path", name])?);
    Some(dir.join(path))
}

/// Prints one `cargo:` line; a closed stdout is not worth failing the build.
fn cargo_line(line: &str) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn rerun_if_changed(path: &Path) {
    // A missing watched path is always dirty to cargo; only watch what exists.
    if !path.exists() {
        return;
    }
    cargo_line(&format!("cargo:rerun-if-changed={}", path.display()));
}

/// Sets `THEOS_COMMIT` for `env!` and tells cargo when to run again. Never fails.
fn emit_commit() {
    cargo_line("cargo:rerun-if-env-changed=THEOS_COMMIT");
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let from_env = std::env::var("THEOS_COMMIT")
        .ok()
        .filter(|commit| !commit.trim().is_empty());
    let commit = from_env
        .or_else(|| git_output(&dir, &["rev-parse", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_owned());
    // `logs/HEAD` changes on every commit, checkout and reset, also when the branch's ref lives
    // only in `packed-refs` (after `git gc`), where a new commit touches neither HEAD nor
    // `packed-refs`.
    for name in ["HEAD", "packed-refs", "logs/HEAD"] {
        if let Some(path) = git_path(&dir, name) {
            rerun_if_changed(&path);
        }
    }
    // An attached HEAD moves with its branch's ref; a detached one (a tag build) has none. A
    // packed ref has no loose file yet: its folder then shows the file a commit creates.
    if let Some(reference) = git_output(&dir, &["symbolic-ref", "-q", "HEAD"])
        && let Some(path) = git_path(&dir, &reference)
    {
        if path.exists() {
            rerun_if_changed(&path);
        } else if let Some(folder) = path.parent() {
            rerun_if_changed(folder);
        }
    }
    cargo_line(&format!("cargo:rustc-env=THEOS_COMMIT={commit}"));
}
