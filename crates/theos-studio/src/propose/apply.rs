//! Running the steps of a proposal (spec §5.5 steps 4–5): the locks and the scope on the named
//! records first, then each step as one P06 command on the agent route, each applied step
//! judged again.

use super::error::ProposeError;
use super::guard::Guard;
use super::route::AgentRoute;
use super::steps::Step;
use crate::command::{Applied, CommandError};
use crate::session::SessionFile;
use crate::workspace::Workspace;

/// Runs `steps` on `workspace`, the session's, and returns what each applied. A step that stops
/// leaves the steps before it written; the caller resets the worktree.
///
/// # Errors
///
/// [`ProposeError::OutOfScope`] and [`ProposeError::Locked`] from the guard, before any step or
/// after the step whose changes reach such a record; [`ProposeError::Rejected`] with the step's
/// index and its blocking findings; the errors of building a step's command; and
/// [`ProposeError::Command`] for any other failure of the command layer.
pub(crate) fn run_steps(
    workspace: &mut Workspace,
    file: &mut SessionFile,
    steps: &[Step],
    guard: &Guard<'_>,
) -> Result<Vec<Applied>, ProposeError> {
    guard.named(workspace, steps)?;
    let mut route = AgentRoute::default();
    for (step, request) in steps.iter().enumerate() {
        let command = request.command(step, workspace, file)?;
        let seen = route.applied.len();
        match workspace.run_with(command.as_ref(), &mut route) {
            Ok(_) => {}
            Err(CommandError::Rejected { blocking, findings }) => {
                return Err(ProposeError::Rejected {
                    step,
                    blocking,
                    findings,
                });
            }
            Err(source) => return Err(ProposeError::Command { step, source }),
        }
        for applied in &route.applied[seen..] {
            guard.applied(applied)?;
        }
    }
    Ok(route.applied)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::marks::LockReason;
    use crate::test_support::{TestResult, style_workspace};

    fn steps(value: serde_json::Value) -> Result<Vec<Step>, serde_json::Error> {
        serde_json::from_value(value)
    }

    fn locked(workspace: &mut Workspace, steps: &[Step]) -> Result<Vec<String>, String> {
        let scope = Vec::new();
        let guard = Guard::new(&scope, workspace).map_err(|e| e.to_string())?;
        match run_steps(workspace, &mut SessionFile::default(), steps, &guard) {
            Err(ProposeError::Locked(records)) => Ok(records
                .iter()
                .filter(|r| r.reasons.contains(&LockReason::Style))
                .map(ToString::to_string)
                .collect()),
            other => Err(format!("expected Locked, got {other:?}")),
        }
    }

    // AC: CE-26.2
    #[test]
    fn locked_style_refused() -> TestResult {
        let (_dir, mut workspace) = style_workspace()?;
        let edit = steps(json!([{ "op": "edit", "id": "voice",
                                 "edits": [{ "old": "Text", "new": "Other" }] }]))?;
        let found = locked(&mut workspace, &edit)?;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with("voice (style/voice.md) is locked: style"),
            "{found:?}"
        );

        let lock = steps(json!([{ "op": "set", "id": "draft", "fields": { "state": "locked" } }]))?;
        let found = locked(&mut workspace, &lock)?;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("draft"), "{found:?}");
        assert!(found[0].contains("never done over MCP"), "{found:?}");
        Ok(())
    }

    #[test]
    fn a_draft_style_edit_runs() -> TestResult {
        let (_dir, mut workspace) = style_workspace()?;
        let edit = steps(json!([{ "op": "edit", "id": "draft",
                                 "edits": [{ "old": "Text", "new": "Other" }] }]))?;
        let scope = Vec::new();
        let guard = Guard::new(&scope, &workspace)?;
        let applied = run_steps(&mut workspace, &mut SessionFile::default(), &edit, &guard)?;
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].changes[0].path, "style/draft.md");
        Ok(())
    }
}
