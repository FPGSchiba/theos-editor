//! The events a generator prints on stdout while running.

use serde::{Deserialize, Serialize};

/// One stdout line of a running generator, tagged by `event`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// A stage of the run advanced.
    Progress {
        /// Name of the stage.
        stage: String,
        /// Steps done so far.
        done: u32,
        /// Steps in total.
        total: u32,
    },
    /// The run finished; the manifest is at this path relative to `--out`.
    Done {
        /// Manifest path relative to the output directory.
        manifest: String,
    },
    /// The run failed.
    Error {
        /// What went wrong.
        message: String,
    },
}
