//! The exact lines the watch prints (spec section 5.3). Their wording is an interface: Claude
//! Code's Monitor turns each line into a notification, and P54 and future skills match on the
//! state word.
//!
//! Every line starts with `pr #<n> · `, except the digest lines of a failed check, which are the
//! digest text indented by 4 spaces and belong to the `FAIL` line above them.

use super::events::Event;
use super::state::{Behind, Kind, State};
use crate::github::CheckState;

const MERGE_MAIN: &str = "git merge origin/main, push";
/// What to do about a failed check of an open pull request.
const FIX_ACTION: &str = "fix, check locally, push";
/// What to do about a failed check of a merged pull request.
pub const FIX_AFTER_MERGE_ACTION: &str = "fix on a new branch from main";

/// The lines of one event. `digest` gives the digest lines of a failed check.
#[must_use]
pub fn render(pr: u64, event: &Event, digest: &dyn Fn(&CheckState) -> Vec<String>) -> Vec<String> {
    match event {
        Event::State(state) => state_lines(pr, state, digest),
        Event::NewFailures(checks) => fail_lines(pr, checks, FIX_ACTION, digest),
        Event::NewHead { short, state } => {
            if let Kind::Pending { done, all, draft } = &state.kind {
                vec![line(
                    pr,
                    &format!(
                        "PENDING · new head {short} · {done}/{all} checks{}",
                        draft_hint(*draft)
                    ),
                )]
            } else {
                let mut lines = vec![line(pr, &format!("new head {short}"))];
                lines.extend(state_lines(pr, state, digest));
                lines
            }
        }
    }
}

/// The line for a GitHub error that is being retried.
#[must_use]
pub fn github_error(pr: u64, failures: u32, error: &str) -> String {
    line(
        pr,
        &format!("GITHUB ERROR · failed {failures} times in a row: {error} · retrying"),
    )
}

fn line(pr: u64, text: &str) -> String {
    format!("pr #{pr} · {text}")
}

fn state_lines(pr: u64, state: &State, digest: &dyn Fn(&CheckState) -> Vec<String>) -> Vec<String> {
    match &state.kind {
        Kind::Merged { running } if running.is_empty() => {
            vec![line(pr, "MERGED · stop watching; clean up the worktree")]
        }
        Kind::Merged { running } => vec![line(
            pr,
            &format!(
                "MERGED · still running: {} · watch them: cargo xtask pr-watch {pr} --after-merge",
                running.join(", ")
            ),
        )],
        Kind::Closed => vec![line(pr, "CLOSED · stop watching")],
        Kind::Conflict { files } => {
            let action = "git merge origin/main, resolve, push";
            if files.is_empty() {
                vec![line(pr, &format!("CONFLICT with main · {action}"))]
            } else {
                let files = files.join(", ");
                vec![line(
                    pr,
                    &format!("CONFLICT with main in {files} · {action}"),
                )]
            }
        }
        Kind::Fail { failed, behind } => {
            let mut lines = fail_lines(pr, failed, FIX_ACTION, digest);
            match behind {
                Behind::No => {}
                Behind::Act => lines.push(line(pr, &format!("also: BEHIND main · {MERGE_MAIN}"))),
                Behind::Note => lines.push(also_behind_note(pr)),
            }
            lines
        }
        Kind::WaitingForJann { behind } => {
            let mut lines = vec![line(
                pr,
                "WAITING FOR JANN · nothing to do until he approves",
            )];
            if *behind {
                lines.push(also_behind_note(pr));
            }
            lines
        }
        Kind::Behind => vec![line(pr, &format!("BEHIND main · {MERGE_MAIN}"))],
        Kind::Pending { done, all, draft } => vec![line(
            pr,
            &format!("PENDING · {done}/{all} checks{}", draft_hint(*draft)),
        )],
        Kind::Green { checks } => vec![line(
            pr,
            &format!("GREEN · all {checks} checks passed · waiting for merge"),
        )],
    }
}

/// What a draft needs, which no check will ever do for it.
fn draft_hint(draft: bool) -> &'static str {
    if draft {
        " · draft: mark it ready for review"
    } else {
        ""
    }
}

fn also_behind_note(pr: u64) -> String {
    line(
        pr,
        "also: behind main · Jann updates the branch when he approves",
    )
}

/// The name of a check as the lines show it: `<workflow> / <name>`, the name alone when the check
/// has no workflow.
#[must_use]
pub fn check_name(check: &CheckState) -> String {
    if check.workflow.is_empty() {
        check.name.clone()
    } else {
        format!("{} / {}", check.workflow, check.name)
    }
}

