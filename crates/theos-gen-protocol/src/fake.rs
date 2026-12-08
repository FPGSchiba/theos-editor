//! `fake_generator_path()`: where the fake process generator is, for the tests of this crate and
//! of other crates.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BIN: &str = "theos-fake-generator";

/// The path of the `theos-fake-generator` binary, built on first use.
///
/// When the build fails the returned path does not exist, and the test that spawns it fails with
/// that; [`fake_generator`] gives the reason.
#[must_use]
pub fn fake_generator_path() -> PathBuf {
    match fake_generator() {
        Ok(path) => path,
        Err(error) => {
            tracing::error!(%error, "could not build the fake generator");
            PathBuf::from(BIN)
        }
    }
}

/// Like [`fake_generator_path`], with the reason when the build failed (cargo's stderr).
///
/// The fake is an example of this crate (test infrastructure, never shipped). Builds it with
/// `cargo build -p theos-gen-protocol --example theos-fake-generator --locked` in the profile of
/// the running test binary, into a target folder of its own (`<target>/fake-generator-plain`): the
/// workspace build, or a test that is running the binary it built, is never asked to replace an
/// executable, which Windows refuses. Every caller passes the same arguments, so after the first
/// build the others find it fresh.
///
/// The build is never instrumented for coverage, also when the tests run under `cargo llvm-cov`:
/// it drops the environment that would instrument it (`without_coverage`). Tests stop the
/// fake by killing its process tree, and an instrumented process killed while it writes its
/// profile at exit leaves a corrupt profile that fails the whole coverage merge.
///
/// # Errors
///
/// The text of what failed: `cargo metadata`, or `cargo build` with its stderr.
pub fn fake_generator() -> Result<PathBuf, String> {
    static PATH: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    PATH.get_or_init(build).clone()
}

