//! What a proposal may touch: the session's scope (spec §5.5 step 3) and the locked records
//! (§5.7), judged on the records the steps name before any step runs, and again on every
//! applied step's changes, which reach records the request did not name (a rename's links).

use crate::command::{Applied, FileChange};
use crate::marks::Marks;
use crate::propose::error::ProposeError;
use crate::propose::steps::Step;
use crate::propose::{Touch, locked_touches};
use crate::workspace::Workspace;

/// The scope and the marks of a session's workspace before the proposal's first step.
pub(crate) struct Guard<'a> {
    scope: &'a [String],
    marks: Marks,
}

impl<'a> Guard<'a> {
    /// The guard of `scope` (empty for any folder) with the marks of `workspace` now.
    ///
    /// # Errors
    ///
    /// The index's error.
    pub(crate) fn new(
        scope: &'a [String],
        workspace: &Workspace,
    ) -> Result<Guard<'a>, ProposeError> {
        Ok(Guard {
            scope,
            marks: Marks::load(workspace.index())?,
        })
    }

    /// Judges the existing records the steps name: each in the scope, none locked. A `write`
    /// is judged with its new text, a `delete` as gone, every other step on the text it has.
    ///
    /// # Errors
    ///
    /// [`ProposeError::OutOfScope`] for the first record outside the scope, then
    /// [`ProposeError::Locked`] with every locked one; the index's or a read's error.
    pub(crate) fn named(&self, workspace: &Workspace, steps: &[Step]) -> Result<(), ProposeError> {
        let mut touches = Vec::new();
        for (number, step) in steps.iter().enumerate() {
            let Some(id) = step.named_id() else { continue };
            for record in workspace.index().record(id)? {
                let before = workspace
                    .read(&record.path)
                    .map_err(|source| ProposeError::Command {
                        step: number,
                        source,
                    })?
                    .map(|(bytes, _)| String::from_utf8_lossy(&bytes).into_owned());
                let after = match step {
                    Step::Write { text, .. } => Some(text.clone()),
                    Step::Delete { .. } => None,
                    _ => before.clone(),
                };
                touches.push(Touch {
                    path: record.path,
                    before,
                    after,
                });
            }
        }
        self.judge(&touches)
    }

    /// Judges what one step changed: every path in the scope, no locked record touched.
    ///
    /// # Errors
    ///
    /// As [`Guard::named`].
    pub(crate) fn applied(&self, applied: &Applied) -> Result<(), ProposeError> {
        let touches: Vec<Touch> = applied.changes.iter().map(touch_of).collect();
        self.judge(&touches)
    }

    fn judge(&self, touches: &[Touch]) -> Result<(), ProposeError> {
        if let Some(outside) = touches.iter().find(|touch| !self.in_scope(&touch.path)) {
            return Err(ProposeError::OutOfScope {
                path: outside.path.clone(),
            });
        }
        let locked = locked_touches(&self.marks, touches);
        if locked.is_empty() {
            Ok(())
        } else {
            Err(ProposeError::Locked(locked))
        }
    }

    /// Whether `path` lies in a folder of the scope; any path when the scope is empty.
    fn in_scope(&self, path: &str) -> bool {
        self.scope.is_empty()
            || self.scope.iter().any(|folder| {
                let folder = folder.trim_end_matches('/');
                path.strip_prefix(folder)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
    }
}

/// The touch of one file change, its bytes read as text.
pub(crate) fn touch_of(change: &FileChange) -> Touch {
    let text = |bytes: &Option<Vec<u8>>| {
        bytes
            .as_ref()
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    };
    Touch {
        path: change.path.clone(),
        before: text(&change.before),
        after: text(&change.after),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestResult, review_workspace};

    #[test]
    fn scope_is_a_folder_prefix() -> TestResult {
        let (_dir, workspace) = review_workspace()?;
        let scope = vec!["lore/clues/".to_owned(), "story".to_owned()];
        let guard = Guard::new(&scope, &workspace)?;
        assert!(guard.in_scope("lore/clues/C-001.md"));
        assert!(guard.in_scope("story/scripts/S-001.md"));
        assert!(!guard.in_scope("stories/x.md"));
        assert!(!guard.in_scope("lore/truths/T-001.md"));
        let any: Vec<String> = Vec::new();
        assert!(Guard::new(&any, &workspace)?.in_scope("anything.md"));
        Ok(())
    }
}
