//! `theos review list | show | approve | reject`.

use serde_json::Value;

use crate::agent::{Agent, SHRINE_NEW, SHRINE_OLD};
use crate::common::{Sandbox, TestResult, stderr, stdout};

// AC: CE-25.2
#[test]
fn show_prints_word_diff_and_findings() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let proposed = agent.retitle_and_edit()?;

    let output = sandbox.run(&["review", "show", &proposed.entry], &agent.top)?;
    let text = stdout(&output);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(text.contains("lore/truths/T-001.md (T-001)"), "{text}");
    assert!(
        text.contains("~ title: Synthetic draft truth -> Synthetic retitled"),
        "{text}"
    );
    assert!(
        text.contains("world/synthetic-band/f04-synthetic/fates-shrine.md (fates-shrine)"),
        "{text}"
    );
    assert!(
        text.contains("[-text of the shrine.-] {+altar line.+}"),
        "{text}"
    );
    assert!(
        text.contains("lore/truths/T-001.md:7:9: warning lore/three-clue: "),
        "{text}"
    );

    let output = sandbox.run(&["review", "show", &proposed.entry, "--json"], &agent.top)?;
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: Value = serde_json::from_str(&stdout(&output))?;
    assert_eq!(json["entry"]["id"], proposed.entry.as_str());
    let files = json["files"].as_array().ok_or("files is no array")?;
    assert_eq!(files.len(), 2);
    let shrine = files
        .iter()
        .find(|file| file["id"] == "fates-shrine")
        .ok_or("no shrine file")?;
    let words = shrine["diff"]["words"].as_array().ok_or("no words")?;
    assert!(
        words
            .iter()
            .any(|w| w["op"] == "delete"
                && w["text"].as_str().is_some_and(|t| SHRINE_OLD.contains(t)))
    );
    assert!(
        words
            .iter()
            .any(|w| w["op"] == "insert" && SHRINE_NEW.contains(w["text"].as_str().unwrap_or("-")))
    );
    let title = files
        .iter()
        .find(|file| file["id"] == "T-001")
        .ok_or("no truth file")?;
    assert_eq!(title["diff"]["fields"][0]["key"], "title");
    assert_eq!(title["diff"]["fields"][0]["new"], "Synthetic retitled");
    assert_eq!(json["merged"]["state"], "findings");
    assert!(json["merged"]["findings"][0]["rule"].is_string());
    for key in ["errors", "warnings", "records"] {
        assert!(json["merged"].get(key).is_some(), "{key}");
    }
    agent.session.close(&agent.git)?;
    Ok(())
}

// AC: CE-24.3
#[test]
fn approve_waits_exit_3() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let proposed = agent.retitle()?;
    let path = agent.top.join("lore/truths/T-001.md");
    let text = std::fs::read_to_string(&path)?.replace("Synthetic statement", "Human statement");
    std::fs::write(&path, text)?;

    let output = sandbox.run(&["review", "approve", &proposed.entry], &agent.top)?;

    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let note = stderr(&output);
    assert!(
        note.contains("approval waits: uncommitted edits to T-001"),
        "{note}"
    );
    assert_eq!(stdout(&output), "");
    agent.session.close(&agent.git)?;
    Ok(())
}

#[test]
fn list_reject_approve_session_cmds() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let first = agent.retitle()?;
    let second = agent.propose(
        "Synthetic shrine",
        serde_json::json!([{ "op": "edit", "id": "fates-shrine",
            "edits": [{ "old": SHRINE_OLD, "new": SHRINE_NEW }] }]),
    )?;

    let listed = stdout(&sandbox.run(&["review", "list"], &agent.top)?);
    assert_eq!(listed.lines().count(), 2, "{listed}");
    assert!(
        listed.contains(&format!(
            "{}  low  pending  Synthetic retitle  T-001",
            first.entry
        )),
        "{listed}"
    );

    // reject needs a note: clap's usage error is exit 2
    let bare = sandbox.run(&["review", "reject", &first.entry], &agent.top)?;
    assert_eq!(bare.status.code(), Some(2), "{}", stderr(&bare));

    let rejected = sandbox.run(
        &["review", "reject", &first.entry, "--note", "synthetic note"],
        &agent.top,
    )?;
    assert_eq!(rejected.status.code(), Some(0), "{}", stderr(&rejected));
    let pending = stdout(&sandbox.run(&["review", "list"], &agent.top)?);
    assert_eq!(pending.lines().count(), 1, "{pending}");
    let all = stdout(&sandbox.run(&["review", "list", "--all"], &agent.top)?);
    assert_eq!(all.lines().count(), 2, "{all}");
    assert!(all.contains("rejected"), "{all}");
    let json: Value = serde_json::from_str(&stdout(
        &sandbox.run(&["review", "list", "--all", "--json"], &agent.top)?,
    ))?;
    assert_eq!(json["entries"].as_array().map(Vec::len), Some(2));

    let approved = sandbox.run(&["review", "approve", &second.entry], &agent.top)?;
    assert_eq!(approved.status.code(), Some(0), "{}", stderr(&approved));
    let head = sandbox.git(&["rev-parse", "HEAD"], &agent.top)?;
    assert!(
        stdout(&approved)
            .lines()
            .last()
            .is_some_and(|l| l == head.trim())
    );
    let again = sandbox.run(&["review", "approve", &second.entry], &agent.top)?;
    assert_eq!(again.status.code(), Some(2));
    assert!(stderr(&again).starts_with("error: "), "{}", stderr(&again));
    agent.session.close(&agent.git)?;
    Ok(())
}

