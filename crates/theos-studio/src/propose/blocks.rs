//! Id blocks that run out (spec §5.4): before the steps run, every numbered prefix that the
//! proposal's `create` steps without an id need has enough numbers left, else the session
//! reserves another block.

use std::collections::BTreeMap;

use theos_vcs::Git;

use super::error::ProposeError;
use super::ledger;
use super::steps::Step;
use crate::lock::LockGuard;
use crate::session::Session;
use crate::session::ids::{left_in_blocks, reserve};
use crate::workspace::Workspace;

/// Reserves a new block for each prefix whose blocks hold fewer numbers than the steps take.
/// The caller holds the repo lock (`held`).
///
/// # Errors
///
/// The errors of the session's workspace, of the reservation and of the registry.
pub(crate) fn ensure(
    session: &mut Session,
    git: &Git,
    steps: &[Step],
    held: &LockGuard,
) -> Result<(), ProposeError> {
    let needed = numbers_needed(session.workspace()?, steps);
    let short: Vec<(String, u64)> = needed
        .into_iter()
        .filter(|(prefix, count)| left_in_blocks(&session.file, prefix) < *count)
        .collect();
    if short.is_empty() {
        return Ok(());
    }
    let root = session.project_root().to_path_buf();
    let human = Workspace::open(&root)?;
    for (prefix, count) in short {
        while left_in_blocks(&session.file, &prefix) < count {
            let block = reserve(&root, git, &human, &prefix, held)?;
            session
                .file
                .ids
                .entry(prefix.clone())
                .or_default()
                .push(block);
        }
    }
    ledger::update(session, held, |_| {})
}

/// Per numbered prefix, how many `create` steps without an id the proposal has.
fn numbers_needed(workspace: &Workspace, steps: &[Step]) -> BTreeMap<String, u64> {
    let mut needed = BTreeMap::new();
    for step in steps {
        let Step::Create { kind, id: None, .. } = step else {
            continue;
        };
        let prefix = workspace
            .registry()
            .kind(kind)
            .and_then(|spec| spec.id.number_prefix());
        if let Some(prefix) = prefix {
            *needed
                .entry(prefix.trim_end_matches('-').to_owned())
                .or_insert(0) += 1;
        }
    }
    needed
}
