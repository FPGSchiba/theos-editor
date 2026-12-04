//! `platforms shard`: runs one entry of the matrix (a slice of the tests, the engine tests, a heavy
//! slow test or a slice of the rest) from the archive that `platforms build` made. It is the
//! shard program of the slow-test chain ([`crate::shards::commands`]): the entry comes from the
//! `SHARD_*` variables; nextest writes the `JUnit` to `target/nextest/<profile>/junit.xml`.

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
