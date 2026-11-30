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
