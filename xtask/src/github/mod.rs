//! GitHub, as far as the gate needs it: the labels and comments of a pull request, and the
//! rulesets, settings and labels of the repository.
//!
//! Checks talk to the [`PullRequests`] trait, and [`settings`] to [`RepoAdmin`]. [`gh_cli::GhCli`]
//! is the real one for both, which calls the `gh` command line; `fake::FakeGitHub` is a stand-in
//! that records the calls, for tests.
//!
//! Whatever a pull request wrote (a comment, a label, a title) is data. An [`Error`] is printed
//! raw to stderr, which the runner reads for workflow commands, so an error from GitHub names the
//! request and the status and nothing GitHub sent back.

use serde::Deserialize;
use serde_json::Value;

use crate::{Error, Result};

mod gh_cache;
pub mod gh_cli;
mod gh_pr;
pub mod settings;

#[cfg(test)]
pub(crate) mod fake;

/// A comment on a pull request.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Comment {
    /// The login of the account that wrote it, such as `github-actions[bot]`.
    pub author: String,
    /// The text, as written.
    pub body: String,
    /// When it was written, as GitHub gives it: `2026-10-31T12:00:00Z`.
    pub created_at: String,
    /// When it was last edited. The same as `created_at` for a comment that was never edited.
    pub updated_at: String,
}

/// How a label of the repository looks.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelSpec {
    /// The name, such as `needs-jann`.
    pub name: String,
    /// The colour as six hex digits, without `#`.
    pub color: String,
    /// What the label means, in a few words.
    pub description: String,
}

/// Where a pull request stands in its life.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PrLifecycle {
    /// Still open.
    Open,
    /// Merged.
    Merged,
    /// Closed without a merge.
    Closed,
}

/// Whether GitHub can merge the branch of a pull request into its base without a conflict.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mergeable {
    /// It merges cleanly.
    Mergeable,
    /// It conflicts with the base.
    Conflicting,
    /// GitHub has not worked it out yet, or says something this code does not know.
    Unknown,
}

/// What stands between a pull request and its merge, as GitHub's `mergeStateStatus` says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MergeState {
    /// The branch is behind the base.
    Behind,
    /// A rule blocks the merge, such as a missing review or a required check.
    Blocked,
    /// Nothing stands in the way.
    Clean,
    /// The branch conflicts with the base.
    Dirty,
    /// The pull request is a draft.
    Draft,
    /// Mergeable, with passing checks and hooks.
    HasHooks,
    /// GitHub has not worked it out yet, or says something this code does not know.
    Unknown,
    /// Mergeable, but a check that is not required fails.
    Unstable,
}

/// The outcome of a check, in the groups `gh pr checks` sorts them into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bucket {
    /// It passed.
    Pass,
    /// It failed.
    Fail,
    /// It has not finished, or its bucket is one this code does not know.
    Pending,
    /// It did not run on purpose.
    Skipping,
    /// It was cancelled.
    Cancel,
}

/// A pull request as the watch reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PrState {
    /// Open, merged or closed.
    pub state: PrLifecycle,
    /// Whether it merges without a conflict.
    pub mergeable: Mergeable,
    /// What stands between it and the merge.
    pub merge_state: MergeState,
    /// The id of its head commit.
    pub head: String,
    /// The names of its labels.
    pub labels: Vec<String>,
}

/// One check of a pull request.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CheckState {
    /// The name of the job or status, such as `gate`.
    pub name: String,
    /// The workflow it belongs to; empty for a check that is not a workflow, such as `GitGuardian`.
    pub workflow: String,
    /// How it ended, or that it has not.
    pub bucket: Bucket,
    /// Where to read it.
    pub link: String,
    /// GitHub's short description of it; often empty.
    pub description: String,
}

impl CheckState {
    /// The id of the Actions job, which is the number after `/job/` in a link such as
    /// `https://github.com/<o>/<r>/actions/runs/<run>/job/<id>`. `None` for any other link.
    #[must_use]
    pub fn job_id(&self) -> Option<u64> {
        job_id_of(&self.link)
    }

    /// True when the check is a job of GitHub Actions, whose log can be read.
    #[must_use]
    pub fn is_actions_job(&self) -> bool {
        self.job_id().is_some()
    }
}

