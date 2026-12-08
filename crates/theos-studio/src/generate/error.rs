//! How a generator call can fail, and the three classes the CLI, MCP and the editor show.

use std::io;
use std::path::PathBuf;

use serde::Serialize;
use theos_gen_protocol::rules::Violation;

/// Why a generator call did not give its result.
#[derive(Debug, thiserror::Error)]
pub enum GenError {
    /// The request cannot run as given: unknown recipe, input out of range, over the budget, an
    /// output that exists.
    #[error("refused: {0}")]
    Refused(String),
    /// The generator failed or panicked; its message.
    #[error("failed: {0}")]
    Failed(String),
    /// The run was cancelled.
    #[error("cancelled")]
    Cancelled,
    /// The generator broke a rule of the protocol.
    #[error("protocol violation `{}`: {}", .0.rule, .0.detail)]
    Violation(Violation),
    /// A file or folder could not be read or written.
    #[error("{}: {source}", path.display())]
    Io {
        /// The path.
        path: PathBuf,
        /// The cause.
        source: io::Error,
    },
}

/// The class of a [`GenError`]: what the caller can do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    /// The request must change before it can run.
    Refused,
    /// The generator failed.
    Failed,
    /// The run was cancelled.
    Cancelled,
}

impl GenError {
    /// The class of the error; a violation and an I/O error are failures.
    #[must_use]
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::Refused(_) => ErrorClass::Refused,
            Self::Cancelled => ErrorClass::Cancelled,
            Self::Failed(_) | Self::Violation(_) | Self::Io { .. } => ErrorClass::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn violations_and_io_errors_are_failures() {
        let violation = GenError::Violation(Violation {
            rule: "manifest.frame",
            detail: "bad".into(),
        });
        assert_eq!(violation.class(), ErrorClass::Failed);
        assert_eq!(
            violation.to_string(),
            "protocol violation `manifest.frame`: bad"
        );
        let io = GenError::Io {
            path: PathBuf::from("x"),
            source: io::Error::other("gone"),
        };
        assert_eq!(io.class(), ErrorClass::Failed);
        assert_eq!(GenError::Refused("r".into()).class(), ErrorClass::Refused);
        assert_eq!(GenError::Cancelled.class(), ErrorClass::Cancelled);
        assert_eq!(GenError::Failed("f".into()).class(), ErrorClass::Failed);
    }
}
