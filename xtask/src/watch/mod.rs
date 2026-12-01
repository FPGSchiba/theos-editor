//! `cargo xtask pr-watch`: the state of a pull request, read from polls of GitHub.
//!
//! - [`snapshot`]: one poll of a pull request.
//! - [`state`]: the state a snapshot is in, as a pure function.

pub mod snapshot;
pub mod state;
