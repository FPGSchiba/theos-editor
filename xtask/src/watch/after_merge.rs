//! `cargo xtask pr-watch --after-merge`: the checks of a merged pull request, until they finish
//! (spec `docs/specs/phases/P54-platforms-every-pr.md` section 5.4).

use std::io::Write;

use super::events::{Event, same_check};
use super::lines::{self, FIX_AFTER_MERGE_ACTION};
use super::state::{Kind, State};
use super::{DigestCache, Options, Outcome, Retries, Sleeper, Step, write_line};
use crate::Result;
use crate::github::{Bucket, CheckState, PrLifecycle, PullRequests};

/// Polls a merged pull request until none of its checks is pending, writing one flushed line per
/// change: the progress, each failure once, then the end.
///
/// An open pull request ends it with [`Outcome::NotMerged`], a closed one with
/// [`Outcome::Ended`]. GitHub errors are retried as in the open watch.
///
/// # Errors
///
/// Fails only when `out` cannot be written to.
pub fn watch(
    github: &dyn PullRequests,
    sleeper: &mut dyn Sleeper,
    options: &Options,
    out: &mut dyn Write,
) -> Result<Outcome> {
    let pr = options.pr;
    let logs = DigestCache::new(github);
    let mut retries = Retries::default();
    let mut shown_done: Option<usize> = None;
    let mut shown_failures: Vec<CheckState> = Vec::new();
    loop {
        match retries.poll(github, pr, out)? {
            Step::Snapshot(snapshot) => {
                match snapshot.pr.state {
                    PrLifecycle::Open => {
                        let line = lines::not_merged(pr);
                        write_line(out, &line)?;
                        return Ok(Outcome::NotMerged(line));
                    }
                    PrLifecycle::Closed => {
                        let state = State {
                            head: snapshot.pr.head.clone(),
                            kind: Kind::Closed,
                        };
                        for line in lines::render(pr, &Event::State(state), &|_| Vec::new()) {
                            write_line(out, &line)?;
                        }
                        return Ok(Outcome::Ended);
                    }
                    PrLifecycle::Merged => {}
                }
                let all = snapshot.checks.len();
                let pending = snapshot
                    .checks
                    .iter()
                    .filter(|c| c.bucket == Bucket::Pending)
                    .count();
                let done = all - pending;
                if pending > 0 && shown_done != Some(done) {
                    write_line(out, &lines::after_merge_progress(pr, done, all))?;
                    shown_done = Some(done);
                }
                let failed: Vec<CheckState> = snapshot
                    .checks
                    .iter()
                    .filter(|c| matches!(c.bucket, Bucket::Fail | Bucket::Cancel))
                    .cloned()
                    .collect();
                let new: Vec<CheckState> = failed
                    .iter()
                    .filter(|c| !shown_failures.iter().any(|s| same_check(s, c)))
                    .cloned()
                    .collect();
                let digest = |check: &CheckState| logs.lines(check);
                for line in lines::fail_lines(pr, &new, FIX_AFTER_MERGE_ACTION, &digest) {
                    write_line(out, &line)?;
                }
                shown_failures.extend(new);
                if pending == 0 {
                    write_line(out, &lines::after_merge_end(pr, all, failed.len()))?;
                    return Ok(Outcome::Ended);
                }
            }
            Step::Missing(reason) => return Ok(Outcome::NotFound(reason)),
            Step::Reported => shown_done = None,
            Step::Retry => {}
        }
        sleeper.sleep(options.interval);
    }
}