/// The job id in an Actions job link, see [`CheckState::job_id`].
pub(crate) fn job_id_of(link: &str) -> Option<u64> {
    let rest = link.strip_prefix("https://github.com/")?;
    let (path, job) = rest.split_once("/job/")?;
    if !path.contains("/actions/runs/") {
        return None;
    }
    let digits: String = job.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The labels and comments of pull requests.
pub trait PullRequests {
    /// The names of the labels on pull request `pr`, as they are now.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request.
    fn labels(&self, pr: u64) -> Result<Vec<String>>;

    /// The id of the commit at the head of pull request `pr`, as it is now.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached, refuses the request or answers with something else
    /// than a pull request.
    fn head_sha(&self, pr: u64) -> Result<String>;

    /// Puts the label `name` on pull request `pr`.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request, for instance when the label
    /// does not exist.
    fn add_label(&self, pr: u64, name: &str) -> Result<()>;

    /// Takes the label `name` off pull request `pr`.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request, for instance when the pull
    /// request does not have the label.
    fn remove_label(&self, pr: u64, name: &str) -> Result<()>;

    /// Makes sure the repository has a label called `spec.name`, and creates it as `spec` says
    /// when it does not. An existing label is left as it is.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request.
    fn ensure_label(&self, spec: &LabelSpec) -> Result<()>;

    /// Every comment on pull request `pr`, from all pages, oldest first.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached, refuses the request or answers with something else
    /// than comments.
    fn comments(&self, pr: u64) -> Result<Vec<Comment>>;

    /// Writes a new comment on pull request `pr`.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request.
    fn comment(&self, pr: u64, body: &str) -> Result<()>;

    /// Pull request `pr` as it is now: its state, mergeability, head commit and labels.
    ///
    /// # Errors
    ///
    /// [`Error::Missing`] when there is no such pull request or no `gh` login; otherwise fails
    /// when GitHub cannot be reached or answers with something else than a pull request.
    fn pr_state(&self, pr: u64) -> Result<PrState>;

    /// Every check of pull request `pr`. Empty while GitHub has not started any.
    ///
    /// # Errors
    ///
    /// Fails like [`PullRequests::pr_state`].
    fn checks(&self, pr: u64) -> Result<Vec<CheckState>>;

    /// The number of the pull request of `branch`, or `None` when it has none.
    ///
    /// # Errors
    ///
    /// [`Error::Parse`] for a branch that starts with `-`; otherwise fails like
    /// [`PullRequests::pr_state`].
    fn branch_pr(&self, branch: &str) -> Result<Option<u64>>;

    /// The log of the Actions job that `job_link` points to.
    ///
    /// # Errors
    ///
    /// [`Error::Parse`] when the link has no job id; otherwise fails like
    /// [`PullRequests::pr_state`].
    fn failed_log(&self, job_link: &str) -> Result<String>;
}

/// The settings of the repository: its rulesets, its merge settings and its labels. The files in
/// `gate/` say how they should be; [`settings`] compares and applies.
pub trait RepoAdmin {
    /// The id and the name of every ruleset of the repository, not those of its organisation.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request, for instance because the plan
    /// has no rulesets.
    fn rulesets(&self) -> Result<Vec<(u64, String)>>;

    /// The ruleset `id` as GitHub describes it.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached, refuses the request or answers with something else
    /// than a ruleset.
    fn ruleset(&self, id: u64) -> Result<Value>;

    /// Creates a ruleset from `body`.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request.
    fn create_ruleset(&self, body: &Value) -> Result<()>;

    /// Replaces the ruleset `id` with `body`.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request, for instance when there is no
    /// such ruleset.
    fn update_ruleset(&self, id: u64, body: &Value) -> Result<()>;

    /// The repository as GitHub describes it, with its merge settings.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached, refuses the request or answers with something else
    /// than a repository.
    fn repo(&self) -> Result<Value>;

    /// Changes the settings of the repository that `body` names and leaves the others.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request.
    fn patch_repo(&self, body: &Value) -> Result<()>;

    /// Every label of the repository, from all pages. Named so that it does not clash with
    /// [`PullRequests::labels`], which is the labels of one pull request.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached, refuses the request or answers with something else
    /// than labels.
    fn repo_labels(&self) -> Result<Vec<LabelSpec>>;

    /// Makes the repository have a label that looks like `spec`: it creates the label, or changes
    /// the colour, the description and the spelling of the name of the one it has.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request.
    fn upsert_label(&self, spec: &LabelSpec) -> Result<()>;
}

/// One entry of the Actions cache.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CacheEntry {
    /// The id GitHub deletes it by.
    pub id: u64,
    /// The key it was saved under, such as `v0-rust-gate-<hash>`.
    pub key: String,
    /// When it was saved, as GitHub gives it: `2026-12-01T10:00:00Z`. Such times compare as text.
    pub created_at: String,
}

/// The Actions caches of the repository.
pub trait ActionsCaches {
    /// The entries of `git_ref` (as `refs/heads/main`) whose key starts with `prefix`, newest
    /// first.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached, refuses the request or answers with something else
    /// than caches.
    fn list_caches(&self, git_ref: &str, prefix: &str) -> Result<Vec<CacheEntry>>;

    /// Deletes the cache entry `id`.
    ///
    /// # Errors
    ///
    /// Fails when GitHub cannot be reached or refuses the request, for instance when the entry is
    /// gone.
    fn delete_cache(&self, id: u64) -> Result<()>;
}

/// The error for a request that failed. `request` is `METHOD endpoint`; `what` is one of our own
/// phrases, never text that came back from GitHub.
pub(crate) fn failed(request: &str, what: &str) -> Error {
    Error::GitHub {
        message: format!("{request}: {what}"),
    }
}