/// The `FAIL` line of each check, with `action` as what to do, and its digest lines below it.
#[must_use]
pub fn fail_lines(
    pr: u64,
    checks: &[CheckState],
    action: &str,
    digest: &dyn Fn(&CheckState) -> Vec<String>,
) -> Vec<String> {
    let mut lines = Vec::new();
    for check in checks {
        lines.push(line(
            pr,
            &format!("FAIL {} · {} · {action}", check_name(check), check.link),
        ));
        lines.extend(digest(check).into_iter().map(|d| format!("    {d}")));
    }
    lines
}

/// The progress line of `--after-merge`.
#[must_use]
pub fn after_merge_progress(pr: u64, done: usize, all: usize) -> String {
    line(pr, &format!("PENDING · {done}/{all} checks"))
}

/// The last line of `--after-merge`: `failed` checks failed out of `all`.
#[must_use]
pub fn after_merge_end(pr: u64, all: usize, failed: usize) -> String {
    if failed == 0 {
        line(pr, &format!("AFTER MERGE · all {all} checks passed"))
    } else {
        line(pr, &format!("AFTER MERGE · {failed} failed"))
    }
}

/// The line of `--after-merge` for a pull request that is still open.
#[must_use]
pub fn not_merged(pr: u64) -> String {
    line(pr, &format!("not merged · use cargo xtask pr-watch {pr}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::Bucket;

    fn check(workflow: &str, name: &str) -> CheckState {
        CheckState {
            name: name.to_string(),
            workflow: workflow.to_string(),
            bucket: Bucket::Fail,
            link: format!("https://example.test/{name}"),
            description: String::new(),
        }
    }

    fn no_digest(_: &CheckState) -> Vec<String> {
        Vec::new()
    }

    fn state(kind: Kind) -> Event {
        Event::State(State {
            head: "abcdef0123".to_string(),
            kind,
        })
    }

    fn lines(kind: Kind) -> Vec<String> {
        render(7, &state(kind), &no_digest)
    }

    fn fail(behind: Behind) -> Kind {
        Kind::Fail {
            failed: vec![check("ci", "test")],
            behind,
        }
    }

    // AC: CE-08W.2
    #[test]
    fn merged_and_closed_lines() {
        assert_eq!(
            lines(Kind::Merged { running: vec![] }),
            ["pr #7 · MERGED · stop watching; clean up the worktree"]
        );
        assert_eq!(lines(Kind::Closed), ["pr #7 · CLOSED · stop watching"]);
    }

    // AC: CE-08W.2
    #[test]
    fn conflict_lists_the_files() {
        let files = vec!["a.rs".to_string(), "docs/status.md".to_string()];
        assert_eq!(
            lines(Kind::Conflict { files }),
            [
                "pr #7 · CONFLICT with main in a.rs, docs/status.md · git merge origin/main, resolve, push"
            ]
        );
        assert_eq!(
            lines(Kind::Conflict { files: vec![] }),
            ["pr #7 · CONFLICT with main · git merge origin/main, resolve, push"]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn fail_lines_carry_the_link_and_the_digest() {
        let digest = |c: &CheckState| vec![format!("FAIL [ {}", c.name), "panicked".to_string()];
        let got = render(7, &state(fail(Behind::No)), &digest);
        assert_eq!(
            got,
            [
                "pr #7 · FAIL ci / test · https://example.test/test · fix, check locally, push",
                "    FAIL [ test",
                "    panicked",
            ]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn a_check_without_a_workflow_shows_its_name_only() {
        let kind = Kind::Fail {
            failed: vec![check("", "GitGuardian")],
            behind: Behind::No,
        };
        assert_eq!(
            lines(kind),
            [
                "pr #7 · FAIL GitGuardian · https://example.test/GitGuardian · fix, check locally, push"
            ]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn fail_and_behind_prints_also() {
        let act = lines(fail(Behind::Act));
        assert_eq!(act.len(), 2);
        assert_eq!(
            act[1],
            "pr #7 · also: BEHIND main · git merge origin/main, push"
        );
        let note = lines(fail(Behind::Note));
        assert_eq!(
            note[1],
            "pr #7 · also: behind main · Jann updates the branch when he approves"
        );
    }

    // AC: CE-08W.2
    #[test]
    fn waiting_lines() {
        assert_eq!(
            lines(Kind::WaitingForJann { behind: false }),
            ["pr #7 · WAITING FOR JANN · nothing to do until he approves"]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn waiting_and_behind_prints_the_note() {
        assert_eq!(
            lines(Kind::WaitingForJann { behind: true }),
            [
                "pr #7 · WAITING FOR JANN · nothing to do until he approves",
                "pr #7 · also: behind main · Jann updates the branch when he approves",
            ]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn behind_pending_and_green_lines() {
        assert_eq!(
            lines(Kind::Behind),
            ["pr #7 · BEHIND main · git merge origin/main, push"]
        );
        assert_eq!(
            lines(Kind::Pending {
                done: 2,
                all: 5,
                draft: false
            }),
            ["pr #7 · PENDING · 2/5 checks"]
        );
        assert_eq!(
            lines(Kind::Green { checks: 4 }),
            ["pr #7 · GREEN · all 4 checks passed · waiting for merge"]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn a_draft_pending_line_says_what_to_do() {
        let kind = Kind::Pending {
            done: 3,
            all: 3,
            draft: true,
        };
        assert_eq!(
            lines(kind.clone()),
            ["pr #7 · PENDING · 3/3 checks · draft: mark it ready for review"]
        );
        let event = Event::NewHead {
            short: "abcdef0".to_string(),
            state: State {
                head: "abcdef0123".to_string(),
                kind,
            },
        };
        assert_eq!(
            render(7, &event, &no_digest),
            ["pr #7 · PENDING · new head abcdef0 · 3/3 checks · draft: mark it ready for review"]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn new_failures_print_only_their_fail_lines() {
        let got = render(
            7,
            &Event::NewFailures(vec![check("ci", "lint")]),
            &no_digest,
        );
        assert_eq!(
            got,
            ["pr #7 · FAIL ci / lint · https://example.test/lint · fix, check locally, push"]
        );
    }

    // AC: CE-08W.3
    #[test]
    fn new_head_while_pending_is_one_line() {
        let event = Event::NewHead {
            short: "abcdef0".to_string(),
            state: State {
                head: "abcdef0123".to_string(),
                kind: Kind::Pending {
                    done: 0,
                    all: 3,
                    draft: false,
                },
            },
        };
        assert_eq!(
            render(7, &event, &no_digest),
            ["pr #7 · PENDING · new head abcdef0 · 0/3 checks"]
        );
    }

    // AC: CE-08W.3
    #[test]
    fn new_head_in_another_state_is_its_own_line() {
        let event = Event::NewHead {
            short: "abcdef0".to_string(),
            state: State {
                head: "abcdef0123".to_string(),
                kind: Kind::Merged { running: vec![] },
            },
        };
        assert_eq!(
            render(7, &event, &no_digest),
            [
                "pr #7 · new head abcdef0",
                "pr #7 · MERGED · stop watching; clean up the worktree"
            ]
        );
    }

    // AC: CE-08P.1
    #[test]
    fn a_merge_with_running_checks_names_them_and_the_follow_up() {
        let running = vec![
            "platforms / windows".to_string(),
            "platforms result / macos".to_string(),
        ];
        assert_eq!(
            lines(Kind::Merged { running }),
            [
                "pr #7 · MERGED · still running: platforms / windows, platforms result / macos · watch them: cargo xtask pr-watch 7 --after-merge"
            ]
        );
    }

    // AC: CE-08P.1
    #[test]
    fn the_after_merge_lines() {
        assert_eq!(
            after_merge_progress(7, 1, 3),
            "pr #7 · PENDING · 1/3 checks"
        );
        assert_eq!(
            after_merge_end(7, 3, 0),
            "pr #7 · AFTER MERGE · all 3 checks passed"
        );
        assert_eq!(after_merge_end(7, 3, 2), "pr #7 · AFTER MERGE · 2 failed");
        assert_eq!(
            not_merged(7),
            "pr #7 · not merged · use cargo xtask pr-watch 7"
        );
        assert_eq!(
            fail_lines(7, &[check("", "t")], FIX_AFTER_MERGE_ACTION, &no_digest),
            ["pr #7 · FAIL t · https://example.test/t · fix on a new branch from main"]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn the_github_error_line() {
        assert_eq!(
            github_error(7, 3, "HTTP 502"),
            "pr #7 · GITHUB ERROR · failed 3 times in a row: HTTP 502 · retrying"
        );
    }

    // AC: CE-08W.2
    #[test]
    fn every_line_starts_with_the_pull_request() {
        let digest = |_: &CheckState| vec!["x".to_string()];
        let kinds = [
            Kind::Merged { running: vec![] },
            Kind::Closed,
            Kind::Conflict {
                files: vec!["a".into()],
            },
            fail(Behind::Act),
            fail(Behind::Note),
            Kind::WaitingForJann { behind: true },
            Kind::Behind,
            Kind::Pending {
                done: 1,
                all: 2,
                draft: false,
            },
            Kind::Green { checks: 2 },
        ];
        for kind in kinds {
            for l in render(12, &state(kind), &digest) {
                assert!(l.starts_with("pr #12 · ") || l.starts_with("    "), "{l}");
            }
        }
    }
}
