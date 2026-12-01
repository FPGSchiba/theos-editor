//! The events between two polls (spec section 5.3, "What gets printed"): a pure diff of two
//! states. No event means nothing is printed.

use super::state::{Kind, State};
use crate::github::CheckState;

/// Something worth a line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// The state changed (or is seen for the first time): print its lines.
    State(State),
    /// A new head commit: the checks start afresh.
    NewHead {
        /// The first 7 characters of the new head.
        short: String,
        /// The state of the first poll on the new head.
        state: State,
    },
    /// The state stays `FAIL`; these checks failed since the previous poll.
    NewFailures(Vec<CheckState>),
}

/// The events from `previous` to `current`.
///
/// A new head always gives `NewHead` alone, so earlier failures are forgotten. A `FAIL` whose
/// `behind` changed prints the whole state (which includes any new failure).
#[must_use]
pub fn events(previous: Option<&State>, current: &State) -> Vec<Event> {
    let Some(previous) = previous else {
        return vec![Event::State(current.clone())];
    };
    if previous.head != current.head {
        return vec![Event::NewHead {
            short: current.head.chars().take(7).collect(),
            state: current.clone(),
        }];
    }
    if changed(&previous.kind, &current.kind) {
        return vec![Event::State(current.clone())];
    }
    if let (Kind::Fail { failed: before, .. }, Kind::Fail { failed, .. }) =
        (&previous.kind, &current.kind)
    {
        let new: Vec<CheckState> = failed
            .iter()
            .filter(|c| !before.iter().any(|b| same_check(b, c)))
            .cloned()
            .collect();
        if !new.is_empty() {
            return vec![Event::NewFailures(new)];
        }
    }
    Vec::new()
}

/// Whether the state itself changed, as opposed to the failed checks within a `FAIL`.
fn changed(before: &Kind, now: &Kind) -> bool {
    match (before, now) {
        (Kind::Conflict { .. }, Kind::Conflict { .. })
        | (Kind::Merged { .. }, Kind::Merged { .. })
        | (Kind::Closed, Kind::Closed)
        | (Kind::Behind, Kind::Behind)
        | (Kind::Green { .. }, Kind::Green { .. }) => false,
        (Kind::Fail { behind: a, .. }, Kind::Fail { behind: b, .. }) => a != b,
        (Kind::WaitingForJann { behind: a }, Kind::WaitingForJann { behind: b }) => a != b,
        (
            Kind::Pending {
                done: d1,
                all: a1,
                draft: r1,
            },
            Kind::Pending {
                done: d2,
                all: a2,
                draft: r2,
            },
        ) => d1 != d2 || a1 != a2 || r1 != r2,
        _ => true,
    }
}

pub(super) fn same_check(a: &CheckState, b: &CheckState) -> bool {
    a.workflow == b.workflow && a.name == b.name
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::Bucket;
    use crate::watch::state::Behind;

    fn st(head: &str, kind: Kind) -> State {
        State {
            head: head.to_string(),
            kind,
        }
    }

    fn failed(name: &str) -> CheckState {
        CheckState {
            name: name.to_string(),
            workflow: "ci".to_string(),
            bucket: Bucket::Fail,
            link: String::new(),
            description: String::new(),
        }
    }

    fn fail(names: &[&str], behind: Behind) -> Kind {
        Kind::Fail {
            failed: names.iter().map(|n| failed(n)).collect(),
            behind,
        }
    }

    fn pending(done: usize, all: usize) -> Kind {
        Kind::Pending {
            done,
            all,
            draft: false,
        }
    }

    // AC: CE-08W.1
    #[test]
    fn the_first_state_is_always_printed() {
        let s = st("abc", pending(0, 0));
        assert_eq!(events(None, &s), vec![Event::State(s)]);
    }

    // AC: CE-08W.1
    #[test]
    fn an_unchanged_state_prints_nothing() {
        let s = st("abc", Kind::Green { checks: 3 });
        assert_eq!(events(Some(&s), &s), vec![]);
        let c = st("abc", Kind::Conflict { files: vec![] });
        let c2 = st(
            "abc",
            Kind::Conflict {
                files: vec!["a".into()],
            },
        );
        assert_eq!(events(Some(&c), &c2), vec![]);
    }

    // AC: CE-08W.1
    #[test]
    fn a_changed_state_prints_once() {
        let a = st("abc", pending(1, 2));
        let b = st("abc", Kind::Green { checks: 2 });
        assert_eq!(events(Some(&a), &b), vec![Event::State(b.clone())]);
        assert_eq!(events(Some(&b), &b), vec![]);
    }

    // AC: CE-08W.1
    #[test]
    fn pending_prints_when_the_count_changes() {
        let a = st("abc", pending(1, 3));
        let b = st("abc", pending(2, 3));
        let c = st("abc", pending(2, 4));
        assert_eq!(events(Some(&a), &b), vec![Event::State(b.clone())]);
        assert_eq!(events(Some(&b), &c), vec![Event::State(c)]);
        assert_eq!(events(Some(&a), &a), vec![]);
    }

    // AC: CE-08W.2
    #[test]
    fn pending_prints_when_the_draft_flag_changes() {
        let draft = |draft| {
            st(
                "abc",
                Kind::Pending {
                    done: 1,
                    all: 1,
                    draft,
                },
            )
        };
        assert_eq!(
            events(Some(&draft(true)), &draft(false)),
            vec![Event::State(draft(false))]
        );
        assert_eq!(events(Some(&draft(true)), &draft(true)), vec![]);
    }

    // AC: CE-08W.2
    #[test]
    fn a_new_failure_while_failing_prints_only_it() {
        let a = st("abc", fail(&["test"], Behind::No));
        let b = st("abc", fail(&["test", "lint"], Behind::No));
        assert_eq!(
            events(Some(&a), &b),
            vec![Event::NewFailures(vec![failed("lint")])]
        );
        assert_eq!(events(Some(&b), &b), vec![]);
    }

    // AC: CE-08W.2
    #[test]
    fn fewer_failures_print_nothing_and_behind_changes_print_the_state() {
        let a = st("abc", fail(&["test", "lint"], Behind::No));
        let b = st("abc", fail(&["test"], Behind::No));
        assert_eq!(events(Some(&a), &b), vec![]);
        let c = st("abc", fail(&["test"], Behind::Act));
        assert_eq!(events(Some(&b), &c), vec![Event::State(c)]);
    }

    // AC: CE-08W.2
    #[test]
    fn waiting_prints_when_behind_changes() {
        let a = st("abc", Kind::WaitingForJann { behind: false });
        let b = st("abc", Kind::WaitingForJann { behind: true });
        assert_eq!(events(Some(&a), &b), vec![Event::State(b)]);
    }

    // AC: CE-08W.3
    #[test]
    fn new_head_forgets_failures() {
        let a = st("abc1234567", fail(&["test"], Behind::No));
        let b = st("def7654321", pending(0, 2));
        assert_eq!(
            events(Some(&a), &b),
            vec![Event::NewHead {
                short: "def7654".to_string(),
                state: b.clone()
            }]
        );
        let c = st("def7654321", fail(&["test"], Behind::No));
        assert_eq!(events(Some(&b), &c), vec![Event::State(c)]);
    }

    // AC: CE-08W.3
    #[test]
    fn a_short_head_is_used_whole() {
        let a = st("a", pending(0, 0));
        let b = st("b", pending(0, 0));
        assert_eq!(
            events(Some(&a), &b),
            vec![Event::NewHead {
                short: "b".to_string(),
                state: b
            }]
        );
    }
}
