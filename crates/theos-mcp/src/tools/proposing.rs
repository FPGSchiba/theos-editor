//! What the propose tools share: running a proposal in the process's session, and turning a
//! refusal into the text of an error result (P07 §5.13).

use rmcp::RoleServer;
use rmcp::handler::server::wrapper::Json;
use rmcp::service::Peer;
use theos_studio::propose::{ProposeError, Proposed};
use theos_studio::session::Session;
use theos_studio::views::propose::ProposedView;
use theos_vcs::Git;

use crate::server::Server;

/// The client's name and version from the handshake, for the registry.
pub fn client_name(peer: Peer<RoleServer>) -> String {
    let info = peer.peer_info();
    drop(peer);
    match info {
        Some(info) => format!("{} {}", info.client_info.name, info.client_info.version),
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
    match result {
        Ok(proposed) => Ok(Json(ProposedView::from(&proposed))),
        Err(error) => {
            if matches!(error, ProposeError::Closed) {
                state.agent().end(true);
            }
            Err(refusal(&error))
        }
    }
}

/// The text of an error result: it starts with the word Claude can act on (`paused`, `closed`,
/// `rejected`, `locked`, `out of scope`, `behind`, `invalid`; `blocked` and `failed` for the
/// rest) and says what is wrong or that nothing was committed.
pub fn refusal(error: &ProposeError) -> String {
    match error {
        ProposeError::Paused => {
            "paused: the human paused this session; wait for them to resume it".to_owned()
        }
        ProposeError::Closed => {
            "closed: the human closed this session; no further proposals are accepted".to_owned()
        }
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
