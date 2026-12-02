//! Reserved id blocks (P07 §5.4); sessions, branches and the project are synthetic.

use std::time::Duration;

use theos_studio::Workspace;
use theos_studio::create::{NewRequest, create};
use theos_studio::lock;
use theos_studio::session::{Registry, SessionFile, ids};

use crate::common::{Error, TestResult, put};
use crate::repo::Repo;

/// A repository holding the staged fixture project (highest `T-901`), opened.
fn project() -> Result<(Repo, Workspace), Error> {
    let repo = Repo::committed("")?;
    let workspace = Workspace::open(repo.top())?;
    Ok((repo, workspace))
}

/// A session file of `id` holding `blocks` of `T`.
fn session(id: &str, blocks: &[[u64; 2]]) -> SessionFile {
    let mut file = SessionFile {
        id: id.to_owned(),
        branch: format!("agent/{id}"),
        ..SessionFile::default()
    };
    file.ids.insert("T".to_owned(), blocks.to_vec());
    file
}

fn new_truth(workspace: &mut Workspace) -> Result<String, Error> {
    let request = NewRequest {
        kind: "truth",
        id: None,
        title: None,
        set: &[],
    };
    Ok(create(workspace, &request)?.id)
}

/// A synthetic truth record with `id`.
fn truth_file(id: &str) -> Vec<u8> {
    format!(
        "---
id: {id}
kind: truth
title: Synthetic truth
status: draft
target: hinted
---
Synthetic.
"
    )
    .into_bytes()
}

/// Puts `T-<number>` on a new branch `agent/<id>`, then goes back to `main`.
fn branch_with(repo: &Repo, id: &str, number: u64) -> TestResult {
    repo.run(&["checkout", "-q", "-b", &format!("agent/{id}")])?;
    put(
        repo.top(),
        &format!("lore/truths/T-{number}.md"),
        b"# synthetic
",
    )?;
    repo.commit("branch id")?;
    repo.run(&["checkout", "-q", "main"])?;
    Ok(())
}

/// Reserves one block of `T` in `repo`, opening the workspace after the caller's setup.
fn reserve_one(repo: &Repo) -> Result<[u64; 2], Error> {
    let workspace = Workspace::open(repo.top())?;
    let git = repo.git()?;
    let held = lock::acquire(repo.top(), "test", Duration::ZERO)?;
    Ok(ids::reserve(repo.top(), &git, &workspace, "T", &held)?)
}

// AC: CE-23.2
#[test]
fn blocks_are_disjoint_and_above_everything() -> TestResult {
    // Every source in turn is the unique maximum; the others lie below it.
    // The index alone (T-901 in the fixture).
    let (repo, _) = project()?;
    assert_eq!(reserve_one(&repo)?, [902, 1001]);

    // A registry block alone.
    let (repo, _) = project()?;
    Registry::at(repo.top()).write(&session("s-0001", &[[2000, 2099]]))?;
    assert_eq!(reserve_one(&repo)?, [2100, 2199]);

    // A branch id alone.
    let (repo, _) = project()?;
    branch_with(&repo, "s-0009", 3000)?;
    assert_eq!(reserve_one(&repo)?, [3001, 3100]);

    // The high-water mark alone.
    let (repo, _) = project()?;
    Registry::at(repo.top()).raise_high_water("T", 4000)?;
    assert_eq!(reserve_one(&repo)?, [4001, 4100]);

    // The index above a block, a branch and a mark.
    let (repo, _) = project()?;
    Registry::at(repo.top()).write(&session("s-0001", &[[2000, 2099]]))?;
    branch_with(&repo, "s-0009", 3000)?;
    Registry::at(repo.top()).raise_high_water("T", 4000)?;
    put(repo.top(), "lore/truths/T-5000.md", &truth_file("T-5000"))?;
    assert_eq!(reserve_one(&repo)?, [5001, 5100]);

    // Two reservations never overlap, and the mark follows.
    let (repo, workspace) = project()?;
    let git = repo.git()?;
    let held = lock::acquire(repo.top(), "test", Duration::ZERO)?;
    let first = ids::reserve(repo.top(), &git, &workspace, "T", &held)?;
    let second = ids::reserve(repo.top(), &git, &workspace, "T", &held)?;
    assert_eq!(second[0], first[1] + 1);
    assert_eq!(
        Registry::at(repo.top()).high_water()?.get("T"),
        Some(&second[1])
    );
    Ok(())
}

#[test]
fn block_starts_above_the_index() -> TestResult {
    let (repo, workspace) = project()?;
    let git = repo.git()?;
    let held = lock::acquire(repo.top(), "test", Duration::ZERO)?;
    let block = ids::reserve(repo.top(), &git, &workspace, "T", &held)?;
    assert_eq!(block, [902, 1001]);
    Ok(())
}

#[test]
fn next_in_block_never_repeats() {
    let mut file = session("s-0001", &[[10, 11], [20, 20]]);
    let mut next = || ids::next_in_block(&mut file, "T");
    assert_eq!(next().as_deref(), Some("T-010"));
    assert_eq!(next().as_deref(), Some("T-011"));
    assert_eq!(next().as_deref(), Some("T-020"));
    assert_eq!(next(), None);
    assert_eq!(file.next_numbers.get("T"), Some(&21));
    assert_eq!(ids::next_in_block(&mut file, "B"), None);
    let mut wide = session("s-0002", &[[998, 1001]]);
    let mut next = || ids::next_in_block(&mut wide, "T");
    assert_eq!(next().as_deref(), Some("T-0998"));
}

#[test]
fn numbered_prefixes_come_from_the_kinds() -> TestResult {
    let (_repo, workspace) = project()?;
    let mut found = ids::numbered_prefixes(workspace.registry());
    found.sort();
    assert_eq!(found, ["B", "C", "S", "T"]);
    Ok(())
}

// AC: CE-23.2
#[test]
fn new_skips_reserved() -> TestResult {
    let (repo, mut workspace) = project()?;
    let registry = Registry::at(repo.top());
    registry.write(&session("s-0001", &[[902, 1001]]))?;
    assert_eq!(new_truth(&mut workspace)?, "T-1002");
    Ok(())
}

#[test]
fn new_skips_everything_at_or_below_the_high_water_mark() -> TestResult {
    let (repo, mut workspace) = project()?;
    Registry::at(repo.top()).raise_high_water("T", 1500)?;
    assert_eq!(new_truth(&mut workspace)?, "T-1501");
    Ok(())
}

#[test]
fn removed_session_frees_nothing() -> TestResult {
    let (repo, workspace) = project()?;
    let registry = Registry::at(repo.top());
    let git = repo.git()?;
    let held = lock::acquire(repo.top(), "test", Duration::ZERO)?;
    let block = ids::reserve(repo.top(), &git, &workspace, "T", &held)?;
    registry.write(&session("s-0001", &[block]))?;
    registry.remove("s-0001")?;
    let again = ids::reserve(repo.top(), &git, &workspace, "T", &held)?;
    assert_eq!(again[0], block[1] + 1);
    Ok(())
}
