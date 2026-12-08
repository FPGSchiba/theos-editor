//! One seed's request and the events of its run.

use std::path::PathBuf;

use serde_json::{Map, Value};
use theos_gen_protocol::Note;

/// One seed's request to a generator.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedJob {
    /// The recipe id.
    pub recipe: String,
    /// The seed.
    pub seed: u64,
    /// The checked and completed inputs.
    pub inputs: Map<String, Value>,
    /// The source output a refinement or child run starts from.
    pub from: Option<PathBuf>,
    /// The parent's open notes, when the generator accepts notes.
    pub notes: Vec<Note>,
    /// The memory budget in bytes the run passes to a built-in generator; `None` leaves the
    /// generator's own default.
    pub memory_budget: Option<u64>,
}

/// What a running seed reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEvent {
    /// A stage advanced.
    Progress {
        /// The stage.
        stage: String,
        /// Steps done.
        done: u32,
        /// Steps in all.
        total: u32,
    },
    /// A log line of the generator.
    Log(String),
}
