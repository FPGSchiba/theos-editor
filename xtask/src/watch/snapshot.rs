//! One poll of a pull request.

use crate::github::{CheckState, PrState};

/// A pull request and its checks, as one poll saw them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Snapshot {
    /// The pull request.
    pub pr: PrState,
    /// Its checks.
    pub checks: Vec<CheckState>,
}

impl Snapshot {
    /// The (workflow, name) of every check, sorted: what "the same set of checks" compares.
    #[must_use]
    pub fn check_keys(&self) -> Vec<(String, String)> {
        let mut keys: Vec<(String, String)> = self
            .checks
            .iter()
            .map(|c| (c.workflow.clone(), c.name.clone()))
            .collect();
        keys.sort();
        keys
    }

    /// `needs-jann` on and `approved` off.
    #[must_use]
    pub fn waits_for_jann(&self) -> bool {
        let has = |name: &str| self.pr.labels.iter().any(|l| l == name);
        has("needs-jann") && !has("approved")
    }
}