fn build() -> Result<PathBuf, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let metadata = Command::new(&cargo)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    let value: serde_json::Value =
        serde_json::from_slice(&metadata.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let target = value
        .get("target_directory")
        .and_then(serde_json::Value::as_str)
        .ok_or("cargo metadata names no target_directory")?;
    // `-plain`: cargo's fingerprints do not see cargo-llvm-cov's `RUSTC_WRAPPER` settings, so the
    // older `fake-generator` folder may still hold instrumented dependencies from a coverage run
    // before `without_coverage` existed. A new folder name leaves every such artifact behind.
    let own_target = Path::new(target).join("fake-generator-plain");
    let profile = profile_name();
    let mut build = Command::new(&cargo);
    build
        .args([
            "build",
            "-p",
            "theos-gen-protocol",
            "--example",
            BIN,
            "--locked",
        ])
        .arg("--target-dir")
        .arg(&own_target);
    without_coverage(&mut build);
    match profile.as_str() {
        "debug" => {}
        "release" => {
            build.arg("--release");
        }
        other => {
            build.args(["--profile", other]);
        }
    }
    let output = build.output().map_err(|e| format!("cargo build: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo build ended with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let uplifted = own_target
        .join(profile)
        .join("examples")
        .join(format!("{BIN}{}", std::env::consts::EXE_SUFFIX));
    private_copy(&uplifted, &own_target.join("run"), COPY_PATIENCE)
}

/// How long [`private_copy`] waits for a source that another process is re-linking.
const COPY_PATIENCE: Duration = Duration::from_secs(5);

/// Copies `source` to `<run_root>/<pid>-<nanos>-<n>/<file name>` and returns that path.
///
/// Test processes run in parallel (one process per test under nextest) and each runs the same
/// `cargo build`. Cargo re-links, that is removes and re-creates, the uplifted executable even when
/// the unit is fresh, so for an instant another process's file can be missing (ENOENT on Unix) or
/// locked (a sharing violation on Windows). A process therefore spawns its own copy, which cargo
/// never touches. Only the copy itself can meet the race, so it is retried for `patience`.
fn private_copy(source: &Path, run_root: &Path, patience: Duration) -> Result<PathBuf, String> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let folder = run_root.join(format!(
        "{}-{nanos}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&folder).map_err(|e| format!("create {}: {e}", folder.display()))?;
    let name = source
        .file_name()
        .ok_or_else(|| format!("{} has no file name", source.display()))?;
    let temp = folder.join(format!("tmp-{}", name.to_string_lossy()));
    let started = Instant::now();
    loop {
        match std::fs::copy(source, &temp) {
            Ok(_) => break,
            Err(error) if is_relink_race(&error) && started.elapsed() < patience => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => {
                return Err(format!(
                    "copy {} to {}: {error}",
                    source.display(),
                    temp.display()
                ));
            }
        }
    }
    let target = folder.join(name);
    std::fs::rename(&temp, &target)
        .map_err(|e| format!("rename {} to {}: {e}", temp.display(), target.display()))?;
    Ok(target)
}

/// Whether a failed copy may be the moment another process re-links the source: it is missing, or
/// (Windows, raw error 32) locked by the linker.
fn is_relink_race(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
        || (cfg!(windows) && error.raw_os_error() == Some(32))
}

/// Removes from `command` the environment through which `cargo llvm-cov` instruments a build and
/// names where profiles go, so that a nested `cargo build` makes a plain binary.
///
/// cargo-llvm-cov 0.9 instruments through `RUSTC_WRAPPER` (itself) with `__CARGO_LLVM_COV_*`
/// settings, and sets `CARGO_LLVM_COV*` and `LLVM_PROFILE_FILE`; older versions and manual setups
/// put `-C instrument-coverage` into one of the `RUSTFLAGS` variables. `RUSTC_WRAPPER` is dropped
/// only when it is cargo-llvm-cov's, and a `RUSTFLAGS` variable only when it instruments, so
/// other wrappers and flags still apply.
fn without_coverage(command: &mut Command) {
    let llvm_cov_wrapper = std::env::var_os("__CARGO_LLVM_COV_RUSTC_WRAPPER").is_some();
    for (name, value) in std::env::vars_os() {
        let Some(original) = name.to_str() else {
            continue;
        };
        // Windows keeps the spelling a variable was set with and ignores case when it looks one up.
        let name = original.to_ascii_uppercase();
        let drop = name == "LLVM_PROFILE_FILE"
            || name.starts_with("CARGO_LLVM_COV")
            || name.starts_with("__CARGO_LLVM_COV")
            || (llvm_cov_wrapper && name == "RUSTC_WRAPPER")
            || (is_rustflags(&name) && value.to_string_lossy().contains("instrument-coverage"));
        if drop {
            command.env_remove(original);
        }
    }
}

/// Whether `name` is one of cargo's rustc flag variables: `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`,
/// `CARGO_BUILD_RUSTFLAGS` or `CARGO_TARGET_<triple>_RUSTFLAGS`.
fn is_rustflags(name: &str) -> bool {
    matches!(
        name,
        "RUSTFLAGS" | "CARGO_ENCODED_RUSTFLAGS" | "CARGO_BUILD_RUSTFLAGS"
    ) || (name.starts_with("CARGO_TARGET_") && name.ends_with("_RUSTFLAGS"))
}

/// The profile folder of the running binary (`debug`, `release`, ...), `debug` when unknown.
fn profile_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.ancestors()
                .find(|dir| dir.file_name().is_some_and(|name| name == "deps"))
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "debug".to_owned())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{fake_generator_path, is_rustflags, private_copy};

    #[test]
    fn the_fake_generator_runs_from_a_private_copy() {
        let path = fake_generator_path();
        assert!(path.exists(), "{}", path.display());
        assert!(
            path.components().any(|c| c.as_os_str() == "run"),
            "{}",
            path.display()
        );
    }

    #[test]
    fn concurrent_private_copies_are_distinct_and_exist() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("tool.bin");
        std::fs::write(&source, b"payload").expect("write source");
        let run_root = dir.path().join("run");
        let paths: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| private_copy(&source, &run_root, Duration::ZERO)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("thread").expect("copy"))
                .collect()
        });
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(std::fs::read(path).expect("read copy"), b"payload");
            assert!(!paths[..i].contains(path), "{}", path.display());
        }
    }

    #[test]
    fn a_missing_source_fails_with_a_clear_message() {
        let dir = tempfile::tempdir().expect("tempdir");
        let error = private_copy(
            &dir.path().join("absent"),
            &dir.path().join("run"),
            Duration::ZERO,
        )
        .expect_err("no source");
        assert!(error.starts_with("copy "), "{error}");
    }

    #[test]
    fn every_rustflags_variable_of_cargo_is_recognised() {
        for name in [
            "RUSTFLAGS",
            "CARGO_ENCODED_RUSTFLAGS",
            "CARGO_BUILD_RUSTFLAGS",
            "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS",
        ] {
            assert!(is_rustflags(name), "{name}");
        }
        for name in ["RUSTDOCFLAGS", "CARGO_TARGET_DIR", "RUSTC_WRAPPER"] {
            assert!(!is_rustflags(name), "{name}");
        }
    }
}
