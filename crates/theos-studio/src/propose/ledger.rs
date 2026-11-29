//! The session's registry file as a proposal changes it (spec §5.3): reverted entries, id
//! blocks, numbers handed out, the proposal count and the log. Writers hold the repo lock.

use super::Proposed;
use super::error::ProposeError;
use crate::lock::LockGuard;
use crate::session::{LogLine, Registry, Session, SessionFile, now_rfc3339};

/// The tool name of the log lines `propose` writes.
const TOOL: &str = "propose";

/// Reads the registry file again (a pause, a rejection or a close from outside may have
/// changed it), applies `change`, writes it and keeps it as the session's file. The id blocks
/// and the numbers handed out are this process's and are carried over from the session.
///
/// # Errors
///
/// The registry's error.
pub(crate) fn update(
    session: &mut Session,
    _held: &LockGuard,
    change: impl FnOnce(&mut SessionFile),
) -> Result<(), ProposeError> {
    let registry = Registry::at(session.project_root());
    let mut file = registry.read(session.id())?;
    file.ids.clone_from(&session.file.ids);
    file.next_numbers.clone_from(&session.file.next_numbers);
    change(&mut file);
    registry.write(&file)?;
    session.file = file;
    Ok(())
}

/// The log line of a propose call: `entry <id>`, `rejected: <n> blocking`, or
/// `refused: <reason>`.
pub(crate) fn log_line(result: &Result<Proposed, ProposeError>) -> LogLine {
    let result = match result {
        Ok(proposed) => format!("entry {}", proposed.entry),
        Err(ProposeError::Rejected { blocking, .. }) => {
            format!("rejected: {} blocking", blocking.len())
        }
        Err(error) => format!("refused: {error}"),
    };
    LogLine {
        tool: TOOL.to_owned(),
        at: now_rfc3339(),
        result,
    }
}
