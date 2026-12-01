//! What an approval that the merged result's errors stopped shows (spec §5.9, step 5): the whole
//! check, split into the errors the proposal introduces and the standing ones.

use theos_content::{Finding, Severity};
use theos_vcs::Git;
use theos_vcs::commit_tree::read_tree;

use super::error::ReviewError;
use super::merged::Prepared;
use super::temp_index::TempIndex;
use crate::introduced::{FindingCounts, introduced};
use crate::staged::{StagedCheck, check_staged};
use crate::workspace::Workspace;

/// The view of [`ReviewError::Errors`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorsView {
    /// The check of the merged result, every finding included.
    pub check: StagedCheck,
    /// The errors the proposal introduces: P05's `introduced` against the findings of the
    /// human's `HEAD`.
    pub introduced: Vec<Finding>,
    /// The other errors of the merged result: they stand on the human's branch already.
    pub standing: Vec<Finding>,
}

/// The view of `check`, the merged result of `prepared`: `HEAD`'s snapshot is checked the same
/// way, in the temporary index `<name>-head`, and the errors above its counts are introduced.
///
/// # Errors
///
/// The errors of git and of the check.
pub(super) fn errors_view(
    workspace: &mut Workspace,
    git: &Git,
    prepared: &Prepared,
    name: &str,
    check: StagedCheck,
) -> Result<ErrorsView, ReviewError> {
    let root = workspace.project().root().to_path_buf();
    let index = TempIndex::new(&root, &format!("{name}-head"))?;
    read_tree(git, &prepared.top, index.path(), &prepared.head)?;
    let before = check_staged(workspace, &index.git(git)?)?;
    let moved = prepared.namer.moved(&prepared.commit);
    let introduced = introduced(
        &FindingCounts::of(&before.findings, &moved),
        &check.findings,
    );
    let standing = standing(&check.findings, &introduced);
    Ok(ErrorsView {
        check,
        introduced,
        standing,
    })
}

/// The errors of `findings` that `introduced` does not take, each introduced finding taking one.
fn standing(findings: &[Finding], introduced: &[Finding]) -> Vec<Finding> {
    let mut left: Vec<&Finding> = introduced.iter().collect();
    findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .filter(
            |finding| match left.iter().position(|taken| taken == finding) {
                Some(position) => {
                    left.remove(position);
                    false
                }
                None => true,
            },
        )
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{error, warning};

    #[test]
    fn standing_errors_are_the_ones_not_introduced() {
        let one = error("a.md", "lore/never-confirm", "x");
        let two = error("b.md", "lore/never-confirm", "y");
        let findings = [
            one.clone(),
            warning("c.md", "lore/three-clue", "z"),
            two.clone(),
            one.clone(),
        ];
        assert_eq!(standing(&findings, std::slice::from_ref(&one)), [two, one]);
        assert_eq!(standing(&findings, &findings), Vec::<Finding>::new());
    }
}
