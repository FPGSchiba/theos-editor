//! The session lifecycle (P07 §5.2) on real git repositories; every session is synthetic.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use theos_studio::session::{
    self, Closed, Registry, Session, SessionError, SessionFile, cleanup_dead, close_from_outside,
    pause, remove,
};
use theos_vcs::{Git, repo, worktree};

use crate::common::{Error, HelperProcess, TestResult, put, spawn_helper};
use crate::helper::HelperTask;
use crate::repo::Repo;

/// A repository with the fixture project whose `.theos/cache` is ignored, like a content project.
fn project() -> Result<Repo, Error> {
    let repo = Repo::committed("")?;
    let ignore = repo.top().join(".gitignore");
    let mut text = std::fs::read_to_string(&ignore).unwrap_or_default();
    text.push_str("/.theos/cache\n");
    put(repo.top(), ".gitignore", text.as_bytes())?;
    repo.commit("ignore the cache")?;
    Ok(repo)
}

fn open(repo: &Repo, git: &Git) -> Result<Session, Error> {
    Ok(Session::open(
        repo.top(),
        git,
        "synthetic-client 1.0",
        "Synthetic brief",
        &[],
    )?)
}

fn worktree_dir(repo: &Repo, id: &str) -> PathBuf {
    repo.top().join(".theos/cache/worktrees").join(id)
}

fn listed(repo: &Repo, git: &Git, path: &Path) -> Result<bool, Error> {
    let Ok(want) = path.canonicalize() else {
        return Ok(false);
    };
    Ok(worktree::list(git, repo.top())?
        .iter()
        .any(|w| w.path.canonicalize().is_ok_and(|p| p == want)))
}

/// Commits a pending entry `<id>.1` on the session's branch by hand, as a proposal would: a
/// closed session with a pending entry keeps its branch.
fn pending_entry(repo: &Repo, id: &str) -> TestResult {
    let dir = worktree_dir(repo, id);
    let dir = dir.to_str().ok_or("worktree path is not UTF-8")?;
    let session = format!("Session: {id}");
    let proposal = format!("Proposal: {id}.1");
    repo.run(&[
        "-C",
        dir,
        "-c",
        "user.name=Synthetic",
        "-c",
        "user.email=synthetic@example.invalid",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "Synthetic proposal",
        "--trailer",
        &session,
        "--trailer",
        &proposal,
    ])?;
    Ok(())
}

/// A helper process that opens a session in `repo` and holds it until killed.
fn session_helper(repo: &Repo, scratch: &Path) -> Result<(HelperProcess, String), Error> {
    let task = HelperTask::Session {
        root: repo.top().to_path_buf(),
        git_config: repo.config_path().to_path_buf(),
        ready: scratch.join("ready"),
    };
    let mut child = spawn_helper(&task)?;
    child.wait_for(&scratch.join("ready"))?;
    let id = std::fs::read_to_string(scratch.join("ready"))?;
    Ok((child, id))
}

#[test]
fn open_creates_worktree_branch_registry() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let head = repo::head(&git, repo.top())?.ok_or("no head")?;
    let session = open(&repo, &git)?;
    assert_eq!(session.id(), "s-0001");
    assert!(worktree_dir(&repo, "s-0001").join("theos.toml").is_file());
    let tip = repo.run(&["rev-parse", "agent/s-0001"])?;
    assert_eq!(tip.trim(), head.0);
    let file = Registry::at(repo.top()).read("s-0001")?;
    assert_eq!(file.base, head.0);
    assert_eq!(file.branch, "agent/s-0001");
    assert_eq!(file.worktree, ".theos/cache/worktrees/s-0001");
    assert_eq!(file.client, "synthetic-client 1.0");
    assert_eq!(file.closed_at, None);
    for prefix in ["T", "B", "C", "S"] {
        assert_eq!(file.ids.get(prefix).map(Vec::len), Some(1), "{prefix}");
    }
    session.close(&git)?;
    Ok(())
}

#[test]
fn next_open_takes_the_next_id_and_workspace_is_on_the_worktree() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let first = open(&repo, &git)?;
    let mut second = open(&repo, &git)?;
    assert_eq!(second.id(), "s-0002");
    let root = second.workspace()?.project().root().canonicalize()?;
    assert_eq!(root, worktree_dir(&repo, "s-0002").canonicalize()?);
    pending_entry(&repo, "s-0002")?;
    second.close(&git)?;
    first.close(&git)?;
    // A branch that is left over counts, although its registry file is gone.
    Registry::at(repo.top()).remove("s-0002")?;
    let third = open(&repo, &git)?;
    assert_eq!(third.id(), "s-0003");
    third.close(&git)?;
    Ok(())
}

