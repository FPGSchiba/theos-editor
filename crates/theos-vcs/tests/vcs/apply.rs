//! `apply::apply_commit`: one commit's change applied three-way into a temporary index; the
//! repositories are synthetic.

use std::path::{Path, PathBuf};

use theos_vcs::CommitId;
use theos_vcs::apply::{ApplyOutcome, apply_commit};
use theos_vcs::commit_tree::write_tree;

use crate::common::Sandbox;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn rev(sandbox: &Sandbox, top: &Path, name: &str) -> Result<String> {
    Ok(sandbox.run(top, &["rev-parse", name])?.trim().to_owned())
}

/// `main` has `f.md` and `g.md`; `agent/s1` holds proposal 1 (line 2 of `f.md`) and proposal 2
/// (`g.md`); then `main` moves on by changing line 1 of `f.md`. Returns the top, the two
/// proposals and the head of `main`.
fn moved_main(sandbox: &Sandbox) -> Result<(PathBuf, String, String, CommitId)> {
    let top = sandbox.init("repo")?;
    Sandbox::write(&top.join("f.md"), "one\ntwo\nthree\nfour\n")?;
    Sandbox::write(&top.join("g.md"), "g1\ng2\n")?;
    sandbox.commit(&top, "base")?;
    sandbox.run(&top, &["checkout", "-q", "-b", "agent/s1"])?;
    Sandbox::write(&top.join("f.md"), "one\nTWO\nthree\nfour\n")?;
    sandbox.commit(&top, "proposal 1")?;
    let p1 = rev(sandbox, &top, "HEAD")?;
    Sandbox::write(&top.join("g.md"), "g1\nG2\n")?;
    sandbox.commit(&top, "proposal 2")?;
    let p2 = rev(sandbox, &top, "HEAD")?;
    sandbox.run(&top, &["checkout", "-q", "main"])?;
    Sandbox::write(&top.join("f.md"), "ONE\ntwo\nthree\nfour\n")?;
    sandbox.commit(&top, "human")?;
    let onto = CommitId(rev(sandbox, &top, "HEAD")?);
    Ok((top, p1, p2, onto))
}

#[test]
fn applies_one_proposal_alone() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, _, p2, onto) = moved_main(&sandbox)?;
    let git = sandbox.git()?;
    let index = sandbox.path().join("tmp-index");
    let real_before = std::fs::read(top.join(".git/index"))?;

    let outcome = apply_commit(&git, &top, &index, &onto, &p2)?;

    assert_eq!(outcome, ApplyOutcome::Clean);
    let tree = write_tree(&git, &top, &index)?;
    assert_eq!(
        sandbox.run(&top, &["show", &format!("{tree}:g.md")])?,
        "g1\nG2\n"
    );
    assert_eq!(
        sandbox.run(&top, &["show", &format!("{tree}:f.md")])?,
        "ONE\ntwo\nthree\nfour\n"
    );
    assert_eq!(std::fs::read(top.join(".git/index"))?, real_before);
    assert_eq!(sandbox.run(&top, &["status", "--porcelain"])?, "");
    Ok(())
}

#[test]
fn conflict_lists_paths() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, p1, _, onto) = moved_main(&sandbox)?;
    let index = sandbox.path().join("tmp-index");
    let real_before = std::fs::read(top.join(".git/index"))?;

    let outcome = apply_commit(&sandbox.git()?, &top, &index, &onto, &p1)?;

    assert_eq!(outcome, ApplyOutcome::Conflict(vec![b"f.md".to_vec()]));
    assert_eq!(std::fs::read(top.join(".git/index"))?, real_before);
    assert_eq!(sandbox.run(&top, &["status", "--porcelain"])?, "");
    Ok(())
}

#[test]
fn already_applied_is_empty() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, _, p2, _) = moved_main(&sandbox)?;
    sandbox.run(&top, &["cherry-pick", "-n", &p2])?;
    sandbox.commit(&top, "the same change")?;
    let onto = CommitId(rev(&sandbox, &top, "HEAD")?);
    let index = sandbox.path().join("tmp-index");

    let outcome = apply_commit(&sandbox.git()?, &top, &index, &onto, &p2)?;

    assert_eq!(outcome, ApplyOutcome::Empty);
    Ok(())
}

