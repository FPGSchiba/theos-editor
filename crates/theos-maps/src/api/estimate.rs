//! `estimate_request`: the memory a request would need, before any run (spec P09 §5.7).

use std::path::PathBuf;

use super::RunRequest;
use super::run::plan_request;
use crate::error::RunError;
use crate::runner::{MemoryEstimate, estimate};
use crate::stage::Registry;

/// Plans `request` exactly as [`run`](super::run) does up to the check of the layers the outputs
/// read, and returns the memory estimate of the plan. No output is claimed and no file written.
///
/// # Errors
/// The planning errors of [`run`](super::run): [`RunError::Recipe`] and [`RunError::Child`].
pub fn estimate_request(
    request: &RunRequest,
    recipe_dirs: &[PathBuf],
) -> Result<MemoryEstimate, RunError> {
    let planned = plan_request(&Registry::builtin(), request, recipe_dirs)?;
    Ok(estimate(&planned.plan))
}

#[cfg(test)]
mod tests;