#[test]
fn open_refuses_detached_head() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    repo.run(&["checkout", "-q", "--detach"])?;
    assert!(matches!(
        Session::open(repo.top(), &git, "c", "", &[]),
        Err(SessionError::NoBranch)
    ));
    assert_eq!(
        worktree::branches(&git, repo.top(), "agent/")?,
        Vec::<String>::new()
    );
    Ok(())
}

// AC: CE-23.4
#[test]
fn close_removes_worktree_keeps_branch() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let mut session = open(&repo, &git)?;
    session.workspace()?;
    pending_entry(&repo, "s-0001")?;
    let tip = repo.run(&["rev-parse", "agent/s-0001"])?;
    let dir = worktree_dir(&repo, "s-0001");
    assert!(listed(&repo, &git, &dir)?);
    session.close(&git)?;
    assert!(!dir.exists());
    assert!(
        !worktree::list(&git, repo.top())?
            .iter()
            .any(|w| w.branch.as_deref() == Some("agent/s-0001"))
    );
    assert_eq!(repo.run(&["rev-parse", "agent/s-0001"])?, tip);
    let file = Registry::at(repo.top()).read("s-0001")?;
    assert!(file.closed_at.is_some());
    assert!(!session::is_alive(repo.top(), "s-0001")?);
    Ok(())
}

// AC: CE-23.4
#[test]
fn dead_session_is_closed_by_next_open() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let scratch = tempfile::tempdir()?;
    let (mut child, id) = session_helper(&repo, scratch.path())?;
    assert_eq!(id, "s-0001");
    let dir = worktree_dir(&repo, &id);
    assert!(dir.is_dir());
    pending_entry(&repo, &id)?;
    child.kill()?;
    child.wait()?;
    let start = Instant::now();
    while session::is_alive(repo.top(), &id)? {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("the lock of a killed helper was never freed".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let next = open(&repo, &git)?;
    assert_eq!(next.id(), "s-0002");
    assert!(!dir.exists());
    assert!(!listed(&repo, &git, &dir)?);
    assert!(worktree::branches(&git, repo.top(), "agent/")?.contains(&"agent/s-0001".to_owned()));
    assert!(Registry::at(repo.top()).read(&id)?.closed_at.is_some());
    next.close(&git)?;
    Ok(())
}

#[test]
fn orphan_worktree_is_removed() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let orphan = worktree_dir(&repo, "s-0099");
    worktree::add(&git, repo.top(), &orphan, "agent/s-0099", "HEAD")?;
    let other = repo.top().join("elsewhere");
    worktree::add(&git, repo.top(), &other, "side", "HEAD")?;
    assert!(orphan.is_dir());
    assert_eq!(cleanup_dead(repo.top(), &git)?, Vec::<String>::new());
    assert!(!orphan.exists());
    assert!(
        other.is_dir(),
        "a worktree outside the session folder stays"
    );
    assert!(worktree::branches(&git, repo.top(), "agent/")?.contains(&"agent/s-0099".to_owned()));
    Ok(())
}

#[test]
fn pause_sets_flag_and_refresh_sees_it() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let mut session = open(&repo, &git)?;
    assert!(!session.file.paused);
    pause(repo.top(), "s-0001", true)?;
    session.refresh()?;
    assert!(session.file.paused);
    pause(repo.top(), "s-0001", false)?;
    session.refresh()?;
    assert!(!session.file.paused);
    assert!(matches!(
        pause(repo.top(), "s-0042", true),
        Err(SessionError::NotFound { .. })
    ));
    session.close(&git)?;
    Ok(())
}

