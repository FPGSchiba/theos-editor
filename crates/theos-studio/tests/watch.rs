//! The file watcher (P12). Synthetic project: only `theos.toml` and plain files.

use std::fs;
use std::sync::mpsc;
use std::time::Duration;

use theos_studio::Watcher;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn project() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("theos.toml"), "")?;
    fs::create_dir_all(dir.path().join("world"))?;
    fs::create_dir_all(dir.path().join(".theos/cache"))?;
    Ok(dir)
}

// AC: CE-34.2
#[test]
fn a_write_by_another_process_is_reported() -> TestResult {
    let dir = project()?;
    let (tx, rx) = mpsc::channel();
    let _watcher = Watcher::start(dir.path(), Duration::from_millis(100), move || {
        let _ = tx.send(());
    })?;
    let path = dir.path().join("world/x.md");
    std::thread::spawn(move || fs::write(path, "text\n"))
        .join()
        .map_err(|_| "writer panicked")??;
    rx.recv_timeout(Duration::from_secs(3))?;
    Ok(())
}

#[test]
fn cache_writes_are_ignored() -> TestResult {
    let dir = project()?;
    let (tx, rx) = mpsc::channel();
    let _watcher = Watcher::start(dir.path(), Duration::from_millis(100), move || {
        let _ = tx.send(());
    })?;
    // Let events of the fixture files, if the platform replays them, settle first.
    while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
    fs::write(dir.path().join(".theos/cache/x"), "cache")?;
    assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());
    Ok(())
}
