//! The state of a snapshot (spec section 5.3): the first rule that applies.

use super::lines::check_name;
use super::snapshot::Snapshot;
use crate::github::{Bucket, CheckState, MergeState, Mergeable, PrLifecycle};

/// Whether a pull request is behind `main`, next to a failure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Behind {
    /// Not behind.
    No,
    /// Behind and the session acts: merge main.
    Act,
    /// Behind while waiting for Jann: he updates the branch when he approves.
    Note,
}

/// What a pull request is doing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Merged.
    Merged {
        /// The checks still running, as `<workflow> / <name>`.
        running: Vec<String>,
    },
    /// Closed without a merge.
    Closed,
    /// Conflicts with main. `classify` leaves `files` empty; the loop fills them.
    Conflict {
        /// The conflicting files.
        files: Vec<String>,
    },
    /// A check failed or was cancelled.
    Fail {
        /// The checks that failed, in order.
        failed: Vec<CheckState>,
        /// Whether the branch is also behind main.
        behind: Behind,
    },
    /// Only Jann's approval is missing.
    WaitingForJann {
        /// Whether the branch is also behind main.
        behind: bool,
    },
    /// Behind main, and not waiting for Jann.
    Behind,
    /// Checks are running or not all known yet.
    Pending {
        /// Checks that finished.
        done: usize,
        /// All checks.
        all: usize,
        /// Whether the pull request is a draft, which stays pending until it is marked ready.
        draft: bool,
    },
    /// Everything passed; waiting for the merge.
    Green {
        /// The number of checks.
        checks: usize,
    },
}

/// The state of one poll.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    /// The head commit of the poll.
    pub head: String,
    /// What the pull request is doing.
    pub kind: Kind,
}

/// The eight state words, as printed.
pub const STATE_WORDS: [&str; 8] = [
    "MERGED",
    "CLOSED",
    "CONFLICT",
    "FAIL",
    "WAITING FOR JANN",
    "BEHIND",
    "PENDING",
    "GREEN",
];

impl Kind {
    /// The word that names the state in a line.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Kind::Merged { .. } => "MERGED",
            Kind::Closed => "CLOSED",
            Kind::Conflict { .. } => "CONFLICT",
            Kind::Fail { .. } => "FAIL",
            Kind::WaitingForJann { .. } => "WAITING FOR JANN",
            Kind::Behind => "BEHIND",
            Kind::Pending { .. } => "PENDING",
            Kind::Green { .. } => "GREEN",
        }
    }
}

/// Classifies `current`. `previous` is the poll before, if any; only its head and check keys are
/// used, to see whether the set of checks has settled.
#[must_use]
pub fn classify(current: &Snapshot, previous: Option<&Snapshot>) -> State {
    State {
        head: current.pr.head.clone(),
        kind: kind_of(current, previous),
    }
}

/// The checks that have not finished, named like the `FAIL` lines name them.
fn pr_running(snapshot: &Snapshot) -> Vec<String> {
    snapshot
        .checks
        .iter()
        .filter(|c| c.bucket == Bucket::Pending)
        .map(check_name)
        .collect()
}

