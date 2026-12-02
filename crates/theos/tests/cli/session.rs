//! `theos session list | pause | resume | close`.

use serde_json::Value;

use crate::agent::Agent;
use crate::common::{Sandbox, TestResult, stderr, stdout};

fn sessions(sandbox: &Sandbox, top: &std::path::Path) -> Result<Value, Box<dyn std::error::Error>> {
    let output = sandbox.run(&["session", "list", "--json"], top)?;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    Ok(serde_json::from_str(&stdout(&output))?)
}

#[test]
fn session_list_pause_resume() -> TestResult {
    let sandbox = Sandbox::new()?;
    let agent = Agent::open(&sandbox)?;
    let id = agent.session.id().to_owned();

    let listed = stdout(&sandbox.run(&["session", "list"], &agent.top)?);
    assert!(listed.contains(&id) && listed.contains("open"), "{listed}");
    assert_eq!(
        sessions(&sandbox, &agent.top)?["sessions"][0]["paused"],
        false
    );

    let paused = sandbox.run(&["session", "pause", &id], &agent.top)?;
    assert_eq!(paused.status.code(), Some(0), "{}", stderr(&paused));
    assert_eq!(
        sessions(&sandbox, &agent.top)?["sessions"][0]["paused"],
        true
    );

    let resumed = sandbox.run(&["session", "resume", &id], &agent.top)?;
    assert_eq!(resumed.status.code(), Some(0), "{}", stderr(&resumed));
    assert_eq!(
        sessions(&sandbox, &agent.top)?["sessions"][0]["paused"],
        false
    );

    let unknown = sandbox.run(&["session", "pause", "s-9999"], &agent.top)?;
    assert_eq!(unknown.status.code(), Some(2));
    assert!(
        stderr(&unknown).starts_with("error: "),
        "{}",
        stderr(&unknown)
    );
    agent.session.close(&agent.git)?;
    Ok(())
}

#[test]
fn close_remove_refuses_with_a_pending_entry() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let proposed = agent.retitle()?;
    let id = agent.session.id().to_owned();
    agent.session.close(&agent.git)?;

    let refused = sandbox.run(&["session", "close", &id, "--remove"], &agent.top)?;
    assert_eq!(refused.status.code(), Some(2), "{}", stdout(&refused));
    assert!(
        stderr(&refused).starts_with("error: ") && stderr(&refused).contains(&proposed.entry),
        "{}",
        stderr(&refused)
    );
    assert_eq!(
        sessions(&sandbox, &agent.top)?["sessions"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );

    let approved = sandbox.run(&["review", "approve", &proposed.entry], &agent.top)?;
    assert_eq!(approved.status.code(), Some(0), "{}", stderr(&approved));
    // the last approval of a closed session already deleted it
    assert_eq!(
        sessions(&sandbox, &agent.top)?["sessions"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );
    Ok(())
}

#[test]
fn close_remove_deletes_a_reviewed_session() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let proposed = agent.retitle()?;
    let id = agent.session.id().to_owned();
    agent.session.close(&agent.git)?;
    let note = sandbox.run(
        &[
            "review",
            "reject",
            &proposed.entry,
            "--note",
            "synthetic note",
        ],
        &agent.top,
    )?;
    assert_eq!(note.status.code(), Some(0), "{}", stderr(&note));

    let removed = sandbox.run(&["session", "close", &id, "--remove"], &agent.top)?;

    assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
    assert_eq!(
        sessions(&sandbox, &agent.top)?["sessions"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );
    let branches = sandbox.git(&["branch", "--list", "agent/*"], &agent.top)?;
    assert_eq!(branches.trim(), "");
    Ok(())
}

// AC: CE-23.4
#[test]
fn close_of_a_dead_session_removes_worktree_keeps_branch() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    agent.retitle()?;
    let id = agent.session.id().to_owned();
    let worktree = agent.top.join(".theos/cache/worktrees").join(&id);
    assert!(worktree.is_dir());
    // The owning process ends without closing, as a killed one does: its liveness lock is freed.
    let crate::agent::Agent { top, session, .. } = agent;
    drop(session);

    let closed = sandbox.run(&["session", "close", &id], &top)?;

    assert_eq!(closed.status.code(), Some(0), "{}", stderr(&closed));
    assert!(stdout(&closed).contains("closed"), "{}", stdout(&closed));
    assert!(!worktree.exists());
    let branches = sandbox.git(&["branch", "--list", &format!("agent/{id}")], &top)?;
    assert!(branches.contains(&format!("agent/{id}")), "{branches}");
    Ok(())
}

#[test]
fn list_text_names_paused_and_closed_sessions() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    agent.retitle()?;
    let id = agent.session.id().to_owned();
    let paused = sandbox.run(&["session", "pause", &id], &agent.top)?;
    assert_eq!(paused.status.code(), Some(0), "{}", stderr(&paused));
    let listed = stdout(&sandbox.run(&["session", "list"], &agent.top)?);
    assert!(listed.contains("paused"), "{listed}");
    let resumed = sandbox.run(&["session", "resume", &id], &agent.top)?;
    assert_eq!(resumed.status.code(), Some(0), "{}", stderr(&resumed));

    let crate::agent::Agent { top, session, .. } = agent;
    drop(session);
    let after = stdout(&sandbox.run(&["session", "list"], &top)?);
    assert!(after.contains(&id) && after.contains("closed"), "{after}");
    Ok(())
}

#[test]
fn actions_print_json_and_a_running_session_closes_when_idle() -> TestResult {
    let sandbox = Sandbox::new()?;
    let agent = Agent::open(&sandbox)?;
    let id = agent.session.id().to_owned();

    let paused = sandbox.run(&["session", "pause", &id, "--json"], &agent.top)?;
    let json: Value = serde_json::from_str(&stdout(&paused))?;
    assert_eq!(json["id"], id.as_str());
    assert_eq!(json["action"], "paused");

    let closing = sandbox.run(&["session", "close", &id], &agent.top)?;
    assert_eq!(closing.status.code(), Some(0), "{}", stderr(&closing));
    assert_eq!(stdout(&closing).trim(), format!("closing {id}"));
    drop(agent);
    Ok(())
}
