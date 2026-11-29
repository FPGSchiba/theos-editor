//! `cargo xtask release`: the steps of the release workflow that are code, not YAML.
//!
//! Adding a step is one [`Command`] variant, one module and one arm in [`run`].

pub mod config;
pub mod notes;
pub mod plan;

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};

use cargo_metadata::semver::Version;
use clap::Subcommand;

use crate::Result;

/// The steps of a release.
#[derive(Subcommand)]
pub enum Command {
    /// Decide the version, whether it is a pre-release, whether to publish and the test matrix.
    ///
    /// The tag is `--tag`, or under GitHub Actions the tag a push created. Without a tag the run
    /// is a dry run that publishes nothing and takes the version of the workspace.
    Plan {
        /// The release tag, such as `v0.1.0` or `v0.1.0-rc.1`.
        #[arg(long)]
        tag: Option<String>,
    },
    /// Write the notes of a GitHub Release to stdout: the changelog section, the macOS steps and
    /// a link to the run and the commit.
    Notes {
        /// The version of the release, such as `0.1.0` or `0.1.0-rc.1`.
        #[arg(long)]
        version: Version,
        /// The URL of the workflow run.
        #[arg(long)]
        run_url: String,
        /// The commit the release was built from.
        #[arg(long)]
        commit: String,
        /// The changelog, relative to the workspace root.
        #[arg(long, default_value = "CHANGELOG.md")]
        changelog: PathBuf,
    },
}

/// Runs `command` in the workspace at `root`; says whether it passed.
///
/// # Errors
///
/// Fails when the step fails.
pub fn run(
    command: &Command,
    root: &Path,
    output_file: Option<&OsStr>,
    out: &mut dyn Write,
) -> Result<bool> {
    match command {
        Command::Plan { tag } => plan::run(tag.as_deref(), root, output_file, out)?,
        Command::Notes {
            version,
            run_url,
            commit,
            changelog,
        } => notes::run(version, run_url, commit, changelog, root, out)?,
    }
    Ok(true)
}
