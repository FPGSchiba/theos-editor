//! The [`Generator`] trait: one shape for every generator, whatever its adapter.

use std::path::Path;

use theos_gen_protocol::process::Cancel;
use theos_gen_protocol::{Description, Manifest};

use super::{GenError, RunEvent, SeedJob};

/// A generator as the studio uses it: described, run one seed at a time, and asked how much
/// memory a seed needs. The adapters map their generator onto the protocol types, so the CLI,
/// MCP and the editor see one shape.
pub trait Generator: Send + Sync {
    /// What the generator offers: its name, version and recipes.
    ///
    /// # Errors
    /// [`GenError`] when the generator cannot be described.
    fn describe(&self) -> Result<Description, GenError>;

    /// Runs one seed into `out`, reporting progress and log lines to `events`, and stops when
    /// `cancel` is set.
    ///
    /// `out` must be an existing folder the caller created for this one seed, never a folder
    /// shared with anything else: a run that does not finish (cancelled, failed, refused or a
    /// protocol violation) leaves it empty, as its outputs are partial (P09 §5.7). The caller
    /// owns the folder and removes it when it no longer needs it.
    ///
    /// # Errors
    /// [`GenError`]: the request was refused, the run failed or broke the protocol, or it was
    /// cancelled.
    fn run(
        &self,
        job: &SeedJob,
        out: &Path,
        events: &mut dyn FnMut(RunEvent),
        cancel: &Cancel,
    ) -> Result<Manifest, GenError>;

    /// How many bytes the seed is expected to need; `None` when unknown.
    ///
    /// # Errors
    /// [`GenError`] when the request cannot be planned (for example an unknown recipe).
    fn memory_estimate(&self, job: &SeedJob) -> Result<Option<u64>, GenError>;
}
