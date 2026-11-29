//! Proposals of agents (P07): what a proposal may touch.

pub mod locks;
pub(crate) mod touch;

pub use locks::{LockedRecord, locked_touches};
pub use touch::Touch;
