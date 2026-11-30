//! `session_open`, `codex_propose`, `script_propose` and `codex_read` from the session over
//! stdio (CE-26.1, CE-23.3, CE-23.4). The project is the synthetic `review` fixture.

use serde_json::{Value, json};
use theos_studio::Workspace;
use theos_studio::review::{self, ReviewPayload};
use theos_studio::session::{Closed, Registry, close_from_outside, pause};

use crate::common::{Error, Repo, TestResult, assert_error, text};

/// The shrine's text in the fixture.
const SHRINE_OLD: &str = "Synthetic text of the shrine.";

/// The three steps of a proposal: a new truth, an edit and a retitle.
pub fn three_steps() -> Value {
    json!({
        "summary": "Synthetic three steps",
        "steps": [
            { "op": "create", "kind": "truth",
              "fields": { "title": "Synthetic new truth", "target": "hinted" },
              "body": "Synthetic statement of a new truth.\n" },
            { "op": "edit", "id": "fates-shrine",
              "edits": [{ "old": SHRINE_OLD, "new": "Synthetic text of the shrine, edited." }] },
            { "op": "set", "id": "T-001", "fields": { "title": "Synthetic draft truth, retitled" } }
        ]
    })
}

/// A script of two beats.
pub fn script() -> Value {
    json!({
        "summary": "Synthetic script",
        "title": "Synthetic new script",
        "where": ["f04-synthetic"],
        "intro": "Synthetic intro.",
        "beats": [
            { "name": "Arrival", "at": "fates-shrine", "with": ["mother-ilse"], "when": "T1",
              "text": "Synthetic first beat." },
            { "name": "The murmur", "at": "fates-shrine", "reveals": ["C-001"], "when": "T1" }
        ]
    })
}

/// The ids of the entries of the review queue, newest first: what `theos review list` prints.
fn queued(repo: &Repo) -> Result<Vec<String>, Error> {
    let workspace = Workspace::open(&repo.project)?;
    Ok(review::list(&workspace, &repo.studio_git()?)?
        .iter()
        .map(|payload| match payload {
            ReviewPayload::Content(entry) => entry.id.clone(),
            _ => String::new(),
        })
        .collect())
}

// AC: CE-26.1
#[tokio::test]
async fn tools_exist_and_proposals_list() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    let names: Vec<String> = client
        .list_all_tools()
        .await?
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect();
    for name in [
        "codex_propose",
        "script_propose",
        "review_list",
        "session_open",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} not in {names:?}");
    }

    let code = client.structured("codex_propose", three_steps()).await?;
    assert_eq!(code["entry"], "s-0001.1");
    assert_eq!(code["significance"], "medium");
    assert!(code["findings"].is_array(), "{code}");
    let beats = client.structured("script_propose", script()).await?;
    assert_eq!(beats["entry"], "s-0001.2");

    assert_eq!(queued(&repo)?, ["s-0001.2", "s-0001.1"]);
    let listed = client.structured("review_list", json!({})).await?;
    let entries = listed["entries"].as_array().ok_or("no entries")?;
    let ids: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert_eq!(ids, ["s-0001.2", "s-0001.1"]);
    for entry in entries {
        for record in entry["records"].as_array().ok_or("no records")? {
            assert!(record["never"].is_boolean(), "{record}");
            assert!(record["locked"].is_array(), "{record}");
        }
    }
    // The registry log names the tool of each call; the client is the one that connected.
    let file = Registry::at(&repo.project).read("s-0001")?;
    let tools: Vec<&str> = file.log.iter().map(|line| line.tool.as_str()).collect();
    assert_eq!(tools, ["codex_propose", "script_propose"]);
    assert!(file.client.starts_with("rmcp "), "{}", file.client);
    client.cancel().await?;
    Ok(())
}

// AC: CE-23.3
#[tokio::test]
async fn paused_over_mcp() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    client.structured("codex_propose", three_steps()).await?;

    pause(&repo.project, "s-0001", true)?;
    let retitle = json!({ "summary": "Synthetic second", "steps": [
        { "op": "set", "id": "T-001", "fields": { "title": "Synthetic again" } }] });
    let second = client.call("codex_propose", retitle.clone()).await?;
    assert_error(&second, "paused")?;
    assert!(text(&second)?.starts_with("paused"), "{}", text(&second)?);
    // A script with a bad beat: the pause is answered first.
    let mut bad_script = script();
    bad_script["beats"][1]["name"] = json!(
        "two
lines"
    );
    let scripted = client.call("script_propose", bad_script).await?;
    assert_error(&scripted, "paused")?;
    assert!(
        text(&scripted)?.starts_with("paused"),
        "{}",
        text(&scripted)?
    );
    let listed = client.structured("review_list", json!({})).await?;
    assert_eq!(listed["entries"].as_array().map(Vec::len), Some(1));

    pause(&repo.project, "s-0001", false)?;
    let again = client.structured("codex_propose", retitle).await?;
    assert_eq!(again["entry"], "s-0001.2");
    client.cancel().await?;
    Ok(())
}

