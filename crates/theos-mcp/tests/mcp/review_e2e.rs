//! CE-25.1: a proposal over MCP, reviewed and decided with the built `theos` binary.
//!
//! The test lives here because it already speaks MCP; `CARGO_BIN_EXE_theos` is set only for the
//! package's own binaries, so `theos` is found next to `theos-mcp` in the target folder.

use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{Value, json};

use crate::common::{Error, Repo, TestResult};

/// The shrine's text in the fixture, and its edit.
const SHRINE_OLD: &str = "Synthetic text of the shrine.";
const SHRINE_NEW: &str = "Synthetic text of the shrine, reviewed.";

/// The built `theos` binary, next to `theos-mcp`.
fn theos_binary() -> Result<PathBuf, Error> {
    let mcp = PathBuf::from(env!("CARGO_BIN_EXE_theos-mcp"));
    let name = if cfg!(windows) { "theos.exe" } else { "theos" };
    let path = mcp.with_file_name(name);
    if !path.exists() {
        return Err(format!(
            "{} is missing: run `cargo build -p theos` first",
            path.display()
        )
        .into());
    }
    Ok(path)
}

/// Runs `theos <args>` in the project of `repo`, with its git isolation.
fn theos(repo: &Repo, args: &[&str]) -> Result<Output, Error> {
    Ok(Command::new(theos_binary()?)
        .args(args)
        .current_dir(&repo.project)
        .env("THEOS_CONFIG_DIR", repo.project.join(".theos/config-test"))
        .envs(repo.env())
        .output()?)
}

/// `theos <args>`, which must exit 0; returns stdout.
fn theos_ok(repo: &Repo, args: &[&str]) -> Result<String, Error> {
    let output = theos(repo, args)?;
    if !output.status.success() {
        return Err(format!(
            "theos {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// The two proposals of one session: a shrine edit and a retitle of another record, each its own
/// entry. Closes the client (and with it the session) and returns the entry ids.
async fn propose_two(repo: &Repo) -> Result<(String, String), Error> {
    let client = repo.client().await?;
    let first = client
        .structured(
            "codex_propose",
            json!({ "summary": "Synthetic shrine edit", "steps": [
                { "op": "edit", "id": "fates-shrine",
                  "edits": [{ "old": SHRINE_OLD, "new": SHRINE_NEW }] }
            ] }),
        )
        .await?;
    let second = client
        .structured(
            "codex_propose",
            json!({ "summary": "Synthetic retitle", "steps": [
                { "op": "set", "id": "T-001", "fields": { "title": "Synthetic retitled truth" } }
            ] }),
        )
        .await?;
    client.cancel().await?;
    let id = |value: &Value| Value::as_str(&value["entry"]).map(str::to_owned);
    Ok((
        id(&first).ok_or("no first entry")?,
        id(&second).ok_or("no second entry")?,
    ))
}

// AC: CE-25.1
#[tokio::test]
async fn review_end_to_end() -> TestResult {
    let repo = Repo::review()?;
    let shrine = repo
        .project
        .join("world/synthetic-band/f04-synthetic/fates-shrine.md");

    // One session with two entries: approving the only entry of a closed session deletes its
    // branch (spec 5.9), after which `list --all` could no longer show it as approved.
    let (first, second) = propose_two(&repo).await?;
    let listed = theos_ok(&repo, &["review", "list"])?;
    assert!(listed.contains(&first), "{listed}");
    theos_ok(&repo, &["review", "show", &first])?;

    theos_ok(&repo, &["review", "approve", &first])?;
    let message = repo.git(&["log", "-1", "--format=%B"])?;
    assert!(message.contains("Approved-by:"), "{message}");
    assert!(message.contains(&format!("Proposal: {first}")), "{message}");
    assert!(std::fs::read_to_string(&shrine)?.contains(SHRINE_NEW));

    let pending = theos_ok(&repo, &["review", "list"])?;
    assert!(!pending.contains(&first), "{pending}");
    let all = theos_ok(&repo, &["review", "list", "--all"])?;
    assert!(
        all.lines()
            .any(|line| line.contains(&first) && line.contains("approved")),
        "{all}"
    );

    theos_ok(
        &repo,
        &["review", "reject", &second, "--note", "synthetic note"],
    )?;
    let all = theos_ok(&repo, &["review", "list", "--all"])?;
    assert!(
        all.lines()
            .any(|line| line.contains(&second) && line.contains("rejected")),
        "{all}"
    );
    Ok(())
}
