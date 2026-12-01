//! Temporary repositories with a small cargo workspace, made with the `git` and `cargo` command
//! lines, shared by the tests of the slow-tests check (`slow.rs`) and of its input hash
//! (`input_hash.rs`). Each test file adds its own helpers with an `impl Repo` of its own.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;

/// The result of a test or a helper.
pub type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// A repository on branch `main` with a small workspace, with a helper for each thing the tests
/// do to it.
pub struct Repo {
    dir: tempfile::TempDir,
}

impl Repo {
    /// The workspace has five members under `crates/`, listed one by one: `maps` has a slow test
    /// and depends on `format`; `cli` depends on `maps`; `vcs` and `extra` stand alone. Plus a
    /// document outside them. The dependencies are shared in `[workspace.dependencies]` and the
    /// lock file is committed.
    pub fn new() -> TestResult<Self> {
        let repo = Self {
            dir: tempfile::tempdir()?,
        };
        repo.git(&["init", "-q", "-b", "main"])?;
        repo.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/maps\", \"crates/format\", \
             \"crates/cli\", \"crates/vcs\", \"crates/extra\", \"xtask\"]\n\n\
             [workspace.dependencies]\n\
             maps = { path = \"crates/maps\" }\n\
             format = { path = \"crates/format\" }\n",
        )?;
        repo.member("maps", &["format"])?;
        repo.write(
            "crates/maps/tests/runs.rs",
            "//! Map-scale runs.\n\n#[test]\nfn slow_full_run() {}\n",
        )?;
        repo.member("format", &[])?;
        repo.member("cli", &["maps"])?;
        repo.member("vcs", &[])?;
        repo.member("extra", &[])?;
        // The gate's own crate holds the marker as text, as the real `xtask` does.
        repo.write(
            "xtask/Cargo.toml",
            "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )?;
        repo.write(
            "xtask/src/lib.rs",
            "//! The gate.\npub const MARKER: &str = \"slow_\";\n",
        )?;
        repo.write("docs/notes.md", "# Notes\n")?;
        repo.lock()?;
        repo.commit("the workspace")?;
        Ok(repo)
    }

    /// The root of the work tree.
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Line endings are left as written and every call carries an identity, because CI runners
    /// have none.
    pub fn git(&self, args: &[&str]) -> TestResult<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(self.path())
            .args([
                "-c",
                "core.autocrlf=false",
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
    }

    /// Writes `text` to `path`, relative to the root, making its folders.
    pub fn write(&self, path: &str, text: &str) -> TestResult {
        let path = self.path().join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
        Ok(())
    }

    /// A library member `crates/<name>` with path dependencies on the members `depends_on`.
    pub fn member(&self, name: &str, depends_on: &[&str]) -> TestResult {
        let dependencies: Vec<String> = depends_on
            .iter()
            .map(|dependency| format!("{dependency}.workspace = true"))
            .collect();
        self.write(
            &format!("crates/{name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
                 [dependencies]\n{}\n",
                dependencies.join("\n")
            ),
        )?;
        self.write(&format!("crates/{name}/src/lib.rs"), "//! A member.\n")
    }

    /// Writes `Cargo.lock` for the workspace as it is, offline: the workspace has no registry
    /// dependencies.
    pub fn lock(&self) -> TestResult {
        let status = Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(self.path())
            .status()?;
        if !status.success() {
            return Err("cargo generate-lockfile failed".into());
        }
        Ok(())
    }

    /// Replaces `from` by `to` in the file `path`.
    pub fn replace(&self, path: &str, from: &str, to: &str) -> TestResult {
        let text = fs::read_to_string(self.path().join(path))?;
        if !text.contains(from) {
            return Err(format!("{path} has no {from:?}").into());
        }
        self.write(path, &text.replacen(from, to, 1))
    }

    /// Commits everything in the work tree and returns the new commit.
    pub fn commit(&self, message: &str) -> TestResult<String> {
        self.git(&["add", "-A"])?;
        self.git(&["commit", "-q", "--allow-empty", "-m", message])?;
        self.git(&["rev-parse", "HEAD"])
    }

    /// `format` gets a feature `big`, and `extra`, a member without slow tests, depends on it as
    /// `maps` does.
    pub fn share_format(&self) -> TestResult {
        self.replace(
            "crates/format/Cargo.toml",
            "[dependencies]",
            "[features]\nbig = []\n\n[dependencies]",
        )?;
        self.member("extra", &["format"])?;
        self.lock()
    }
}

/// The manifest of `extra` with the feature `big` of `format` turned on.
pub fn enable_big(repo: &Repo) -> TestResult {
    repo.replace(
        "crates/extra/Cargo.toml",
        "format.workspace = true",
        "format = { workspace = true, features = [\"big\"] }",
    )
}