#[test]
fn reject_json_prints_the_rejected_view() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let proposed = agent.retitle()?;

    let output = sandbox.run(
        &[
            "review",
            "reject",
            &proposed.entry,
            "--note",
            "synthetic note",
            "--json",
        ],
        &agent.top,
    )?;

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: Value = serde_json::from_str(&stdout(&output))?;
    assert_eq!(json["entry"], proposed.entry.as_str());
    assert_eq!(json["state"], "rejected");
    assert_eq!(json["note"], "synthetic note");
    agent.session.close(&agent.git)?;
    Ok(())
}

#[test]
fn approve_json_prints_the_approved_view() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let proposed = agent.retitle()?;

    let output = sandbox.run(
        &["review", "approve", &proposed.entry, "--json"],
        &agent.top,
    )?;

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: Value = serde_json::from_str(&stdout(&output))?;
    let head = sandbox.git(&["rev-parse", "HEAD"], &agent.top)?;
    assert_eq!(json["commit"], head.trim());
    agent.session.close(&agent.git)?;
    Ok(())
}

#[test]
fn approve_prints_the_warnings_of_the_merged_result() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    let proposed = agent.retitle_and_edit()?;

    let output = sandbox.run(&["review", "approve", &proposed.entry], &agent.top)?;

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("lore/three-clue"),
        "{}",
        stderr(&output)
    );
    agent.session.close(&agent.git)?;
    Ok(())
}

#[test]
fn approve_with_errors_prints_the_findings_and_exits_2() -> TestResult {
    let sandbox = Sandbox::new()?;
    let mut agent = Agent::open(&sandbox)?;
    // No clue reveals T-001 yet, so the proposal itself has no error.
    let clue_path = agent.top.join("lore/clues/C-001.md");
    let clue = std::fs::read_to_string(&clue_path)?.replace("reveals: T-001", "reveals: T-002");
    std::fs::write(&clue_path, clue)?;
    sandbox.git(
        &["commit", "-q", "-am", "the clue reveals T-002"],
        &agent.top,
    )?;
    let proposed = agent.propose(
        "Synthetic hidden truth",
        serde_json::json!([{ "op": "set", "id": "T-001", "fields": { "target": "never" } }]),
    )?;
    let revealing = "---\n# synthetic fixture (P07), not canon\nid: C-090\nkind: clue\n\
                     title: Synthetic revealing clue\nstatus: draft\nreveals: T-001\n\
                     moves_to: hinted\nwhere: [fates-shrine]\ngate: T1\n\
                     vector: synthetic vector\n---\nSynthetic.\n";
    std::fs::write(agent.top.join("lore/clues/C-090.md"), revealing)?;
    sandbox.git(&["add", "-A"], &agent.top)?;
    sandbox.git(
        &["commit", "-q", "-m", "a clue revealing T-001"],
        &agent.top,
    )?;

    let output = sandbox.run(&["review", "approve", &proposed.entry], &agent.top)?;

    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("lore/clues/C-090.md")
            && stdout(&output).contains("never-confirm"),
        "{}",
        stdout(&output)
    );
    assert!(
        stderr(&output).starts_with("error: "),
        "{}",
        stderr(&output)
    );
    let json = sandbox.run(
        &["review", "approve", &proposed.entry, "--json"],
        &agent.top,
    )?;
    assert_eq!(json.status.code(), Some(2), "{}", stderr(&json));
    assert_eq!(stdout(&json), "");
    agent.session.close(&agent.git)?;
    Ok(())
}
