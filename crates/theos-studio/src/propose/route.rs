//! The agent route (spec §5.6): the pipeline writes the session's own worktree, which no other
//! process writes, so it takes no repo lock; each applied step is collected for the one commit
//! of the proposal, and no journal entry is kept.

use crate::Workspace;
use crate::command::{Applied, CommandError, EntryId, Route};

/// The route of an agent's proposal: it collects what each step applied.
#[derive(Clone, Debug, Default)]
pub struct AgentRoute {
    /// The applied steps, in order.
    pub applied: Vec<Applied>,
}

impl Route for AgentRoute {
    fn holds_lock(&self) -> bool {
        false
    }

    fn finish(
        &mut self,
        _workspace: &mut Workspace,
        applied: Applied,
    ) -> Result<Option<EntryId>, CommandError> {
        self.applied.push(applied);
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Write;
    use crate::test_support::{TestResult, review_workspace};

    #[test]
    fn collects_without_lock_or_journal() -> TestResult {
        let (_dir, mut workspace) = review_workspace()?;
        let path = "lore/truths/T-001.md";
        let (bytes, base) = workspace.read(path)?.ok_or("missing")?;
        let text = String::from_utf8(bytes)?.replace("Synthetic statement", "Another statement");
        let mut route = AgentRoute::default();
        assert!(!route.holds_lock());
        let outcome = workspace.run_with(
            &Write {
                path: path.to_owned(),
                base,
                text,
            },
            &mut route,
        )?;
        assert_eq!(outcome.entry, None);
        assert_eq!(route.applied.len(), 1);
        assert_eq!(route.applied[0].changes[0].path, path);
        assert_eq!(workspace.undo_entries(), []);
        Ok(())
    }
}
