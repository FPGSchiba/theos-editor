//! Shards: the machinery that runs a nextest archive in parallel jobs and judges the result,
//! shared by the slow-test chain ([`crate::checks::slow::jobs`]) and the per-OS platforms jobs.
//!
//! A run is made of *suites* ([`TESTS`], [`ENGINE`], [`SLOW`]): a suite is the tests that one
//! archive and one nextest profile select. Each module has one job:
//!
//! - [`list`]: the tests of `cargo nextest list --message-format json`.
//! - [`matrix`]: the jobs of a run: one per heavy test, and slices of the rest.
//! - [`commands`]: the cargo commands that build and list an archive, and the shard program.
//! - [`plan`]: the expected tests and the matrix of a run, handed from the build job on.
//! - [`verdict`]: the findings and the table over the `JUnit` reports of the shards.

pub mod commands;
pub mod list;
pub mod matrix;
pub mod plan;
pub mod verdict;

/// The suite of the ordinary tests (profile `ci`).
pub const TESTS: &str = "tests";
/// The suite of the tests that need the `engine` feature (profile `ci`).
pub const ENGINE: &str = "engine";
/// The suite of the slow tests (profile `slow`).
pub const SLOW: &str = "slow";

/// How many slice jobs share the tests that are not heavy.
pub const SLICES: usize = 2;

/// The nextest test group of the heavy tests (`gate/nextest.toml`).
pub const HEAVY_GROUP: &str = "slow-heavy";

/// Where nextest writes the `JUnit` report of `profile`, relative to the workspace root.
#[must_use]
pub fn junit_path(profile: &str) -> String {
    format!("target/nextest/{profile}/junit.xml")
}
