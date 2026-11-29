//! `cargo xtask release`: the steps of the release workflow that are code, not YAML.
//!
//! Adding a step is one [`Command`] variant, one module and one arm in [`run`].

pub mod plan;

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;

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
    }
    Ok(true)
}
