//! `cargo xtask pr-watch`: the state of a pull request, read from polls of GitHub.
//!
//! - [`after_merge`]: the checks of a merged pull request, until they finish.
//! - [`snapshot`]: one poll of a pull request.
//! - [`state`]: the state a snapshot is in, as a pure function.
//! - [`mod@digest`]: the lines that say why a job failed.
//! - [`mod@events`]: the diff of two states.
//! - [`lines`]: the exact lines that are printed.

pub mod after_merge;
pub mod digest;
pub mod events;
pub mod lines;
pub mod snapshot;
pub mod state;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use crate::git::Git;
use crate::github::{CheckState, PullRequests};
use crate::{Error, Result};
use digest::{clean_line, digest, single_line};
use events::events;
use lines::{github_error, render};
use snapshot::Snapshot;
use state::{Kind, State, classify};

/// Sleeps between two polls.
pub trait Sleeper {
    /// Waits for `duration`.
    fn sleep(&mut self, duration: Duration);
}

/// Sleeps for real.
pub struct RealSleeper;

impl Sleeper for RealSleeper {
    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// Finds the files a pull request conflicts in.
pub trait ConflictFinder {
    /// The files in which `head` of pull request `pr` conflicts with `main`.
    ///
    /// # Errors
    ///
    /// Fails when git cannot fetch or merge.
    fn files(&mut self, pr: u64, head: &str) -> Result<Vec<String>>;
}

/// What to watch and how often.
pub struct Options {
    /// The pull request.
    pub pr: u64,
    /// The time between two polls.
    pub interval: Duration,
}

/// How a watch ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The pull request was merged or closed.
    Ended,
    /// The pull request or the `gh` login is missing; the reason line.
    NotFound(String),
    /// `--after-merge` found the pull request still open; the line that says so.
    NotMerged(String),
}

/// The default time between two polls.
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(30);
/// The shortest time between two polls.
pub const MIN_INTERVAL: Duration = Duration::from_secs(10);
/// How many failed polls in a row are reported.
pub const ERRORS_BEFORE_REPORT: u32 = 5;

/// Polls the pull request until it is merged or closed, writing one flushed line per event.
///
/// A missing pull request ends the watch at once; any other GitHub error is retried at the next
/// poll and reported once after [`ERRORS_BEFORE_REPORT`] in a row.
///
/// # Errors
///
/// Fails only when `out` cannot be written to.
pub fn watch(
    github: &dyn PullRequests,
    conflicts: &mut dyn ConflictFinder,
    sleeper: &mut dyn Sleeper,
    options: &Options,
    out: &mut dyn Write,
) -> Result<Outcome> {
    let pr = options.pr;
    let logs = DigestCache::new(github);
    let mut previous: Option<Snapshot> = None;
    let mut previous_state: Option<State> = None;
    let mut retries = Retries::default();
    loop {
        match retries.poll(github, pr, out)? {
            Step::Snapshot(snapshot) => {
                let mut state = classify(&snapshot, previous.as_ref());
                let known_head = previous_state
                    .as_ref()
                    .filter(|s| matches!(s.kind, Kind::Conflict { .. }))
                    .map(|s| s.head.as_str());
                let look_up = known_head != Some(state.head.as_str());
                if let Kind::Conflict { files } = &mut state.kind
                    && look_up
                {
                    *files = conflicts
                        .files(pr, &state.head)
                        .unwrap_or_else(|error| vec![files_unavailable(&error)]);
                }
                for event in events(previous_state.as_ref(), &state) {
                    for line in render(pr, &event, &|check| logs.lines(check)) {
                        write_line(out, &line)?;
                    }
                }
                let ended = matches!(state.kind, Kind::Merged { .. } | Kind::Closed);
                previous = Some(snapshot);
                previous_state = Some(state);
                if ended {
                    return Ok(Outcome::Ended);
                }
            }
            Step::Missing(reason) => return Ok(Outcome::NotFound(reason)),
            Step::Reported => previous_state = None,
            Step::Retry => {}
        }
        sleeper.sleep(options.interval);
    }
}

/// What one poll of [`Retries`] came to.
enum Step {
    /// The pull request was read.
    Snapshot(Snapshot),
    /// The pull request is missing; the reason line.
    Missing(String),
    /// GitHub failed and the failure was just reported; what the loop knows may be stale.
    Reported,
    /// GitHub failed; try again at the next poll.
    Retry,
}

/// Counts the failed polls in a row: reports the [`ERRORS_BEFORE_REPORT`]th and retries the rest.
#[derive(Default)]
struct Retries {
    errors: u32,
}

