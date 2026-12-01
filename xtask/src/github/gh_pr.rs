//! The reads of the PR watch through `gh pr view`, `gh pr checks` and `gh run view`.
//!
//! Each read is three small steps that tests reach one by one: the argument list, `gh` itself
//! (in [`super::gh_cli`]), and reading its [`Reply`]. Failures are classified in one place, by
//! exit code and by matching stderr; stderr is never quoted in an error.

use std::ffi::OsStr;
use std::process::Output;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::gh_cli::run_output;
use super::{Bucket, CheckState, MergeState, Mergeable, PrLifecycle, PrState, failed, job_id_of};
use crate::{Error, Result};

/// The fields `gh pr view` is asked for to describe a pull request.
const STATE_FIELDS: &str = "state,mergeable,mergeStateStatus,headRefOid,labels";

/// The fields `gh pr checks` is asked for.
const CHECK_FIELDS: &str = "name,bucket,workflow,link,description";

/// What a run of `gh` did.
#[derive(Debug)]
pub(super) struct Reply {
    /// The exit code, or `None` when `gh` was ended by a signal.
    pub(super) code: Option<i32>,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

impl From<Output> for Reply {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

impl Reply {
    fn succeeded(&self) -> bool {
        self.code == Some(0)
    }
}

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

fn pr_view_args(repo: &str, pr: u64) -> Vec<String> {
    args(&[
        "pr",
        "view",
        &pr.to_string(),
        "-R",
        repo,
        "--json",
        STATE_FIELDS,
    ])
}

fn checks_args(repo: &str, pr: u64) -> Vec<String> {
    args(&[
        "pr",
        "checks",
        &pr.to_string(),
        "-R",
        repo,
        "--json",
        CHECK_FIELDS,
    ])
}

/// The arguments that look a pull request up by its branch. A branch that starts with `-` would
/// be read as an option.
fn branch_args(repo: &str, branch: &str) -> Result<Vec<String>> {
    if branch.starts_with('-') {
        return Err(Error::Parse {
            what: "branch".to_owned(),
            message: "a branch name must not start with `-`".to_owned(),
        });
    }
    Ok(args(&[
        "pr", "view", branch, "-R", repo, "--json", "number",
    ]))
}

fn log_args(repo: &str, job_link: &str) -> Result<Vec<String>> {
    let id = job_id_of(job_link).ok_or_else(|| Error::Parse {
        what: "job link".to_owned(),
        message: "no job id after `/job/`".to_owned(),
    })?;
    Ok(args(&[
        "api",
        "--allow-escape-sequences",
        &format!("repos/{repo}/actions/jobs/{id}/logs"),
    ]))
}

fn run(args: &[String], request: &str) -> Result<Reply> {
    run_output(OsStr::new("gh"), args, request, None).map(Reply::from)
}

/// The error for a failed run: a missing login, a missing pull request (`pr` is the one asked
/// for), or the request and the status. What `gh` said is matched here and never quoted.
fn classify(request: &str, pr: Option<u64>, reply: &Reply) -> Error {
    if reply.code == Some(4) {
        return Error::Missing {
            what: "a `gh` login (run `gh auth login`)".to_owned(),
        };
    }
    if reply.stderr.contains("Could not resolve to a PullRequest") {
        return Error::Missing {
            what: pr.map_or_else(
                || "pull request".to_owned(),
                |n| format!("pull request #{n}"),
            ),
        };
    }
    let what = match reply.code {
        Some(code) => format!("`gh` exited with status {code}"),
        None => "`gh` was ended by a signal".to_owned(),
    };
    failed(request, &what)
}

/// `json` as a `T`. The parser's message can quote what it read, so it is not passed on.
fn parse<T: DeserializeOwned>(request: &str, json: &str) -> Result<T> {
    serde_json::from_str(json).map_err(|_| failed(request, "the answer is not what was asked for"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StateItem {
    state: String,
    mergeable: String,
    merge_state_status: String,
    head_ref_oid: String,
    labels: Vec<NameItem>,
}

#[derive(Deserialize)]
struct NameItem {
    name: String,
}

#[derive(Deserialize)]
struct CheckItem {
    name: String,
    bucket: String,
    workflow: String,
    link: String,
    description: String,
}

#[derive(Deserialize)]
struct NumberItem {
    number: u64,
}

fn lifecycle(request: &str, state: &str) -> Result<PrLifecycle> {
    match state {
        "OPEN" => Ok(PrLifecycle::Open),
        "MERGED" => Ok(PrLifecycle::Merged),
        "CLOSED" => Ok(PrLifecycle::Closed),
        _ => Err(failed(request, "the pull request has an unknown state")),
    }
}

fn mergeable(text: &str) -> Mergeable {
    match text {
        "MERGEABLE" => Mergeable::Mergeable,
        "CONFLICTING" => Mergeable::Conflicting,
        _ => Mergeable::Unknown,
    }
}

fn merge_state(text: &str) -> MergeState {
    match text {
        "BEHIND" => MergeState::Behind,
        "BLOCKED" => MergeState::Blocked,
        "CLEAN" => MergeState::Clean,
        "DIRTY" => MergeState::Dirty,
        "DRAFT" => MergeState::Draft,
        "HAS_HOOKS" => MergeState::HasHooks,
        "UNSTABLE" => MergeState::Unstable,
        _ => MergeState::Unknown,
    }
}

fn bucket(text: &str) -> Bucket {
    match text {
        "pass" => Bucket::Pass,
        "fail" => Bucket::Fail,
        "skipping" => Bucket::Skipping,
        "cancel" => Bucket::Cancel,
        _ => Bucket::Pending,
    }
}

fn read_pr_state(reply: &Reply, pr: u64) -> Result<PrState> {
    let request = format!("gh pr view {pr}");
    if !reply.succeeded() {
        return Err(classify(&request, Some(pr), reply));
    }
    let item: StateItem = parse(&request, &reply.stdout)?;
    Ok(PrState {
        state: lifecycle(&request, &item.state)?,
        mergeable: mergeable(&item.mergeable),
        merge_state: merge_state(&item.merge_state_status),
        head: item.head_ref_oid,
        labels: item.labels.into_iter().map(|label| label.name).collect(),
    })
}

/// Older `gh` versions exit 8 for pending and 1 for failing checks even with `--json`, so an
/// exit code of 1 or 8 counts when stdout holds the checks. A pull request without checks makes
/// `gh` fail with a message; that is an empty list.
fn read_checks(reply: &Reply, pr: u64) -> Result<Vec<CheckState>> {
    let request = format!("gh pr checks {pr}");
    if !reply.succeeded() && reply.stderr.contains("no checks reported") {
        return Ok(Vec::new());
    }
    let parsed = parse::<Vec<CheckItem>>(&request, &reply.stdout);
    let items = match (reply.succeeded(), reply.code, parsed) {
        (true, _, parsed) => parsed?,
        (false, Some(1 | 8), Ok(items)) => items,
        _ => return Err(classify(&request, Some(pr), reply)),
    };
    Ok(items
        .into_iter()
        .map(|item| CheckState {
            name: item.name,
            workflow: item.workflow,
            bucket: bucket(&item.bucket),
            link: item.link,
            description: item.description,
        })
        .collect())
}

fn read_branch_pr(reply: &Reply) -> Result<Option<u64>> {
    let request = "gh pr view <branch>";
    if !reply.succeeded() {
        if reply.stderr.contains("no pull requests found") {
            return Ok(None);
        }
        return Err(classify(request, None, reply));
    }
    let item: NumberItem = parse(request, &reply.stdout)?;
    Ok(Some(item.number))
}

fn read_log(reply: &Reply) -> Result<String> {
    if reply.succeeded() {
        Ok(reply.stdout.clone())
    } else {
        Err(classify("gh api <job logs>", None, reply))
    }
}

/// Pull request `pr` of `repo` as it is now.
pub(super) fn pr_state(repo: &str, pr: u64) -> Result<PrState> {
    let reply = run(&pr_view_args(repo, pr), &format!("gh pr view {pr}"))?;
    read_pr_state(&reply, pr)
}

/// The checks of pull request `pr` of `repo`.
pub(super) fn checks(repo: &str, pr: u64) -> Result<Vec<CheckState>> {
    let reply = run(&checks_args(repo, pr), &format!("gh pr checks {pr}"))?;
    read_checks(&reply, pr)
}

/// The pull request of `branch` in `repo`, if it has one.
pub(super) fn branch_pr(repo: &str, branch: &str) -> Result<Option<u64>> {
    let reply = run(&branch_args(repo, branch)?, "gh pr view <branch>")?;
    read_branch_pr(&reply)
}

/// The log of the job `job_link` points to, read from the API: unlike `gh run view --log-failed`
/// it is there while other jobs of the run still run. `--allow-escape-sequences` because `gh`
/// refuses a log with colours otherwise; the digest removes them.
pub(super) fn failed_log(repo: &str, job_link: &str) -> Result<String> {
    let reply = run(&log_args(repo, job_link)?, "gh api <job logs>")?;
    read_log(&reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::github::{Bucket, CheckState, MergeState, Mergeable, PrLifecycle};

    const VIEW_96: &str = include_str!("../../tests/fixtures/pr-watch/pr-view-96.json");
    const CHECKS_96: &str = include_str!("../../tests/fixtures/pr-watch/pr-checks-96.json");
    const CHECKS_100: &str = include_str!("../../tests/fixtures/pr-watch/pr-checks-100.json");

    fn ok(stdout: &str) -> Reply {
        Reply {
            code: Some(0),
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    fn failure(code: i32, stderr: &str) -> Reply {
        Reply {
            code: Some(code),
            stdout: String::new(),
            stderr: stderr.to_owned(),
        }
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    fn check(link: &str) -> CheckState {
        CheckState {
            name: "gate".to_owned(),
            workflow: "ci".to_owned(),
            bucket: Bucket::Pass,
            link: link.to_owned(),
            description: String::new(),
        }
    }

    // AC: CE-08W.2
    #[test]
    fn pr_view_reads_state_mergeability_head_and_labels() -> crate::Result<()> {
        let state = read_pr_state(&ok(VIEW_96), 96)?;
        assert_eq!(state.state, PrLifecycle::Merged);
        assert_eq!(state.mergeable, Mergeable::Unknown);
        assert_eq!(state.merge_state, MergeState::Unknown);
        assert_eq!(state.head, "eeed382b49e58347c16506be6e6fee64a16af8a6");
        assert_eq!(state.labels, ["needs-jann", "approved"]);
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn an_open_mergeable_pull_request_is_read() -> crate::Result<()> {
        let json = r#"{"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"HAS_HOOKS",
            "headRefOid":"abc","labels":[]}"#;
        let state = read_pr_state(&ok(json), 1)?;
        assert_eq!(state.state, PrLifecycle::Open);
        assert_eq!(state.mergeable, Mergeable::Mergeable);
        assert_eq!(state.merge_state, MergeState::HasHooks);
        assert_eq!(state.labels, Vec::<String>::new());
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn checks_read_every_check_with_its_bucket() -> crate::Result<()> {
        let checks = read_checks(&ok(CHECKS_96), 96)?;
        assert_eq!(checks.len(), 9);
        let select = checks.iter().find(|c| c.name == "select");
        assert_eq!(select.map(|c| c.bucket), Some(Bucket::Skipping));
        let guard = checks
            .iter()
            .find(|c| c.name == "GitGuardian Security Checks");
        assert_eq!(guard.map(|c| c.workflow.as_str()), Some(""));
        assert_eq!(guard.map(CheckState::is_actions_job), Some(false));
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn checks_of_100_have_a_failed_approval_and_a_pending_coverage() -> crate::Result<()> {
        let checks = read_checks(&ok(CHECKS_100), 100)?;
        let bucket = |name: &str| checks.iter().find(|c| c.name == name).map(|c| c.bucket);
        assert_eq!(bucket("approval"), Some(Bucket::Fail));
        assert_eq!(bucket("coverage"), Some(Bucket::Pending));
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn older_gh_versions_exit_1_or_8_with_the_checks_on_stdout() -> crate::Result<()> {
        for code in [1, 8] {
            let reply = Reply {
                code: Some(code),
                stdout: CHECKS_100.to_owned(),
                stderr: String::new(),
            };
            assert_eq!(read_checks(&reply, 100)?.len(), 7);
        }
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn an_unknown_bucket_is_pending() -> crate::Result<()> {
        let json = r#"[{"name":"x","bucket":"strange","workflow":"","link":"","description":""}]"#;
        assert_eq!(read_checks(&ok(json), 1)?[0].bucket, Bucket::Pending);
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn an_unknown_merge_state_is_unknown() -> crate::Result<()> {
        let json = r#"{"state":"OPEN","mergeable":"WHATEVER","mergeStateStatus":"NEW",
            "headRefOid":"abc","labels":[]}"#;
        let state = read_pr_state(&ok(json), 1)?;
        assert_eq!(state.mergeable, Mergeable::Unknown);
        assert_eq!(state.merge_state, MergeState::Unknown);
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn no_checks_reported_is_an_empty_list() -> crate::Result<()> {
        let reply = failure(1, "no checks reported on the 'phase/P53' branch\n");
        assert_eq!(read_checks(&reply, 96)?, Vec::<CheckState>::new());
        Ok(())
    }

    // AC: CE-08W.1
    #[test]
    fn no_pull_request_for_a_branch_is_none() -> crate::Result<()> {
        let reply = failure(1, "no pull requests found for branch \"phase/P53\"\n");
        assert_eq!(read_branch_pr(&reply)?, None);
        Ok(())
    }

    // AC: CE-08W.1
    #[test]
    fn the_pull_request_of_a_branch_is_its_number() -> crate::Result<()> {
        assert_eq!(read_branch_pr(&ok(r#"{"number":100}"#))?, Some(100));
        Ok(())
    }

    // AC: CE-08W.2
    #[test]
    fn a_missing_pull_request_is_missing() {
        let reply = failure(
            1,
            "GraphQL: Could not resolve to a PullRequest with the number of 999.\n",
        );
        let result = read_pr_state(&reply, 999);
        assert!(
            matches!(&result, Err(Error::Missing { what }) if what == "pull request #999"),
            "{result:?}"
        );
    }

    // AC: CE-08W.2
    #[test]
    fn exit_status_4_is_a_missing_login() {
        let result = read_checks(&failure(4, "try: gh auth login"), 1);
        assert!(
            matches!(&result, Err(Error::Missing { what }) if what.contains("gh auth login")),
            "{result:?}"
        );
    }

    // AC: CE-08W.2
    #[test]
    fn any_other_failure_names_the_request_and_the_status_only() {
        let result = read_pr_state(&failure(1, "secret text from GitHub"), 96);
        let Err(Error::GitHub { message }) = &result else {
            panic!("expected a GitHub error, got {result:?}");
        };
        assert_eq!(message, "gh pr view 96: `gh` exited with status 1");
    }

    // AC: CE-08W.2
    #[test]
    fn the_job_id_is_read_from_an_actions_link() {
        let job = check(
            "https://github.com/FPGSchiba/theos-editor/actions/runs/46650393689/job/142652686307",
        );
        assert_eq!(job.job_id(), Some(142_652_686_307));
        assert!(job.is_actions_job());
        let other = check("https://dashboard.gitguardian.com");
        assert_eq!(other.job_id(), None);
        assert!(!other.is_actions_job());
    }

    // AC: CE-08W.2
    #[test]
    fn the_arguments_of_each_read() -> crate::Result<()> {
        let repo = "owner/repo";
        assert_eq!(
            pr_view_args(repo, 96),
            strings(&[
                "pr",
                "view",
                "96",
                "-R",
                repo,
                "--json",
                "state,mergeable,mergeStateStatus,headRefOid,labels"
            ])
        );
        assert_eq!(
            checks_args(repo, 96),
            strings(&[
                "pr",
                "checks",
                "96",
                "-R",
                repo,
                "--json",
                "name,bucket,workflow,link,description"
            ])
        );
        assert_eq!(
            branch_args(repo, "phase/P53")?,
            strings(&["pr", "view", "phase/P53", "-R", repo, "--json", "number"])
        );
        assert_eq!(
            log_args(repo, "https://github.com/o/r/actions/runs/5/job/77")?,
            strings(&[
                "api",
                "--allow-escape-sequences",
                "repos/owner/repo/actions/jobs/77/logs"
            ])
        );
        Ok(())
    }

    // AC: CE-08W.1
    #[test]
    fn a_branch_that_looks_like_an_option_is_refused() {
        let result = branch_args("owner/repo", "--web");
        assert!(matches!(result, Err(Error::Parse { .. })), "{result:?}");
    }

    // AC: CE-08W.2
    #[test]
    fn a_log_link_without_a_job_id_is_refused() {
        let result = log_args("owner/repo", "https://dashboard.gitguardian.com");
        assert!(matches!(result, Err(Error::Parse { .. })), "{result:?}");
    }
}
