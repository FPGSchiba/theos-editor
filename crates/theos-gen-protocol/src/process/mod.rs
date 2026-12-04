//! The stdio client: runs a process generator (`docs/generators.md` §3), reads its events and
//! stops its whole process tree on a cancel, a timeout or a violation.
//!
//! - `cancel`: the flag a caller sets to stop a run.
//! - `lines`: newline-delimited reading with a cap on the line length.
//! - `drive`: spawns the command in a process tree and supervises it on threads.
//! - `client`: turns what the generator printed into an [`Outcome`].

mod cancel;
mod client;
mod drive;
mod lines;

use std::path::PathBuf;
use std::time::Duration;

use crate::rules::Violation;

pub use cancel::Cancel;
pub use client::{Sinks, describe, describe_unchecked, run};

/// How a run is set up.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The run is stopped, and ends as [`Outcome::TimedOut`], after this long.
    pub timeout: Option<Duration>,
    /// The generator's working folder; the caller's when `None`.
    pub cwd: Option<PathBuf>,
}

/// How a call of the client ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome<T> {
    /// The generator answered and every rule holds.
    Ok(T),
    /// The generator reported an error or exited with a failure, or could not be started.
    Failed {
        /// What went wrong.
        message: String,
        /// The exit code, when the process ran and ended with one.
        exit: Option<i32>,
    },
    /// The generator broke a rule of the protocol.
    Violation(Violation),
    /// The caller's [`Cancel`] was set; the generator's tree was stopped.
    Cancelled,
    /// The timeout of [`Options`] passed; the generator's tree was stopped.
    TimedOut,
}