fn kind_of(current: &Snapshot, previous: Option<&Snapshot>) -> Kind {
    let pr = &current.pr;
    match pr.state {
        PrLifecycle::Merged => {
            let running = pr_running(current);
            return Kind::Merged { running };
        }
        PrLifecycle::Closed => return Kind::Closed,
        PrLifecycle::Open => {}
    }
    if pr.mergeable == Mergeable::Conflicting {
        return Kind::Conflict { files: Vec::new() };
    }

    let waiting = current.waits_for_jann();
    let behind = pr.merge_state == MergeState::Behind;
    let is_approval = |c: &&CheckState| c.name == "approval";
    let approval = current.checks.iter().find(is_approval);
    let others: Vec<&CheckState> = current
        .checks
        .iter()
        .filter(|c| !(waiting && is_approval(c)))
        .collect();

    let failed: Vec<CheckState> = others
        .iter()
        .filter(|c| matches!(c.bucket, Bucket::Fail | Bucket::Cancel))
        .map(|c| (*c).clone())
        .collect();
    if !failed.is_empty() {
        let behind = match (behind, waiting) {
            (true, true) => Behind::Note,
            (true, false) => Behind::Act,
            (false, _) => Behind::No,
        };
        return Kind::Fail { failed, behind };
    }

    let stable =
        previous.is_some_and(|p| p.pr.head == pr.head && p.check_keys() == current.check_keys());
    let passed = |c: &CheckState| matches!(c.bucket, Bucket::Pass | Bucket::Skipping);
    let known = pr.mergeable != Mergeable::Unknown;

    if waiting
        && matches!(pr.merge_state, MergeState::Blocked | MergeState::Behind)
        && known
        && others.iter().all(|c| passed(c))
        && approval.is_some_and(|a| a.bucket == Bucket::Fail)
        && stable
    {
        return Kind::WaitingForJann { behind };
    }
    if behind && !waiting {
        return Kind::Behind;
    }
    if !current.checks.is_empty()
        && current.checks.iter().all(passed)
        && known
        && matches!(
            pr.merge_state,
            MergeState::Clean | MergeState::Unstable | MergeState::HasHooks
        )
        && stable
    {
        return Kind::Green {
            checks: current.checks.len(),
        };
    }
    Kind::Pending {
        done: current
            .checks
            .iter()
            .filter(|c| c.bucket != Bucket::Pending)
            .count(),
        all: current.checks.len(),
        draft: pr.merge_state == MergeState::Draft,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::PrState;

    fn check(name: &str, bucket: Bucket) -> CheckState {
        CheckState {
            name: name.to_string(),
            workflow: "ci".to_string(),
            bucket,
            link: format!("https://example.test/{name}"),
            description: String::new(),
        }
    }

    fn snap(
        state: PrLifecycle,
        mergeable: Mergeable,
        merge_state: MergeState,
        labels: &[&str],
        checks: Vec<CheckState>,
    ) -> Snapshot {
        Snapshot {
            pr: PrState {
                state,
                mergeable,
                merge_state,
                head: "abc".to_string(),
                labels: labels.iter().map(|l| (*l).to_string()).collect(),
            },
            checks,
        }
    }

    fn open(merge_state: MergeState, labels: &[&str], checks: Vec<CheckState>) -> Snapshot {
        snap(
            PrLifecycle::Open,
            Mergeable::Mergeable,
            merge_state,
            labels,
            checks,
        )
    }

    /// The kind of `s` on a poll that follows an identical one.
    fn kind(s: &Snapshot) -> Kind {
        classify(s, Some(s)).kind
    }

    fn waiting_checks() -> Vec<CheckState> {
        vec![check("test", Bucket::Pass), check("approval", Bucket::Fail)]
    }

    // AC: CE-08W.2
    #[test]
    fn merged_and_closed() {
        let m = snap(
            PrLifecycle::Merged,
            Mergeable::Unknown,
            MergeState::Unknown,
            &[],
            vec![],
        );
        let c = snap(
            PrLifecycle::Closed,
            Mergeable::Unknown,
            MergeState::Unknown,
            &[],
            vec![],
        );
        assert_eq!(classify(&m, None).kind, Kind::Merged { running: vec![] });
        assert_eq!(classify(&c, None).kind, Kind::Closed);
        assert_eq!(classify(&m, None).head, "abc");
    }

    // AC: CE-08W.2
    #[test]
    fn conflicting_is_a_conflict_even_while_waiting() {
        let s = snap(
            PrLifecycle::Open,
            Mergeable::Conflicting,
            MergeState::Dirty,
            &["needs-jann"],
            waiting_checks(),
        );
        assert_eq!(kind(&s), Kind::Conflict { files: vec![] });
    }

    // AC: CE-08W.2
    #[test]
    fn a_failed_check_is_a_fail() {
        let s = open(MergeState::Blocked, &[], vec![check("test", Bucket::Fail)]);
        let Kind::Fail { failed, behind } = kind(&s) else {
            panic!("not a fail");
        };
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].link, "https://example.test/test");
        assert_eq!(behind, Behind::No);
    }

    // AC: CE-08W.2
    #[test]
    fn a_cancelled_check_is_a_fail() {
        let s = open(
            MergeState::Blocked,
            &[],
            vec![check("test", Bucket::Cancel)],
        );
        assert!(matches!(kind(&s), Kind::Fail { .. }));
    }

    // AC: CE-08W.2
    #[test]
    fn a_failed_commit_status_is_a_fail() {
        let status = CheckState {
            name: "platforms result / windows".to_string(),
            workflow: String::new(),
            bucket: Bucket::Fail,
            link: "https://example.test/run".to_string(),
            description: "gate failed".to_string(),
        };
        let s = open(MergeState::Unstable, &[], vec![status]);
        let Kind::Fail { failed, .. } = kind(&s) else {
            panic!("not a fail");
        };
        assert_eq!(failed[0].name, "platforms result / windows");
        assert_eq!(failed[0].description, "gate failed");
    }

    // AC: CE-08W.2
    #[test]
    fn fail_and_behind_carries_behind_act() {
        let s = open(MergeState::Behind, &[], vec![check("test", Bucket::Fail)]);
        let Kind::Fail { behind, .. } = kind(&s) else {
            panic!("not a fail");
        };
        assert_eq!(behind, Behind::Act);
        let w = open(
            MergeState::Behind,
            &["needs-jann"],
            vec![check("test", Bucket::Fail)],
        );
        let Kind::Fail { behind, .. } = kind(&w) else {
            panic!("not a fail");
        };
        assert_eq!(behind, Behind::Note);
    }

    // AC: CE-08W.2
    #[test]
    fn approval_red_while_waiting_is_waiting() {
        let s = open(MergeState::Blocked, &["needs-jann"], waiting_checks());
        assert_eq!(kind(&s), Kind::WaitingForJann { behind: false });
    }

    // AC: CE-08W.2
    #[test]
    fn approval_red_without_needs_jann_is_a_fail() {
        let s = open(MergeState::Blocked, &[], waiting_checks());
        assert!(matches!(kind(&s), Kind::Fail { .. }));
    }

    // AC: CE-08W.2
    #[test]
    fn approval_red_with_approved_is_a_fail() {
        let s = open(
            MergeState::Blocked,
            &["needs-jann", "approved"],
            waiting_checks(),
        );
        assert!(matches!(kind(&s), Kind::Fail { .. }));
    }

    // AC: CE-08W.2
    #[test]
    fn waiting_and_behind_is_waiting_with_a_note() {
        let s = open(MergeState::Behind, &["needs-jann"], waiting_checks());
        assert_eq!(kind(&s), Kind::WaitingForJann { behind: true });
    }

    // AC: CE-08W.2
    #[test]
    fn waiting_but_unstable_is_pending_not_behind() {
        let s = open(MergeState::Unstable, &["needs-jann"], waiting_checks());
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 2,
                all: 2,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn behind_without_waiting_is_behind() {
        let s = open(MergeState::Behind, &[], vec![check("test", Bucket::Pass)]);
        assert_eq!(kind(&s), Kind::Behind);
    }

    // AC: CE-08W.2
    #[test]
    fn unknown_mergeability_is_pending() {
        let s = snap(
            PrLifecycle::Open,
            Mergeable::Unknown,
            MergeState::Clean,
            &[],
            vec![check("test", Bucket::Pass)],
        );
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 1,
                all: 1,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn no_checks_is_pending_zero_of_zero() {
        let s = open(MergeState::Clean, &[], vec![]);
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 0,
                all: 0,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn a_pending_check_is_pending_with_counts() {
        let s = open(
            MergeState::Blocked,
            &[],
            vec![
                check("a", Bucket::Pass),
                check("b", Bucket::Skipping),
                check("c", Bucket::Pending),
            ],
        );
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 2,
                all: 3,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn mergeable_but_blocked_is_pending() {
        let s = open(MergeState::Blocked, &[], vec![check("a", Bucket::Pass)]);
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 1,
                all: 1,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn green_needs_one_stable_poll() {
        let s = open(MergeState::Clean, &[], vec![check("a", Bucket::Pass)]);
        assert_eq!(
            classify(&s, None).kind,
            Kind::Pending {
                done: 1,
                all: 1,
                draft: false
            }
        );
        assert_eq!(classify(&s, Some(&s)).kind, Kind::Green { checks: 1 });
    }

    // AC: CE-08W.2
    #[test]
    fn a_new_check_set_is_not_stable() {
        let before = open(MergeState::Clean, &[], vec![check("a", Bucket::Pass)]);
        let now = open(
            MergeState::Clean,
            &[],
            vec![check("a", Bucket::Pass), check("test", Bucket::Pass)],
        );
        assert_eq!(
            classify(&now, Some(&before)).kind,
            Kind::Pending {
                done: 2,
                all: 2,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn a_new_head_is_not_stable() {
        let before = open(MergeState::Clean, &[], vec![check("a", Bucket::Pass)]);
        let mut now = before.clone();
        now.pr.head = "def".to_string();
        assert_eq!(
            classify(&now, Some(&before)).kind,
            Kind::Pending {
                done: 1,
                all: 1,
                draft: false
            }
        );
        assert_eq!(classify(&now, Some(&before)).head, "def");
    }

    // AC: CE-08W.2
    #[test]
    fn a_draft_is_pending() {
        let s = open(MergeState::Draft, &[], vec![check("a", Bucket::Pass)]);
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 1,
                all: 1,
                draft: true
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn waiting_conditions_on_the_first_poll_are_pending() {
        let s = open(MergeState::Blocked, &["needs-jann"], waiting_checks());
        assert_eq!(
            classify(&s, None).kind,
            Kind::Pending {
                done: 2,
                all: 2,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn waiting_conditions_with_unknown_mergeability_are_pending() {
        let s = snap(
            PrLifecycle::Open,
            Mergeable::Unknown,
            MergeState::Blocked,
            &["needs-jann"],
            waiting_checks(),
        );
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 2,
                all: 2,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn approval_red_next_to_another_red_check_lists_only_the_other() {
        let s = open(
            MergeState::Blocked,
            &["needs-jann"],
            vec![check("test", Bucket::Fail), check("approval", Bucket::Fail)],
        );
        let Kind::Fail { failed, .. } = kind(&s) else {
            panic!("not a fail");
        };
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].name, "test");
    }

    // AC: CE-08W.2
    #[test]
    fn a_cancelled_approval_while_waiting_is_not_a_fail_nor_waiting() {
        let s = open(
            MergeState::Blocked,
            &["needs-jann"],
            vec![
                check("test", Bucket::Pass),
                check("approval", Bucket::Cancel),
            ],
        );
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 2,
                all: 2,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn a_pending_approval_while_waiting_is_pending() {
        let s = open(
            MergeState::Blocked,
            &["needs-jann"],
            vec![
                check("test", Bucket::Pass),
                check("approval", Bucket::Pending),
            ],
        );
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 1,
                all: 2,
                draft: false
            }
        );
    }

    // AC: CE-08W.2
    #[test]
    fn green_candidate_with_unknown_mergeability_is_pending() {
        let s = snap(
            PrLifecycle::Open,
            Mergeable::Unknown,
            MergeState::Clean,
            &[],
            vec![check("a", Bucket::Pass)],
        );
        assert_eq!(
            kind(&s),
            Kind::Pending {
                done: 1,
                all: 1,
                draft: false
            }
        );
    }

    #[test]
    fn words_match_the_states() {
        let kinds = [
            Kind::Merged { running: vec![] },
            Kind::Closed,
            Kind::Conflict { files: vec![] },
            Kind::Fail {
                failed: vec![],
                behind: Behind::No,
            },
            Kind::WaitingForJann { behind: false },
            Kind::Behind,
            Kind::Pending {
                done: 0,
                all: 0,
                draft: false,
            },
            Kind::Green { checks: 0 },
        ];
        let words: Vec<&str> = kinds.iter().map(Kind::word).collect();
        assert_eq!(words, STATE_WORDS);
    }
}
