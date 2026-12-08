//! What the propose tools share: running a proposal in the process's session, and turning a
//! refusal into the text of an error result (P07 §5.13).

use rmcp::RoleServer;
use rmcp::handler::server::wrapper::Json;
use rmcp::model::Implementation;
use rmcp::service::Peer;
use theos_studio::generate::ErrorClass;
use theos_studio::propose::{ProposeError, Proposed};
use theos_studio::session::Session;
use theos_studio::views::propose::ProposedView;
use theos_vcs::Git;

use crate::agent::ENDED;
use crate::server::Server;
use crate::state::State;

/// The client's name and version from the handshake, for the registry.
pub fn client_name(peer: &Peer<RoleServer>) -> String {
    let info = peer.peer_info();
    label(info.as_deref().map(|info| &info.client_info))
}

/// `name version` of the client, or `unknown` before its handshake.
fn label(client: Option<&Implementation>) -> String {
    match client {
        Some(client) => format!("{} {}", client.name, client.version),
        None => "unknown".to_owned(),
    }
}

/// Runs `propose` in the process's session (opened first when none is open) and answers with the
/// entry or with the refusal. A session the human closed from outside is closed here.
///
/// # Errors
/// The text of the refusal; rmcp turns an `Err(String)` into a result with `isError: true`.
pub fn proposing(
    server: &Server,
    client: &str,
    propose: impl FnOnce(&mut Session, &Git) -> Result<Proposed, ProposeError>,
) -> Result<Json<ProposedView>, String> {
    let mut state = server
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let result = state.with_session(client, |session, git| Ok(propose(session, git)))?;
    result
        .map(|proposed| Json(ProposedView::from(&proposed)))
        .map_err(|error| refused(&mut state, &error))
}

/// The text of the refusal `error`; a session the human closed from outside is closed here, and
/// its live run stopped.
pub fn refused(state: &mut State, error: &ProposeError) -> String {
    if matches!(error, ProposeError::Closed) {
        state.agent().end(true);
        // The session's run ends with it (P09 ruling 6).
        state.stop_stale_run();
    }
    refusal(error)
}

