//! The parameters of `blocks` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};

/// The parameters of `blocks`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct BlocksParams {
    /// The zones the town fills (names of `zones`), the zones the street stages fill; empty for
    /// the whole frame.
    pub zones: Vec<String>,
    /// A block below this area is open ground, m².
    pub min_block_m2: f64,
}

impl Default for BlocksParams {
    fn default() -> Self {
        Self {
            zones: Vec::new(),
            min_block_m2: 60.0,
        }
    }
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &BlocksParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    if params.zones.iter().any(String::is_empty) {
        return Err(check.refuse("zones", "must name zones"));
    }
    check.at_least("min_block_m2", params.min_block_m2, 0.0)
}
