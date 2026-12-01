//! `revert::revert`, `revert::abort_revert`, `reset::reset_to_head` and `merge::unmerged_paths`;
//! the repositories are synthetic.

use std::path::{Path, PathBuf};

use theos_vcs::merge::unmerged_paths;
use theos_vcs::reset::reset_to_head;
use theos_vcs::revert::{Reverted, abort_revert, revert};

use crate::common::Sandbox;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A repository where `f.md` went `a` → `b` → `c`, one commit each.
fn three_commits(sandbox: &Sandbox) -> Result<PathBuf> {
    let top = sandbox.init("repo")?;
    for text in ["a\n", "b\n", "c\n"] {
        Sandbox::write(&top.join("f.md"), text)?;
        sandbox.commit(&top, text.trim())?;
    }
    Ok(top)
}

fn read(top: &Path) -> Result<String> {
    Ok(std::fs::read_to_string(top.join("f.md"))?)
}

#[test]
fn revert_of_the_tip_is_staged() -> Result {
    let sandbox = Sandbox::new()?;
    let top = three_commits(&sandbox)?;
    let git = sandbox.git()?;
    assert_eq!(revert(&git, &top, "HEAD")?, Reverted::Staged);
    assert_eq!(read(&top)?, "b\n");
    assert_eq!(
        sandbox.run(&top, &["diff", "--cached", "--name-only"])?,
        "f.md\n"
    );
    Ok(())
}

#[test]
fn revert_that_conflicts_is_aborted() -> Result {
    let sandbox = Sandbox::new()?;
    let top = three_commits(&sandbox)?;
    let git = sandbox.git()?;
    assert_eq!(revert(&git, &top, "HEAD~1")?, Reverted::Conflicts);
    assert_eq!(unmerged_paths(&git, &top)?, [b"f.md".to_vec()]);
    abort_revert(&git, &top)?;
    assert_eq!(read(&top)?, "c\n");
    assert_eq!(sandbox.run(&top, &["status", "--porcelain"])?, "");
    assert_eq!(unmerged_paths(&git, &top)?, Vec::<Vec<u8>>::new());
    Ok(())
}

#[test]
fn revert_of_an_unknown_commit_fails() -> Result {
    let sandbox = Sandbox::new()?;
    let top = three_commits(&sandbox)?;
    assert!(revert(&sandbox.git()?, &top, "no-such-commit").is_err());
    assert!(abort_revert(&sandbox.git()?, &top).is_err());
    Ok(())
}

#[test]
fn reset_to_head_drops_changes_and_untracked_files_keeps_ignored() -> Result {
    let sandbox = Sandbox::new()?;
    let top = three_commits(&sandbox)?;
    Sandbox::write(&top.join(".gitignore"), "/cache\n")?;
    sandbox.commit(&top, "ignore")?;
    Sandbox::write(&top.join("f.md"), "changed\n")?;
    Sandbox::write(&top.join("new/n.md"), "untracked\n")?;
    Sandbox::write(&top.join("cache/c.db"), "ignored\n")?;
    sandbox.run(&top, &["add", "--", "f.md"])?;

    reset_to_head(&sandbox.git()?, &top)?;

    assert_eq!(read(&top)?, "c\n");
    assert!(!top.join("new").exists());
    assert!(top.join("cache/c.db").is_file());
    assert_eq!(sandbox.run(&top, &["status", "--porcelain"])?, "");
    Ok(())
}
