//! `worktree::add`, `remove`, `list` and `delete_branch`; the repositories are synthetic.

use std::path::{Path, PathBuf};

use theos_vcs::worktree;

use crate::common::Sandbox;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const BRANCH: &str = "agent/s-0001";

/// A repository with one committed file and the path an agent worktree would get.
fn repo_with_commit(sandbox: &Sandbox) -> Result<(PathBuf, PathBuf)> {
    let top = sandbox.init("repo")?;
    Sandbox::write(&top.join("i.md"), "synthetic record\n")?;
    sandbox.commit(&top, "first")?;
    let path = top.join(".theos/cache/worktrees/s-0001");
    Ok((top, path))
}

fn rev(sandbox: &Sandbox, top: &Path, name: &str) -> Result<String> {
    Ok(sandbox.run(top, &["rev-parse", name])?.trim().to_owned())
}

// AC: CE-23.1
#[test]
fn add_creates_branch_and_folder() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, path) = repo_with_commit(&sandbox)?;
    // The folder lives inside the repository, as the sessions' worktrees do.
    Sandbox::write(&top.join(".gitignore"), ".theos/\n")?;
    sandbox.commit(&top, "ignore cache")?;

    worktree::add(&sandbox.git()?, &top, &path, BRANCH, "HEAD")?;

    assert_eq!(
        std::fs::read_to_string(path.join("i.md"))?,
        "synthetic record\n"
    );
    assert_eq!(rev(&sandbox, &top, BRANCH)?, rev(&sandbox, &top, "HEAD")?);
    assert_eq!(sandbox.run(&top, &["status", "--porcelain"])?, "");
    Ok(())
}

// AC: CE-23.1
#[test]
fn list_names_both() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, path) = repo_with_commit(&sandbox)?;
    let git = sandbox.git()?;
    worktree::add(&git, &top, &path, BRANCH, "HEAD")?;

    let found = worktree::list(&git, &top)?;

    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].branch.as_deref(), Some("main"));
    assert_eq!(found[1].branch.as_deref(), Some(BRANCH));
    assert_eq!(
        found[1].head.as_ref().map(|id| id.0.clone()),
        Some(rev(&sandbox, &top, "HEAD")?)
    );
    assert!(found[1].path.ends_with("s-0001"), "{:?}", found[1].path);
    Ok(())
}

// AC: CE-23.4
#[test]
fn remove_drops_folder_and_entry_keeps_branch() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, path) = repo_with_commit(&sandbox)?;
    let git = sandbox.git()?;
    worktree::add(&git, &top, &path, BRANCH, "HEAD")?;

    worktree::remove(&git, &top, &path)?;

    assert!(!path.exists());
    assert_eq!(worktree::list(&git, &top)?.len(), 1);
    assert_eq!(rev(&sandbox, &top, BRANCH)?, rev(&sandbox, &top, "HEAD")?);
    Ok(())
}

// AC: CE-23.4
#[test]
fn remove_with_untracked_files() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, path) = repo_with_commit(&sandbox)?;
    let git = sandbox.git()?;
    worktree::add(&git, &top, &path, BRANCH, "HEAD")?;
    Sandbox::write(&path.join("scratch.txt"), "untracked\n")?;

    worktree::remove(&git, &top, &path)?;

    assert!(!path.exists());
    assert_eq!(worktree::list(&git, &top)?.len(), 1);
    Ok(())
}

// AC: CE-23.4
#[test]
fn delete_branch_removes_it() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, path) = repo_with_commit(&sandbox)?;
    let git = sandbox.git()?;
    worktree::add(&git, &top, &path, BRANCH, "HEAD")?;
    worktree::remove(&git, &top, &path)?;

    worktree::delete_branch(&git, &top, BRANCH)?;

    assert!(
        sandbox
            .run(&top, &["rev-parse", "-q", "--verify", BRANCH])
            .is_err()
    );
    Ok(())
}

#[test]
fn add_on_an_existing_branch_fails() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, path) = repo_with_commit(&sandbox)?;
    let git = sandbox.git()?;
    worktree::add(&git, &top, &path, BRANCH, "HEAD")?;

    let other = top.join(".theos/cache/worktrees/s-0002");
    let result = worktree::add(&git, &top, &other, BRANCH, "HEAD");

    assert!(result.is_err());
    assert!(!other.exists());
    Ok(())
}
