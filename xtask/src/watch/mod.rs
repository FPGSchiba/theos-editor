//! `cargo xtask pr-watch`: the state of a pull request, read from polls of GitHub.
//!
//! - [`snapshot`]: one poll of a pull request.
//! - [`state`]: the state a snapshot is in, as a pure function.
//! - [`digest`]: the lines that say why a job failed.
//! - [`events`]: the diff of two states.
//! - [`lines`]: the exact lines that are printed.

pub mod digest;
pub mod events;
pub mod lines;
pub mod snapshot;
pub mod state;
