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

// AC: CE-23.2
#[test]
fn blocks_are_disjoint_and_above_everything() -> TestResult {
    let (repo, workspace) = project()?;
    let registry = Registry::at(repo.top());
    registry.write(&session("s-0001", &[[1000, 1099]]))?;
    repo.run(&["checkout", "-q", "-b", "agent/s-0009"])?;
    put(repo.top(), "lore/truths/T-1250.md", b"# synthetic\n")?;
    repo.commit("branch id")?;
    repo.run(&["checkout", "-q", "main"])?;
    registry.raise_high_water("T", 1260)?;
    let git = repo.git()?;
    let held = lock::acquire(repo.top(), "test", Duration::ZERO)?;

    let first = ids::reserve(repo.top(), &git, &workspace, "T", &held)?;
    let second = ids::reserve(repo.top(), &git, &workspace, "T", &held)?;

    assert_eq!(first, [1261, 1360]);
    assert_eq!(second, [1361, 1460]);
    assert_eq!(registry.high_water()?.get("T"), Some(&1460));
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
