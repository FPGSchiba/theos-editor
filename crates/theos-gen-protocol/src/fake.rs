//! `fake_generator_path()`: where the fake process generator is, for the tests of other crates.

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
/// Builds with `cargo build -p theos-gen-protocol --bin theos-fake-generator --locked` in the
/// profile of the running test binary, into a target folder of its own
/// (`<target>/fake-generator`): the workspace build, or a test that is running the binary it built,
/// is never asked to replace an executable, which Windows refuses. Every caller passes the same
/// arguments, so after the first build the others find it fresh.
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
    let own_target = Path::new(target).join("fake-generator");
    let profile = profile_name();
    let mut build = Command::new(&cargo);
    build
        .args([
            "build",
            "-p",
            "theos-gen-protocol",
            "--bin",
            BIN,
            "--locked",
        ])
        .arg("--target-dir")
        .arg(&own_target);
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
        .join(format!("{BIN}{}", std::env::consts::EXE_SUFFIX)))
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
