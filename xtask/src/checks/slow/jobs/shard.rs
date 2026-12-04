//! `slow-tests shard`: runs one entry of the matrix (a heavy test or a slice of the rest) from
//! the nextest archive that `slow-tests build` made (spec §5.4). The entry comes from the
//! `SHARD_*` variables and the program from [`crate::shards::commands::shard`]; nextest writes
//! the `JUnit` to `target/nextest/<profile>/junit.xml`.

use std::path::Path;

use crate::Result;
use crate::process::run_program_in;
use crate::shards::commands::{shard, shard_env};

/// Runs the entry named by `SHARD_ARCHIVE`, `SHARD_PROFILE`, `SHARD_FILTER` and `SHARD_PARTITION`
/// in `root` and says whether every test passed.
///
/// # Errors
///
/// Fails when a required variable is not set or `cargo-nextest` cannot be started.
pub fn run(root: &Path) -> Result<bool> {
    let entry = shard_env(|name| std::env::var(name).ok())?;
    run_program_in(root, &shard(&entry))
}