#[test]
fn close_from_outside_live_is_when_idle() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let scratch = tempfile::tempdir()?;
    let (mut child, id) = session_helper(&repo, scratch.path())?;
    assert_eq!(close_from_outside(repo.top(), &git, &id)?, Closed::WhenIdle);
    let file: SessionFile = Registry::at(repo.top()).read(&id)?;
    assert!(file.closing && file.closed_at.is_none());
    assert!(worktree_dir(&repo, &id).is_dir());
    assert!(matches!(
        remove(repo.top(), &git, &id, &[]),
        Err(SessionError::Live { .. })
    ));
    child.kill()?;
    child.wait()?;
    let start = Instant::now();
    while session::is_alive(repo.top(), &id)? {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("the lock of a killed helper was never freed".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(close_from_outside(repo.top(), &git, &id)?, Closed::Now);
    assert!(!worktree_dir(&repo, &id).exists());
    Ok(())
}

#[test]
fn remove_refuses_pending() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let session = open(&repo, &git)?;
    pending_entry(&repo, "s-0001")?;
    session.close(&git)?;
    assert!(matches!(
        remove(repo.top(), &git, "s-0001", &["s-0001.2".to_owned()]),
        Err(SessionError::Pending { entries, .. }) if entries == ["s-0001.2"]
    ));
    assert!(repo.run(&["rev-parse", "agent/s-0001"]).is_ok());
    remove(repo.top(), &git, "s-0001", &[])?;
    assert!(repo.run(&["rev-parse", "agent/s-0001"]).is_err());
    assert!(Registry::at(repo.top()).all()?.is_empty());
    Ok(())
}

#[test]
fn unreadable_registry_file_protects_its_worktree_and_id() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let session = open(&repo, &git)?;
    let dir = worktree_dir(&repo, "s-0001");
    // The process "ends" without closing: the lock is freed, the file is corrupted.
    drop(session);
    std::fs::write(repo.top().join(".theos/sessions/s-0001.json"), "{ not json")?;
    assert_eq!(cleanup_dead(repo.top(), &git)?, Vec::<String>::new());
    assert!(dir.is_dir(), "the worktree of an unreadable session stays");
    let next = open(&repo, &git)?;
    assert_eq!(next.id(), "s-0002");
    assert!(dir.is_dir());
    next.close(&git)?;
    Ok(())
}

#[test]
fn failed_open_removes_worktree_branch_and_file() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    // A folder where the id high-water file belongs makes reserving fail after the worktree.
    std::fs::create_dir_all(repo.top().join(".theos/sessions/ids.json"))?;
    assert!(Session::open(repo.top(), &git, "c", "", &[]).is_err());
    assert!(!worktree_dir(&repo, "s-0001").exists());
    assert_eq!(
        worktree::branches(&git, repo.top(), "agent/")?,
        Vec::<String>::new()
    );
    assert!(!repo.top().join(".theos/sessions/s-0001.json").exists());
    assert!(!listed(&repo, &git, &worktree_dir(&repo, "s-0001"))?);
    Ok(())
}

#[test]
fn id_of_a_removed_session_is_not_reused() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let session = open(&repo, &git)?;
    assert_eq!(session.id(), "s-0001");
    session.close(&git)?;
    match remove(repo.top(), &git, "s-0001", &[]) {
        Ok(()) | Err(SessionError::NotFound { .. }) => {}
        Err(error) => return Err(error.into()),
    }
    assert!(Registry::at(repo.top()).all()?.is_empty());
    let next = open(&repo, &git)?;
    assert_eq!(next.id(), "s-0002");
    next.close(&git)?;
    Ok(())
}

#[test]
fn orphan_worktree_that_cannot_go_does_not_block_cleanup() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let orphan = worktree_dir(&repo, "s-0099");
    worktree::add(&git, repo.top(), &orphan, "agent/s-0099", "HEAD")?;
    // A locked worktree is not removed by a single `--force`.
    let path = orphan.to_str().ok_or("path is not UTF-8")?;
    repo.run(&["worktree", "lock", "--reason", "synthetic", path])?;

    assert_eq!(cleanup_dead(repo.top(), &git)?, Vec::<String>::new());
    assert!(orphan.is_dir());
    let session = open(&repo, &git)?;
    session.close(&git)?;
    repo.run(&["worktree", "unlock", path])?;
    Ok(())
}

// AC: CE-23.4
#[test]
fn close_from_outside_of_a_killed_session_is_now() -> TestResult {
    let repo = project()?;
    let git = repo.git()?;
    let scratch = tempfile::tempdir()?;
    let (mut child, id) = session_helper(&repo, scratch.path())?;
    pending_entry(&repo, &id)?;
    child.kill()?;
    child.wait()?;
    let start = Instant::now();
    while session::is_alive(repo.top(), &id)? {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("the lock of a killed helper was never freed".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    assert_eq!(close_from_outside(repo.top(), &git, &id)?, Closed::Now);

    assert!(!worktree_dir(&repo, &id).exists());
    assert!(worktree::branches(&git, repo.top(), "agent/")?.contains(&format!("agent/{id}")));
    assert!(Registry::at(repo.top()).read(&id)?.closed_at.is_some());
    Ok(())
}