/// The text of an error result: it starts with the word Claude can act on (`paused`, `closed`,
/// `rejected`, `locked`, `out of scope`, `behind`, `invalid`; `blocked` and `failed` for the
/// rest) and says what is wrong or that nothing was committed. A generator request the layer
/// refuses is `invalid`; a generator that fails is `failed`.
pub fn refusal(error: &ProposeError) -> String {
    match error {
        ProposeError::Paused => {
            "paused: the human paused this session; wait for them to resume it".to_owned()
        }
        ProposeError::Closed => ENDED.to_owned(),
        ProposeError::OutOfScope { .. } => format!("out of scope: {error}"),
        ProposeError::Locked(_) => format!("locked: {error}"),
        ProposeError::Rejected {
            step,
            blocking,
            findings,
        } => {
            let mut lines = vec![format!(
                "rejected: step {step} would introduce {} error(s); nothing was committed",
                blocking.len()
            )];
            lines.extend(blocking.iter().map(ToString::to_string));
            let others: Vec<String> = findings
                .iter()
                .filter(|finding| !blocking.contains(finding))
                .map(ToString::to_string)
                .collect();
            if !others.is_empty() {
                lines.push("other findings of the records it touches:".to_owned());
                lines.extend(others);
            }
            lines.join("\n")
        }
        ProposeError::Behind { .. } | ProposeError::DependsOnRejected { .. } => {
            format!("behind: {error}")
        }
        ProposeError::Blocked(_) => format!("blocked: {error}; nothing was committed"),
        ProposeError::Generate(cause) if cause.class() == ErrorClass::Refused => {
            format!("invalid: {error}")
        }
        ProposeError::Summary
        | ProposeError::Empty
        | ProposeError::EditNotFound { .. }
        | ProposeError::EditAmbiguous { .. }
        | ProposeError::IdNotReserved { .. }
        | ProposeError::UnknownRecord { .. }
        | ProposeError::Script { .. }
        | ProposeError::Command { .. } => format!("invalid: {error}"),
        other => format!("failed: {}", theos_studio::report(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_is_named_by_its_handshake_or_unknown() {
        let client = Implementation::new("synthetic-client", "1.2");

        assert_eq!(label(Some(&client)), "synthetic-client 1.2");
        assert_eq!(label(None), "unknown");
    }

    #[test]
    fn a_behind_or_dependent_refusal_starts_with_behind() {
        let behind = refusal(&ProposeError::Behind {
            records: vec!["T-001".to_owned()],
        });
        let depends = refusal(&ProposeError::DependsOnRejected {
            entry: "s-0001.1".to_owned(),
            records: vec!["T-001".to_owned()],
        });

        assert!(
            behind.starts_with("behind: ") && behind.contains("T-001"),
            "{behind}"
        );
        assert!(
            depends.starts_with("behind: ") && depends.contains("s-0001.1"),
            "{depends}"
        );
    }

    #[test]
    fn input_problems_start_with_invalid_and_a_closed_session_says_so() {
        let script = refusal(&ProposeError::Script {
            message: "beat 2 has no name".to_owned(),
        });
        let unknown = refusal(&ProposeError::UnknownRecord {
            id: "T-404".to_owned(),
        });

        assert_eq!(script, "invalid: beat 2 has no name");
        assert!(
            unknown.starts_with("invalid: ") && unknown.contains("T-404"),
            "{unknown}"
        );
        assert_eq!(refusal(&ProposeError::Closed), ENDED);
    }

    fn finding(rule: &str, path: &str) -> theos_content::Finding {
        theos_content::Finding {
            rule: rule.to_owned(),
            severity: theos_content::Severity::Error,
            path: path.to_owned(),
            id: None,
            span: None,
            position: None,
            message: "synthetic message".to_owned(),
        }
    }

    #[test]
    fn a_rejected_step_lists_its_blocking_errors_and_the_other_findings() {
        let blocking = finding("lore/never-confirm", "lore/clues/C-090.md");
        let other = finding("lore/three-clue", "lore/truths/T-001.md");
        let text = refusal(&ProposeError::Rejected {
            step: 1,
            blocking: vec![blocking.clone()],
            findings: vec![blocking, other],
        });

        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            "rejected: step 1 would introduce 1 error(s); nothing was committed"
        );
        assert!(lines[1].contains("lore/never-confirm"), "{text}");
        assert_eq!(lines[2], "other findings of the records it touches:");
        assert!(lines[3].contains("lore/three-clue"), "{text}");
        assert_eq!(lines.len(), 4, "{text}");
    }

    #[test]
    fn a_blocked_commit_says_nothing_was_committed() {
        let text = refusal(&ProposeError::Blocked(theos_studio::StagedCheck {
            findings: vec![finding("lore/never-confirm", "lore/clues/C-090.md")],
            changed: vec!["lore/clues/C-090.md".to_owned()],
        }));

        assert!(text.starts_with("blocked: "), "{text}");
        assert!(text.ends_with("; nothing was committed"), "{text}");
    }

    #[test]
    fn a_refused_generator_request_is_invalid_and_a_failure_is_failed() {
        use theos_studio::generate::GenError;
        let refused = refusal(&ProposeError::Generate(GenError::Refused(
            "seed 3 of run r-1 is not done".to_owned(),
        )));
        let failed = refusal(&ProposeError::Generate(GenError::Failed(
            "synthetic failure".to_owned(),
        )));

        assert_eq!(refused, "invalid: seed 3 of run r-1 is not done");
        assert!(
            failed.starts_with("failed: ") && failed.contains("synthetic failure"),
            "{failed}"
        );
    }

    #[test]
    fn what_the_agent_cannot_fix_is_a_failure() {
        let text = refusal(&ProposeError::Git(theos_vcs::GitError::Output {
            args: vec!["commit".to_owned()],
            message: "synthetic git message".to_owned(),
        }));

        assert!(text.starts_with("failed: "), "{text}");
        assert!(text.contains("synthetic git message"), "{text}");
    }
}