impl Retries {
    /// One poll. A missing pull request is a [`Step::Missing`]; any other GitHub error is counted.
    ///
    /// # Errors
    ///
    /// Fails only when `out` cannot be written to.
    fn poll(&mut self, github: &dyn PullRequests, pr: u64, out: &mut dyn Write) -> Result<Step> {
        match poll(github, pr) {
            Ok(snapshot) => {
                self.errors = 0;
                Ok(Step::Snapshot(snapshot))
            }
            Err(Error::Missing { what }) => Ok(Step::Missing(format!(
                "pr #{pr} · cannot watch: missing {what}"
            ))),
            Err(error) => {
                self.errors += 1;
                if self.errors == ERRORS_BEFORE_REPORT {
                    write_line(out, &github_error(pr, self.errors, &error.to_string()))?;
                    Ok(Step::Reported)
                } else {
                    Ok(Step::Retry)
                }
            }
        }
    }
}

/// The line that says why the watch cannot start: our own error text, never GitHub's or git's.
#[must_use]
pub fn cannot_watch(error: &Error) -> String {
    tracing::debug!(%error, "cannot watch");
    format!("cannot watch: {}", command_reason(error))
}

/// The line that stands for the conflicting files when git could not find them.
fn files_unavailable(error: &Error) -> String {
    tracing::debug!(%error, "conflicting files not found");
    format!("(files not available: {})", command_reason(error))
}

/// Why a step failed, on one line: a failed command is its program, first argument and status
/// only (its stderr can span lines and is not ours); any other error is its own text.
fn command_reason(error: &Error) -> String {
    match error {
        Error::Command {
            program,
            args,
            status,
            ..
        } => {
            let step = args.first().map_or("", String::as_str);
            let status = status.map_or("no status".to_owned(), |code| format!("status {code}"));
            format!("{program} {step} failed, {status}")
        }
        other => other.to_string(),
    }
}

/// One poll: the pull request, then its checks.
fn poll(github: &dyn PullRequests, pr: u64) -> Result<Snapshot> {
    let pr_state = github.pr_state(pr)?;
    let checks = github.checks(pr)?;
    Ok(Snapshot {
        pr: pr_state,
        checks,
    })
}

/// Writes one line and flushes, because Monitor turns every line into a notification.
///
/// The one choke point for everything printed: the text passes [`single_line`] here, so a check
/// name, a link, a file name or a log line from outside can never add a line or an escape. The
/// indent of a digest line is kept.
///
/// # Errors
///
/// Fails when `out` cannot be written to.
pub fn write_line(out: &mut dyn Write, line: &str) -> Result<()> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let line = format!("{}{}", &line[..indent], single_line(line));
    let io = |source| Error::Io {
        path: PathBuf::from("stdout"),
        source,
    };
    writeln!(out, "{line}").map_err(io)?;
    out.flush().map_err(io)
}

/// The digest lines of failed checks, read once per job link. Only a log that was read is kept; a
/// log that could not be read is tried again the next time the check is shown.
struct DigestCache<'a> {
    github: &'a dyn PullRequests,
    logs: RefCell<HashMap<String, Vec<String>>>,
}

impl<'a> DigestCache<'a> {
    fn new(github: &'a dyn PullRequests) -> Self {
        Self {
            github,
            logs: RefCell::new(HashMap::new()),
        }
    }

    fn lines(&self, check: &CheckState) -> Vec<String> {
        if !check.is_actions_job() {
            let description = clean_line(&check.description);
            return if description.is_empty() {
                Vec::new()
            } else {
                vec![description]
            };
        }
        if let Some(lines) = self.logs.borrow().get(&check.link) {
            return lines.clone();
        }
        match self.github.failed_log(&check.link) {
            Ok(log) => {
                let lines = digest(&log);
                self.logs
                    .borrow_mut()
                    .insert(check.link.clone(), lines.clone());
                lines
            }
            Err(error) => vec![format!("(log not available: {error})")],
        }
    }
}

/// Finds conflicting files with git: fetches `main` and the pull request head, then merges in
/// memory.
pub struct GitConflicts {
    /// The checkout to run git in.
    pub git: Git,
}

impl ConflictFinder for GitConflicts {
    fn files(&mut self, pr: u64, head: &str) -> Result<Vec<String>> {
        self.git.fetch_branch("main")?;
        self.git.fetch_pull_head(pr)?;
        self.git.conflicting_files("origin/main", head)
    }
}

/// The pull request to watch: `given`, else the one of the current branch.
///
/// The inner `Err` is the reason there is none.
///
/// # Errors
///
/// Fails when git or GitHub cannot answer.
pub fn resolve_pr(
    github: &dyn PullRequests,
    git: &Git,
    given: Option<u64>,
) -> Result<std::result::Result<u64, String>> {
    if let Some(pr) = given {
        return Ok(Ok(pr));
    }
    let Some(branch) = git.current_branch()? else {
        return Ok(Err("no pull request: HEAD is not on a branch".to_owned()));
    };
    Ok(github
        .branch_pr(&branch)?
        .ok_or_else(|| format!("no pull request for branch {branch}")))
}
