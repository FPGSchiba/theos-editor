//! The JSON view of a committed proposal (P07 §5.13): the result of `codex_propose` and
//! `script_propose`.

use schemars::JsonSchema;
use serde::Serialize;

use super::check::FindingView;
use crate::propose::Proposed;
use crate::review::Significance;

/// A proposal that was committed as a review entry.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ProposedView {
    /// The review entry, `<session>.<n>`.
    pub entry: String,
    /// The commit on the session's branch.
    pub commit: String,
    /// `low`, `medium` or `high`.
    pub significance: Significance,
    /// The findings of the records the proposal touched (warnings it introduced and standing
    /// ones).
    pub findings: Vec<FindingView>,
}

impl From<&Proposed> for ProposedView {
    fn from(proposed: &Proposed) -> Self {
        ProposedView {
            entry: proposed.entry.clone(),
            commit: proposed.commit.clone(),
            significance: proposed.significance,
            findings: proposed.findings.iter().map(FindingView::from).collect(),
        }
    }
}
