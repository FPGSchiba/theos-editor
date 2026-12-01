//! The session registry and session liveness (P07 §5.2, §5.3, §5.4).

use std::path::Path;
use std::time::{Duration, Instant};

use theos_studio::session::{self, Registry, SessionError, SessionFile};

use crate::common::{Error, HelperProcess, TempProject, TestResult, spawn_helper};
use crate::helper::HelperTask;
use crate::repo::Repo;

/// A synthetic session file with every field set.
fn sample(id: &str) -> SessionFile {
    let mut file = SessionFile {
        id: id.to_owned(),
        branch: format!("agent/{id}"),
        worktree: format!(".theos/cache/worktrees/{id}"),
        client: "synthetic-client 1.0".to_owned(),
        brief: "Synthetic brief".to_owned(),
        scope: vec!["lore/clues".to_owned()],
        base: "0123456789abcdef".to_owned(),
        opened_at: "2026-11-29T10:04:11Z".to_owned(),
        paused: true,
        proposals: 2,
        ..SessionFile::default()
    };
    file.ids.insert("T".to_owned(), vec![[300, 399]]);
    file.next_numbers.insert("T".to_owned(), 301);
    file
}

#[test]
fn round_trip() -> TestResult {
    let project = TempProject::new()?;
    let registry = Registry::at(project.root());
    let file = sample("s-0001");
    registry.write(&file)?;
    assert_eq!(registry.read("s-0001")?, file);
    assert!(matches!(
        registry.read("s-0002"),
        Err(SessionError::NotFound { .. })
    ));
    registry.remove("s-0001")?;
    assert!(registry.all()?.is_empty());
    Ok(())
}

#[test]
fn gitignore_is_written_and_ignores_itself() -> TestResult {
    let repo = Repo::committed("")?;
    let registry = Registry::at(repo.top());
    registry.write(&sample("s-0001"))?;
    registry.raise_high_water("T", 399)?;
    let gitignore = repo.top().join(".theos/sessions/.gitignore");
    assert_eq!(std::fs::read_to_string(gitignore)?, "*\n");
    let status = repo.run(&["status", "--porcelain", "--ignored"])?;
    assert!(
        status.lines().any(|l| l == "!! .theos/sessions/"),
        "status: {status}"
    );
    assert!(
        !status.lines().any(|l| l.starts_with("??")),
        "status: {status}"
    );
    Ok(())
}

#[test]
fn older_file_reads_defaults() -> TestResult {
    let project = TempProject::new()?;
    let dir = project.root().join(".theos/sessions");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("s-0001.json"),
        r#"{"id":"s-0001","branch":"agent/s-0001","proposals":1}"#,
    )?;
    let file = Registry::at(project.root()).read("s-0001")?;
    assert_eq!(file.id, "s-0001");
    assert_eq!(file.proposals, 1);
    assert!(file.rejected.is_empty() && file.log.is_empty() && !file.closing);
    assert_eq!(file.closed_at, None);
    Ok(())
}

#[test]
fn unreadable_file_names_its_path() -> TestResult {
    let project = TempProject::new()?;
    let registry = Registry::at(project.root());
    registry.write(&sample("s-0001"))?;
    registry.write(&sample("s-0003"))?;
    let broken = project.root().join(".theos/sessions/s-0002.json");
    std::fs::write(&broken, "{ not json")?;

    let Err(SessionError::Registry { path, .. }) = registry.read("s-0002") else {
        return Err("expected a Registry error".into());
    };
    assert_eq!(path, broken);

    let all = registry.all()?;
    assert_eq!(all.len(), 3);
    let good: Vec<&str> = all
        .iter()
        .filter_map(|r| r.as_ref().ok())
        .map(|f| f.id.as_str())
        .collect();
    assert_eq!(good, ["s-0001", "s-0003"]);
    assert!(matches!(&all[1], Err(SessionError::Registry { path, .. }) if *path == broken));
    Ok(())
}

#[test]
fn high_water_never_lowers() -> TestResult {
    let project = TempProject::new()?;
    let registry = Registry::at(project.root());
    assert!(registry.high_water()?.is_empty());
    registry.raise_high_water("T", 399)?;
    registry.raise_high_water("T", 100)?;
    registry.raise_high_water("C", 5)?;
    let water = registry.high_water()?;
    assert_eq!(water.get("T"), Some(&399));
    assert_eq!(water.get("C"), Some(&5));
    Ok(())
}

/// Starts a helper that holds the liveness lock of `id` until `stop` exists or it is killed.
fn alive_helper(root: &Path, id: &str, scratch: &Path) -> Result<HelperProcess, Error> {
    let task = HelperTask::Alive {
        root: root.to_path_buf(),
        id: id.to_owned(),
        ready: scratch.join("ready"),
        stop: scratch.join("stop"),
    };
    let mut child = spawn_helper(&task)?;
    child.wait_for(&scratch.join("ready"))?;
    Ok(child)
}

#[test]
fn alive_while_held_dead_after_drop() -> TestResult {
    let project = TempProject::new()?;
    let root = project.root();
    assert!(!session::is_alive(root, "s-0001")?);

    // Held in this process.
    let held = session::hold(root, "s-0001")?;
    assert!(session::is_alive(root, "s-0001")?);
    assert!(matches!(
        session::hold(root, "s-0001"),
        Err(SessionError::Live { .. })
    ));
    drop(held);
    assert!(!session::is_alive(root, "s-0001")?);

    // Held in a helper process, which exits.
    let scratch = tempfile::tempdir()?;
    let mut child = alive_helper(root, "s-0002", scratch.path())?;
    assert!(session::is_alive(root, "s-0002")?);
    std::fs::write(scratch.path().join("stop"), "stop")?;
    child.wait()?;
    assert!(!session::is_alive(root, "s-0002")?);

    // Held in a helper process, which is killed.
    let scratch = tempfile::tempdir()?;
    let mut child = alive_helper(root, "s-0003", scratch.path())?;
    assert!(session::is_alive(root, "s-0003")?);
    child.kill()?;
    child.wait()?;
    let start = Instant::now();
    while session::is_alive(root, "s-0003")? {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("the lock of a killed helper was never freed".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}
