//! Refusals and leftovers of the session commands (P07 §5.2).

use serde_json::json;
use theos_studio::propose::propose;
use theos_studio::session::{
    Closed, Registry, SessionError, cleanup_dead, close_from_outside, pause, remove,
};

use crate::common::{TempProject, TestResult};
use crate::propose::{git_of, open, project, request, set_title};

#[test]
fn removing_a_running_session_is_refused() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let session = open(&repo, &git, &[])?;
    let id = session.id().to_owned();

    let error = remove(repo.top(), &git, &id, &[])
        .err()
        .ok_or("a running session was removed")?;

    assert!(
        matches!(&error, SessionError::Live { id: live } if *live == id),
        "{error}"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn closing_a_closed_session_again_is_closed_now() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let steps = request("Synthetic", json!([set_title("T-001", "Synthetic")]))?;
    propose(&mut session, &git, "codex_propose", &steps)?;
    let id = session.id().to_owned();
    session.close(&git)?;

    let closed = close_from_outside(repo.top(), &git, &id)?;

    assert_eq!(closed, Closed::Now);
    Ok(())
}

#[test]
fn commands_on_an_unknown_session_say_not_found() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;

    let closed = close_from_outside(repo.top(), &git, "s-0042");
    let removed = remove(repo.top(), &git, "s-0042", &[]);
    let paused = pause(repo.top(), "s-0042", true);

    for result in [closed.map(|_| ()), removed, paused] {
        assert!(
            matches!(result, Err(SessionError::NotFound { .. })),
            "{result:?}"
        );
    }
    Ok(())
}

#[test]
fn an_unreadable_registry_file_is_left_alone_and_its_id_is_not_reused() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let folder = repo.top().join(".theos/sessions");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("s-0001.json"), "{ not json")?;

    let closed = cleanup_dead(repo.top(), &git)?;
    let session = open(&repo, &git, &[])?;

    assert!(closed.is_empty(), "{closed:?}");
    assert_eq!(session.id(), "s-0002");
    assert!(folder.join("s-0001.json").is_file());
    session.close(&git)?;
    Ok(())
}

#[test]
fn a_registry_folder_that_is_a_file_cannot_be_listed() -> TestResult {
    let project = TempProject::new()?;
    std::fs::create_dir_all(project.root().join(".theos"))?;
    std::fs::write(project.root().join(".theos/sessions"), "not a folder")?;

    let listed = Registry::at(project.root()).all();

    assert!(matches!(listed, Err(SessionError::Io { .. })), "{listed:?}");
    Ok(())
}

#[test]
fn removing_a_missing_registry_file_says_not_found() -> TestResult {
    let project = TempProject::new()?;

    let removed = Registry::at(project.root()).remove("s-0007");

    assert!(matches!(removed, Err(SessionError::NotFound { id }) if id == "s-0007"));
    assert!(Registry::at(project.root()).all()?.is_empty());
    Ok(())
}