#[test]
fn path_with_space_and_accent() -> Result {
    let sandbox = Sandbox::new()?;
    let top = sandbox.init("repo")?;
    Sandbox::write(&top.join("a.md"), "a\n")?;
    sandbox.commit(&top, "base")?;
    let onto = CommitId(rev(&sandbox, &top, "HEAD")?);
    Sandbox::write(&top.join("notes/a b \u{e9}.txt"), "new\n")?;
    sandbox.commit(&top, "add")?;
    let added = rev(&sandbox, &top, "HEAD")?;
    let git = sandbox.git()?;
    let index = sandbox.path().join("tmp-index");

    let outcome = apply_commit(&git, &top, &index, &onto, &added)?;

    assert_eq!(outcome, ApplyOutcome::Clean);
    let tree = write_tree(&git, &top, &index)?;
    assert_eq!(
        sandbox.run(&top, &["show", &format!("{tree}:notes/a b \u{e9}.txt")])?,
        "new\n"
    );
    Ok(())
}

#[test]
fn user_diff_settings_do_not_change_the_patch() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, _, p2, onto) = moved_main(&sandbox)?;
    sandbox.run(&top, &["config", "diff.noprefix", "true"])?;
    sandbox.run(&top, &["config", "diff.mnemonicPrefix", "true"])?;
    sandbox.run(&top, &["config", "diff.renames", "copies"])?;
    let git = sandbox.git()?;
    let index = sandbox.path().join("tmp-index");

    let outcome = apply_commit(&git, &top, &index, &onto, &p2)?;

    assert_eq!(outcome, ApplyOutcome::Clean);
    let tree = write_tree(&git, &top, &index)?;
    assert_eq!(
        sandbox.run(&top, &["show", &format!("{tree}:g.md")])?,
        "g1\nG2\n"
    );
    Ok(())
}

/// `main` has `f.md`; the proposal on `agent/s1` runs `change` on the base, then `main` runs
/// `human`. Returns the top, the proposal and the head of `main`.
fn diverged(
    sandbox: &Sandbox,
    change: impl Fn(&Path) -> Result,
    human: impl Fn(&Path) -> Result,
) -> Result<(PathBuf, String, CommitId)> {
    let top = sandbox.init("repo")?;
    Sandbox::write(&top.join("f.md"), "one\ntwo\n")?;
    sandbox.commit(&top, "base")?;
    sandbox.run(&top, &["checkout", "-q", "-b", "agent/s1"])?;
    change(&top)?;
    sandbox.run(&top, &["add", "-A"])?;
    sandbox.commit(&top, "proposal")?;
    let proposal = rev(sandbox, &top, "HEAD")?;
    sandbox.run(&top, &["checkout", "-q", "main"])?;
    human(&top)?;
    sandbox.run(&top, &["add", "-A"])?;
    sandbox.commit(&top, "human")?;
    let onto = CommitId(rev(sandbox, &top, "HEAD")?);
    Ok((top, proposal, onto))
}

#[test]
fn delete_of_a_changed_file_is_a_conflict() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, proposal, onto) = diverged(
        &sandbox,
        |top| Ok(std::fs::remove_file(top.join("f.md"))?),
        |top| Sandbox::write(&top.join("f.md"), "ONE\ntwo\n"),
    )?;
    let index = sandbox.path().join("tmp-index");

    let outcome = apply_commit(&sandbox.git()?, &top, &index, &onto, &proposal)?;

    assert_eq!(outcome, ApplyOutcome::Conflict(vec![b"f.md".to_vec()]));
    Ok(())
}

#[test]
fn add_of_a_path_the_other_side_added_is_a_conflict() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, proposal, onto) = diverged(
        &sandbox,
        |top| Sandbox::write(&top.join("n.md"), "agent\n"),
        |top| Sandbox::write(&top.join("n.md"), "human\n"),
    )?;
    let index = sandbox.path().join("tmp-index");

    let outcome = apply_commit(&sandbox.git()?, &top, &index, &onto, &proposal)?;

    assert_eq!(outcome, ApplyOutcome::Conflict(vec![b"n.md".to_vec()]));
    Ok(())
}

#[test]
fn delete_of_an_unchanged_file_applies() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, proposal, onto) = diverged(
        &sandbox,
        |top| Ok(std::fs::remove_file(top.join("f.md"))?),
        |top| Sandbox::write(&top.join("g.md"), "g\n"),
    )?;
    let git = sandbox.git()?;
    let index = sandbox.path().join("tmp-index");

    let outcome = apply_commit(&git, &top, &index, &onto, &proposal)?;

    assert_eq!(outcome, ApplyOutcome::Clean);
    let tree = write_tree(&git, &top, &index)?;
    assert_eq!(
        sandbox.run(&top, &["ls-tree", "--name-only", &tree])?,
        "g.md\n"
    );
    Ok(())
}
