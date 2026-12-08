//! `fake_generator_path()`: where the fake process generator is, for the tests of this crate and
//! of other crates.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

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
    Ok(own_target
        .join(profile)
        .join("examples")
        .join(format!("{BIN}{}", std::env::consts::EXE_SUFFIX)))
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
    use super::is_rustflags;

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