// AC: CE-23.4
#[tokio::test]
async fn closing_stdin_closes_session() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    client.structured("codex_propose", three_steps()).await?;
    let worktree = repo.project.join(".theos/cache/worktrees/s-0001");
    assert!(worktree.exists());

    // Stopping the client closes stdin and waits for the server to exit.
    client.cancel().await?;

    assert!(!worktree.exists(), "the worktree is still there");
    let branch = repo.git(&["rev-parse", "--verify", "agent/s-0001"])?;
    assert_eq!(branch.trim().len(), 40);
    assert!(
        Registry::at(&repo.project)
            .read("s-0001")?
            .closed_at
            .is_some()
    );
    Ok(())
}

#[tokio::test]
async fn no_review_verbs_over_mcp() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    for tool in client.list_all_tools().await? {
        for verb in ["approve", "reject", "pause", "resume", "close"] {
            assert!(!tool.name.contains(verb), "{} holds {verb}", tool.name);
        }
    }
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn session_open_is_set_once() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    let first = client
        .structured(
            "session_open",
            json!({ "brief": "Synthetic brief", "scope": ["lore"] }),
        )
        .await?;
    assert_eq!(first["id"], "s-0001");
    assert_eq!(first["branch"], "agent/s-0001");
    assert_eq!(first["scope"], json!(["lore"]));
    assert!(first["ids"].is_object(), "{first}");
    let again = client
        .structured("session_open", json!({ "brief": "Another", "scope": [] }))
        .await?;
    assert_eq!(again["id"], "s-0001");
    assert_eq!(again["brief"], "Synthetic brief");
    assert!(again["note"].is_string(), "{again}");

    // A step outside the scope is refused.
    let outside = client
        .call(
            "codex_propose",
            json!({ "summary": "Synthetic outside", "steps": [
                { "op": "edit", "id": "fates-shrine",
                  "edits": [{ "old": SHRINE_OLD, "new": "Synthetic." }] }] }),
        )
        .await?;
    assert_error(&outside, "out of scope")?;
    assert!(
        text(&outside)?.starts_with("out of scope"),
        "{}",
        text(&outside)?
    );
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn invalid_input_is_named() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    let missing = client
        .call(
            "codex_propose",
            json!({ "summary": "Synthetic", "steps": [
                { "op": "edit", "id": "fates-shrine",
                  "edits": [{ "old": "no such text", "new": "x" }] }] }),
        )
        .await?;
    assert_error(&missing, "invalid")?;
    assert!(
        text(&missing)?.starts_with("invalid"),
        "{}",
        text(&missing)?
    );
    let empty = client
        .call("codex_propose", json!({ "summary": " ", "steps": [] }))
        .await?;
    assert_error(&empty, "invalid")?;
    assert!(text(&empty)?.starts_with("invalid"), "{}", text(&empty)?);
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn codex_read_from_session() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    let none = client
        .call("codex_read", json!({ "id": "T-001", "from": "session" }))
        .await?;
    assert_error(&none, "no session is open")?;

    client.structured("codex_propose", three_steps()).await?;
    let title = "Synthetic draft truth, retitled";
    let read = client
        .structured("codex_read", json!({ "id": "T-001", "from": "session" }))
        .await?;
    assert!(read.to_string().contains(title), "{read}");
    let project = client
        .structured("codex_read", json!({ "id": "T-001" }))
        .await?;
    assert!(!project.to_string().contains(title), "{project}");
    let bad = client
        .call("codex_read", json!({ "id": "T-001", "from": "elsewhere" }))
        .await?;
    assert_error(&bad, "invalid")?;
    assert!(text(&bad)?.starts_with("invalid"), "{}", text(&bad)?);
    client.cancel().await?;
    Ok(())
}

// AC: CE-26.2
#[tokio::test]
async fn locked_over_mcp() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    let locked = client
        .call(
            "codex_propose",
            json!({ "summary": "Synthetic canon edit", "steps": [
                { "op": "edit", "id": "T-002",
                  "edits": [{ "old": "Synthetic statement", "new": "Another statement" }] }] }),
        )
        .await?;
    let message = text(&locked)?;
    assert_eq!(locked.is_error, Some(true), "{message}");
    assert!(message.starts_with("locked"), "{message}");
    assert!(
        message.contains("T-002") && message.contains("canon"),
        "{message}"
    );
    client.cancel().await?;
    Ok(())
}

// AC: CE-23.4
#[tokio::test]
async fn closed_from_outside_over_mcp() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    client.structured("codex_propose", three_steps()).await?;

    // The process is alive, so the human's close only sets `closing`.
    let closed = close_from_outside(&repo.project, &repo.studio_git()?, "s-0001")?;
    assert_eq!(closed, Closed::WhenIdle);

    let next = client.call("script_propose", script()).await?;
    assert_error(&next, "closed")?;
    assert!(text(&next)?.starts_with("closed"), "{}", text(&next)?);
    let worktree = repo.project.join(".theos/cache/worktrees/s-0001");
    assert!(!worktree.exists(), "the worktree is still there");
    let branch = repo.git(&["rev-parse", "--verify", "agent/s-0001"])?;
    assert_eq!(branch.trim().len(), 40);

    let again = client.call("session_open", json!({})).await?;
    assert!(text(&again)?.starts_with("closed"), "{}", text(&again)?);
    assert!(Registry::at(&repo.project).read("s-0002").is_err());
    client.cancel().await?;
    Ok(())
}
