//! Proposals on the agent route (P07 §5.5–§5.7) in real repositories made from the synthetic
//! `review` fixture.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use theos_studio::LockReason;
use theos_studio::propose::script::script_propose;
use theos_studio::propose::{ProposalRequest, ProposeError, Proposed, Step, propose};
use theos_studio::review::Significance;
use theos_studio::session::{Registry, Rejection, Session, pause};
use theos_vcs::Git;

use crate::common::{Error, TestResult, holds, put};
use crate::repo::Repo;

const SHRINE: &str = "world/synthetic-band/f04-synthetic/fates-shrine.md";
const SHRINE_LINE: &str = "Synthetic text of the shrine.";
const T001: &str = "lore/truths/T-001.md";

/// A repository with the `review` fixture whose `.theos/cache` is ignored.
pub(crate) fn project() -> Result<Repo, Error> {
    let repo = Repo::committed_from("review", "")?;
    put(repo.top(), ".gitignore", b"/.theos/cache\n")?;
    repo.commit("ignore the cache")?;
    Ok(repo)
}

/// The runner of `repo` with an identity, so that git can commit.
pub(crate) fn git_of(repo: &Repo) -> Result<Git, Error> {
    Ok(repo.git()?.with_env(&[
        ("GIT_AUTHOR_NAME", "Synthetic"),
        ("GIT_AUTHOR_EMAIL", "synthetic@example.invalid"),
        ("GIT_COMMITTER_NAME", "Synthetic"),
        ("GIT_COMMITTER_EMAIL", "synthetic@example.invalid"),
    ]))
}

pub(crate) fn open(repo: &Repo, git: &Git, scope: &[&str]) -> Result<Session, Error> {
    let scope: Vec<String> = scope.iter().map(|s| (*s).to_owned()).collect();
    Ok(Session::open(
        repo.top(),
        git,
        "synthetic-client 1.0",
        "Synthetic brief",
        &scope,
    )?)
}

/// The request with `summary` and the steps of the JSON array `steps`, read as an MCP client
/// sends them.
pub(crate) fn request(summary: &str, steps: Value) -> Result<ProposalRequest, Error> {
    Ok(ProposalRequest {
        summary: summary.to_owned(),
        steps: serde_json::from_value::<Vec<Step>>(steps)?,
    })
}

pub(crate) fn set_title(id: &str, title: &str) -> Value {
    json!({ "op": "set", "id": id, "fields": { "title": title } })
}

pub(crate) fn edit(id: &str, old: &str, new: &str) -> Value {
    json!({ "op": "edit", "id": id, "edits": [{ "old": old, "new": new }] })
}

pub(crate) fn worktree(repo: &Repo, session: &Session) -> PathBuf {
    repo.top().join(".theos/cache/worktrees").join(session.id())
}

/// Runs git in `dir` with the isolation of `repo`.
pub(crate) fn git_in(repo: &Repo, dir: &Path, args: &[&str]) -> Result<String, Error> {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", repo.config_path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

pub(crate) fn tip(repo: &Repo, session: &Session) -> Result<String, Error> {
    Ok(repo
        .run(&["rev-parse", &format!("agent/{}", session.id())])?
        .trim()
        .to_owned())
}

/// Asserts that the session's worktree has no change, tracked or untracked.
fn assert_clean(repo: &Repo, session: &Session) -> TestResult {
    let status = git_in(repo, &worktree(repo, session), &["status", "--porcelain"])?;
    assert_eq!(status, "", "the worktree has changes");
    Ok(())
}

/// Commits a change of the human, test setup only (no hook is installed in these repositories).
pub(crate) fn human_commit(repo: &Repo, path: &str, text: &str, message: &str) -> TestResult {
    put(repo.top(), path, text.as_bytes())?;
    repo.run(&["add", "--", path])?;
    repo.run(&[
        "-c",
        "user.name=Synthetic",
        "-c",
        "user.email=synthetic@example.invalid",
        "commit",
        "-q",
        "--no-verify",
        "-m",
        message,
    ])?;
    Ok(())
}

fn reject(repo: &Repo, session: &Session, entry: &str) -> TestResult {
    let registry = Registry::at(repo.top());
    let mut file = registry.read(session.id())?;
    file.rejected.insert(
        entry.to_owned(),
        Rejection {
            note: "synthetic note".to_owned(),
            by: "Synthetic".to_owned(),
            at: "2026-11-29T10:00:00Z".to_owned(),
            reverted: false,
        },
    );
    registry.write(&file)?;
    Ok(())
}

fn three_steps() -> Result<ProposalRequest, Error> {
    request(
        "Synthetic three steps",
        json!([
            {
                "op": "create",
                "kind": "truth",
                "fields": { "title": "Synthetic new truth", "target": "hinted" },
                "body": "Synthetic statement of a new truth.\n"
            },
            edit("fates-shrine", SHRINE_LINE, "Synthetic text of the shrine, edited."),
            set_title("T-001", "Synthetic draft truth, retitled"),
        ]),
    )
}

#[test]
fn three_steps_one_commit() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let human_head = repo.run(&["rev-parse", "HEAD"])?;
    let mut session = open(&repo, &git, &[])?;
    let before = tip(&repo, &session)?;

    let proposed: Proposed = propose(&mut session, &git, "codex_propose", &three_steps()?)?;

    assert_eq!(proposed.entry, "s-0001.1");
    assert_eq!(proposed.significance, Significance::Medium);
    let after = tip(&repo, &session)?;
    assert_eq!(proposed.commit, after);
    let count = repo.run(&["rev-list", "--count", &format!("{before}..{after}")])?;
    assert_eq!(count.trim(), "1");
    let message = repo.run(&["log", "-1", "--format=%B", &after])?;
    assert!(message.starts_with("Synthetic three steps\n"), "{message}");
    // The new truth sets `target`, a reveal field: medium (§5.10).
    for trailer in [
        "Session: s-0001",
        "Proposal: s-0001.1",
        "Significance: medium",
    ] {
        assert!(message.lines().any(|l| l == trailer), "{message}");
    }
    let files = repo.run(&["show", "--name-only", "--format=", &after])?;
    let mut files: Vec<&str> = files.lines().collect();
    files.sort_unstable();
    assert_eq!(
        files,
        ["lore/truths/T-001.md", "lore/truths/T-004.md", SHRINE]
    );
    // The human's tree and branch are untouched.
    assert_eq!(repo.run(&["rev-parse", "HEAD"])?, human_head);
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    assert!(!repo.top().join("lore/truths/T-004.md").exists());
    assert_clean(&repo, &session)?;
    let file = Registry::at(repo.top()).read(session.id())?;
    assert_eq!(file.proposals, 1);
    assert_eq!(file.next_numbers.get("T"), Some(&5));
    assert_eq!(
        file.log.last().map(|l| l.result.as_str()),
        Some("entry s-0001.1")
    );
    session.close(&git)?;
    Ok(())
}

// AC: CE-26.3
#[test]
fn blocking_step_commits_nothing() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let before = tip(&repo, &session)?;
    let steps = request(
        "Synthetic clue of a hidden truth",
        json!([
            set_title("T-001", "Synthetic draft truth, retitled"),
            {
                "op": "create",
                "kind": "clue",
                "fields": {
                    "title": "Synthetic clue of the hidden truth",
                    "reveals": "T-003",
                    "moves_to": "hinted",
                    "where": ["fates-shrine"],
                    "gate": "T1",
                    "vector": "synthetic vector"
                },
                "body": "Synthetic clue text.\n"
            }
        ]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("the proposal was committed")?;

    let ProposeError::Rejected { step, blocking, .. } = &error else {
        return Err(format!("expected Rejected, got {error}").into());
    };
    assert_eq!(*step, 1);
    assert!(
        blocking.iter().any(|f| f.rule == "lore/never-confirm"),
        "{blocking:?}"
    );
    assert_eq!(tip(&repo, &session)?, before);
    assert_clean(&repo, &session)?;

    let proposed = propose(
        &mut session,
        &git,
        "codex_propose",
        &request(
            "Synthetic retitle",
            json!([set_title("T-001", "Synthetic")]),
        )?,
    )?;
    assert_eq!(proposed.entry, "s-0001.1");
    assert_eq!(tip(&repo, &session)?, proposed.commit);
    session.close(&git)?;
    Ok(())
}

/// Proposes `steps`, which must be refused as `Locked` naming `id` with `reason`; nothing is
/// committed and the worktree is clean.
fn assert_locked(
    repo: &Repo,
    git: &Git,
    session: &mut Session,
    steps: Value,
    id: &str,
    reason: LockReason,
) -> TestResult {
    let before = tip(repo, session)?;
    let error = propose(
        session,
        git,
        "codex_propose",
        &request("Synthetic locked", steps)?,
    )
    .err()
    .ok_or("the proposal was committed")?;
    let ProposeError::Locked(records) = &error else {
        return Err(format!("expected Locked, got {error}").into());
    };
    assert!(
        records
            .iter()
            .any(|r| r.id == id && r.reasons.contains(&reason)),
        "{records:?}"
    );
    assert!(error.to_string().contains(id), "{error}");
    assert!(error.to_string().contains(reason.word()), "{error}");
    assert_eq!(tip(repo, session)?, before);
    assert_clean(repo, session)
}

// AC: CE-26.2
#[test]
fn locked_records_refused() -> TestResult {
    let repo = project()?;
    // The canon truth links to the shrine, so a rename of the shrine would rewrite it.
    let linked = std::fs::read_to_string(repo.top().join("lore/truths/T-002.md"))?.replace(
        "Synthetic statement of a canon truth.",
        "Synthetic statement of a canon truth at [[fates-shrine]].",
    );
    human_commit(&repo, "lore/truths/T-002.md", &linked, "link the shrine")?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;

    let canon = edit("T-002", "Synthetic statement", "Another statement");
    assert_locked(
        &repo,
        &git,
        &mut session,
        json!([canon]),
        "T-002",
        LockReason::Canon,
    )?;
    let never = set_title("T-003", "Synthetic retitle");
    assert_locked(
        &repo,
        &git,
        &mut session,
        json!([never]),
        "T-003",
        LockReason::Never,
    )?;
    let mirror = json!({ "op": "delete", "id": "E7" });
    assert_locked(
        &repo,
        &git,
        &mut session,
        json!([mirror]),
        "E7",
        LockReason::Formalism,
    )?;
    let rename = json!({ "op": "rename", "id": "fates-shrine", "to": "fates-altar" });
    assert_locked(
        &repo,
        &git,
        &mut session,
        json!([rename]),
        "T-002",
        LockReason::Canon,
    )?;
    assert_eq!(Registry::at(repo.top()).read(session.id())?.proposals, 0);
    session.close(&git)?;
    Ok(())
}

// AC: CE-23.3
#[test]
fn paused_session_fails() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let before = tip(&repo, &session)?;
    pause(repo.top(), session.id(), true)?;
    let steps = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic")]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("a paused session proposed")?;

    assert!(matches!(error, ProposeError::Paused), "{error}");
    assert!(error.to_string().contains("paused"), "{error}");
    assert_eq!(tip(&repo, &session)?, before);
    assert_clean(&repo, &session)?;

    pause(repo.top(), session.id(), false)?;
    let proposed = propose(&mut session, &git, "codex_propose", &steps)?;
    assert_eq!(tip(&repo, &session)?, proposed.commit);
    session.close(&git)?;
    Ok(())
}

#[test]
fn edit_not_found_and_ambiguous() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let before = tip(&repo, &session)?;

    let missing = request(
        "Synthetic",
        json!([edit("fates-shrine", "no such text", "x")]),
    )?;
    let error = propose(&mut session, &git, "codex_propose", &missing)
        .err()
        .ok_or("committed")?;
    assert!(
        matches!(&error, ProposeError::EditNotFound { id, old } if id == "fates-shrine" && old == "no such text"),
        "{error}"
    );

    // `Synthetic` is in the title and in the body.
    let twice = request("Synthetic", json!([edit("fates-shrine", "Synthetic", "x")]))?;
    let error = propose(&mut session, &git, "codex_propose", &twice)
        .err()
        .ok_or("committed")?;
    assert!(
        matches!(&error, ProposeError::EditAmbiguous { id, old } if id == "fates-shrine" && old == "Synthetic"),
        "{error}"
    );

    // A failing second step undoes the first.
    let late = request(
        "Synthetic",
        json!([
            set_title("T-001", "Synthetic retitle"),
            edit("fates-shrine", "no such text", "x")
        ]),
    )?;
    assert!(propose(&mut session, &git, "codex_propose", &late).is_err());
    assert!(
        std::fs::read_to_string(worktree(&repo, &session).join(T001))?
            .contains("title: Synthetic draft truth\n")
    );
    assert_eq!(tip(&repo, &session)?, before);
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

#[test]
fn unknown_record_and_empty_summary() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let unknown = request("Synthetic", json!([set_title("T-404", "x")]))?;
    let error = propose(&mut session, &git, "codex_propose", &unknown)
        .err()
        .ok_or("committed")?;
    assert!(
        matches!(&error, ProposeError::UnknownRecord { id } if id == "T-404"),
        "{error}"
    );
    let empty = request("  ", json!([set_title("T-001", "x")]))?;
    let error = propose(&mut session, &git, "codex_propose", &empty)
        .err()
        .ok_or("committed")?;
    assert!(matches!(error, ProposeError::Summary), "{error}");
    session.close(&git)?;
    Ok(())
}

#[test]
fn out_of_scope() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &["lore/clues"])?;
    let steps = request("Synthetic", json!([set_title("T-001", "x")]))?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::OutOfScope { path } if path == T001),
        "{error}"
    );
    let inside = request(
        "Synthetic",
        json!([set_title("C-001", "Synthetic clue, retitled")]),
    )?;
    propose(&mut session, &git, "codex_propose", &inside)?;
    // A created record outside the scope is caught on the plan.
    let created = request(
        "Synthetic",
        json!([{ "op": "create", "kind": "truth", "fields": { "target": "hinted" },
                 "body": "Synthetic statement.\n" }]),
    )?;
    let error = propose(&mut session, &git, "codex_propose", &created)
        .err()
        .ok_or("committed")?;
    assert!(matches!(&error, ProposeError::OutOfScope { .. }), "{error}");
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

#[test]
fn id_not_reserved() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let steps = request(
        "Synthetic",
        json!([{ "op": "create", "kind": "truth", "id": "T-900",
                 "fields": { "target": "hinted" }, "body": "Synthetic statement.\n" }]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::IdNotReserved { id } if id == "T-900"),
        "{error}"
    );
    // An id inside the block is taken as named.
    let inside = request(
        "Synthetic",
        json!([{ "op": "create", "kind": "truth", "id": "T-050",
                 "fields": { "target": "hinted" }, "body": "Synthetic statement.\n" }]),
    )?;
    propose(&mut session, &git, "codex_propose", &inside)?;
    assert!(
        worktree(&repo, &session)
            .join("lore/truths/T-050.md")
            .is_file()
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn behind_then_cleared_by_approval_or_rejection() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic agent line",
        json!([edit("fates-shrine", SHRINE_LINE, "Agent line.")]),
    )?;
    propose(&mut session, &git, "codex_propose", &first)?;
    let human =
        std::fs::read_to_string(repo.top().join(SHRINE))?.replace(SHRINE_LINE, "Human line.");
    human_commit(&repo, SHRINE, &human, "the human's line")?;
    let next = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitle")]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &next)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::Behind { records } if records == &["fates-shrine"]),
        "{error}"
    );
    assert_clean(&repo, &session)?;

    reject(&repo, &session, "s-0001.1")?;
    let proposed = propose(&mut session, &git, "codex_propose", &next)?;
    assert_eq!(proposed.entry, "s-0001.2");
    let shrine = std::fs::read_to_string(worktree(&repo, &session).join(SHRINE))?;
    assert!(shrine.contains("Human line."), "{shrine}");
    let log = repo.run(&["log", "--format=%B%x00", &format!("agent/{}", session.id())])?;
    assert!(
        log.split('\0').any(|m| m
            .trim_start()
            .starts_with("Revert \"Synthetic agent line\"")
            && m.lines().any(|l| l == "Reverts: s-0001.1")),
        "{log}"
    );
    let file = Registry::at(repo.top()).read(session.id())?;
    assert!(file.rejected.get("s-0001.1").is_some_and(|r| r.reverted));
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

/// The human approves the first of two proposals on the same line: the human's branch then
/// holds "Agent one." where the session holds "Agent two.". Before ruling R14 the next call was
/// `Behind` until the second entry was approved; the session now absorbs its own approval, so the
/// next call commits, and the second entry still approves.
#[test]
fn approval_of_a_stacked_entry_leaves_no_behind() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let one = request(
        "Synthetic one",
        json!([edit("fates-shrine", SHRINE_LINE, "Agent one.")]),
    )?;
    propose(&mut session, &git, "codex_propose", &one)?;
    let two = request(
        "Synthetic two",
        json!([edit("fates-shrine", "Agent one.", "Agent two.")]),
    )?;
    propose(&mut session, &git, "codex_propose", &two)?;
    let approve = |entry: &str| -> TestResult {
        let mut workspace = theos_studio::Workspace::open(repo.top())?;
        theos_studio::review::approve(&mut workspace, &git, entry)?;
        Ok(())
    };
    approve("s-0001.1")?;
    let next = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitle")]),
    )?;

    let proposed = propose(&mut session, &git, "codex_propose", &next)?;

    assert_eq!(proposed.entry, "s-0001.3");
    let shrine = std::fs::read_to_string(worktree(&repo, &session).join(SHRINE))?;
    assert!(shrine.contains("Agent two."), "{shrine}");
    assert_clean(&repo, &session)?;
    approve("s-0001.2")?;
    let human = std::fs::read_to_string(repo.top().join(SHRINE))?;
    assert!(human.contains("Agent two."), "{human}");
    session.close(&git)?;
    Ok(())
}

/// The human approves an entry, then edits the same line on their branch: the session absorbs
/// its own approval first, so the human's edit merges and the next proposal commits (ruling R14).
#[test]
fn behind_cleared_after_approval_and_human_edit() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let one = request(
        "Synthetic one",
        json!([edit("fates-shrine", SHRINE_LINE, "Agent one.")]),
    )?;
    propose(&mut session, &git, "codex_propose", &one)?;
    let mut workspace = theos_studio::Workspace::open(repo.top())?;
    theos_studio::review::approve(&mut workspace, &git, "s-0001.1")?;
    drop(workspace);
    let human =
        std::fs::read_to_string(repo.top().join(SHRINE))?.replace("Agent one.", "Human line.");
    human_commit(
        &repo,
        SHRINE,
        &human,
        "the human rewrites the approved line",
    )?;
    let next = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitle")]),
    )?;

    let proposed = propose(&mut session, &git, "codex_propose", &next)?;

    assert_eq!(proposed.entry, "s-0001.2");
    let shrine = std::fs::read_to_string(worktree(&repo, &session).join(SHRINE))?;
    assert!(shrine.contains("Human line."), "{shrine}");
    assert!(!shrine.contains("Agent one."), "{shrine}");
    assert_clean(&repo, &session)?;
    // A second proposal does not absorb the approval again.
    let again = request(
        "Synthetic retitle again",
        json!([set_title("T-001", "Synthetic retitle two")]),
    )?;
    assert_eq!(
        propose(&mut session, &git, "codex_propose", &again)?.entry,
        "s-0001.3"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn depends_on_rejected() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let one = request(
        "Synthetic one",
        json!([edit("fates-shrine", SHRINE_LINE, "Agent one.")]),
    )?;
    propose(&mut session, &git, "codex_propose", &one)?;
    let two = request(
        "Synthetic two",
        json!([edit("fates-shrine", "Agent one.", "Agent two.")]),
    )?;
    propose(&mut session, &git, "codex_propose", &two)?;
    let before = tip(&repo, &session)?;
    reject(&repo, &session, "s-0001.1")?;

    let next = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitle")]),
    )?;
    let error = propose(&mut session, &git, "codex_propose", &next)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::DependsOnRejected { entry, records }
            if entry == "s-0001.1" && records == &["fates-shrine"]),
        "{error}"
    );
    assert_eq!(tip(&repo, &session)?, before);
    assert_clean(&repo, &session)?;
    let file = Registry::at(repo.top()).read(session.id())?;
    assert!(file.rejected.get("s-0001.1").is_some_and(|r| !r.reverted));
    session.close(&git)?;
    Ok(())
}

#[test]
fn blocked_by_standing_error_on_branch() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    // A clue that reveals the `never` truth: an error, committed past the hook (setup only).
    let broken = "---\n# synthetic fixture (P07), not canon\nid: C-090\nkind: clue\n\
                  title: Synthetic broken clue\nstatus: draft\nreveals: T-003\nmoves_to: hinted\n\
                  where: [fates-shrine]\ngate: T1\nvector: synthetic vector\n---\nSynthetic.\n";
    human_commit(&repo, "lore/clues/C-090.md", broken, "a broken clue")?;
    let human_head = repo.run(&["rev-parse", "HEAD"])?;
    let steps = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitle")]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("committed")?;

    let ProposeError::Blocked(check) = &error else {
        return Err(format!("expected Blocked, got {error}").into());
    };
    assert!(holds(
        &check.findings,
        "lore/clues/C-090.md",
        "lore/never-confirm"
    ));
    assert!(error.to_string().contains("human's branch"), "{error}");
    assert_eq!(tip(&repo, &session)?, human_head.trim());
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

/// Installs a `pre-commit` hook that refuses every commit; the session's worktree shares it.
fn refusing_hook(repo: &Repo) -> Result<PathBuf, Error> {
    let hook = repo.top().join(".git/hooks/pre-commit");
    put(repo.top(), ".git/hooks/pre-commit", b"#!/bin/sh\nexit 1\n")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(hook)
}

#[test]
fn entry_number_never_reused_after_failed_commit() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let before = tip(&repo, &session)?;
    let hook = refusing_hook(&repo)?;
    let steps = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic")]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("the hook let the commit through")?;

    assert!(matches!(error, ProposeError::Git(_)), "{error}");
    assert_eq!(tip(&repo, &session)?, before);
    assert_clean(&repo, &session)?;
    assert_eq!(Registry::at(repo.top()).read(session.id())?.proposals, 1);

    std::fs::remove_file(hook)?;
    let proposed = propose(&mut session, &git, "codex_propose", &steps)?;
    assert_eq!(proposed.entry, "s-0001.2");
    session.close(&git)?;
    Ok(())
}

#[test]
fn empty_proposal_refused() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let before = tip(&repo, &session)?;
    for steps in [
        json!([]),
        json!([edit("fates-shrine", SHRINE_LINE, SHRINE_LINE)]),
    ] {
        let error = propose(
            &mut session,
            &git,
            "codex_propose",
            &request("Synthetic", steps)?,
        )
        .err()
        .ok_or("an empty proposal was committed")?;
        assert!(matches!(error, ProposeError::Empty), "{error}");
        assert_eq!(error.to_string(), "the proposal changes nothing");
    }
    assert_eq!(tip(&repo, &session)?, before);
    assert_eq!(Registry::at(repo.top()).read(session.id())?.proposals, 0);
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

#[test]
fn delete_and_rename_commit() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;

    // Nothing links to the clue C-002.
    let delete = request(
        "Synthetic delete",
        json!([{ "op": "delete", "id": "C-002" }]),
    )?;
    let deleted = propose(&mut session, &git, "codex_propose", &delete)?;
    let status = repo.run(&["show", "--name-status", "--format=", &deleted.commit])?;
    assert_eq!(status.trim(), "D\tlore/clues/C-002.md");
    assert_clean(&repo, &session)?;

    // Only drafts link to the shrine: C-001 and S-001.
    let rename = request(
        "Synthetic rename",
        json!([{ "op": "rename", "id": "fates-shrine", "to": "fates-altar" }]),
    )?;
    let renamed = propose(&mut session, &git, "codex_propose", &rename)?;
    let status = repo.run(&["show", "--name-status", "-M", "--format=", &renamed.commit])?;
    let altar = SHRINE.replace("fates-shrine", "fates-altar");
    assert!(
        status
            .lines()
            .any(|l| l.starts_with('R') && l.ends_with(&format!("{SHRINE}\t{altar}"))),
        "{status}"
    );
    assert!(
        status.lines().any(|l| l == "M\tlore/clues/C-001.md"),
        "{status}"
    );
    assert!(
        status.lines().any(|l| l == "M\tstory/scripts/S-001.md"),
        "{status}"
    );
    assert_eq!(renamed.significance, Significance::Medium);
    assert_eq!(
        repo.run(&[
            "rev-list",
            "--count",
            &format!("{}..{}", deleted.commit, renamed.commit)
        ])?
        .trim(),
        "1"
    );
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

#[test]
fn duplicate_entry_is_refused() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let one = request(
        "Synthetic one",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    propose(&mut session, &git, "codex_propose", &one)?;
    // A second commit with the same `Proposal:` trailer, made by hand (setup only).
    git_in(
        &repo,
        &worktree(&repo, &session),
        &[
            "-c",
            "user.name=Synthetic",
            "-c",
            "user.email=synthetic@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "Synthetic copy",
            "--trailer",
            "Proposal: s-0001.1",
        ],
    )?;
    reject(&repo, &session, "s-0001.1")?;
    let next = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic two")]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &next)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::DuplicateEntry { entry, commits } if entry == "s-0001.1" && commits.len() == 2),
        "{error}"
    );
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

/// A script request as an MCP client sends it.
fn script_request(extra: &Value) -> Result<theos_studio::propose::script::ScriptRequest, Error> {
    let mut base = json!({
        "summary": "Synthetic script",
        "title": "Synthetic new script",
        "where": ["f04-synthetic"],
        "intro": "Synthetic intro.",
        "beats": [
            { "name": "Arrival", "at": "fates-shrine", "with": ["mother-ilse"], "when": "T1",
              "text": "Synthetic first beat." },
            { "name": "The murmur", "at": "fates-shrine", "reveals": ["C-001"], "when": "T1" }
        ]
    });
    if let (Some(base), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
        base.extend(extra.clone());
    }
    Ok(serde_json::from_value(base)?)
}

#[test]
fn new_script_two_beats() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let request = script_request(&json!({}))?;

    let proposed = script_propose(&mut session, &git, &request)?;

    let files = repo.run(&["show", "--name-only", "--format=", &proposed.commit])?;
    let path = files.trim();
    assert!(path.starts_with("story/scripts/S-"), "{path}");
    let text = repo.run(&["show", &format!("{}:{path}", proposed.commit)])?;
    let record = theos_content::Record::parse(&text)?;
    let numbers: Vec<u32> = record.body().beats().iter().map(|b| b.number).collect();
    assert_eq!(numbers, [1, 2]);
    assert!(text.contains("where: [f04-synthetic]"), "{text}");
    assert!(text.contains("at:: [[fates-shrine]]"), "{text}");
    assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
    assert!(
        text.contains("---\nSynthetic intro.\n\n## Beat 1"),
        "{text}"
    );
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}

#[test]
fn existing_script_replaced() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let request = script_request(&json!({ "id": "S-001", "intro": null }))?;

    let proposed = script_propose(&mut session, &git, &request)?;

    let text = repo.run(&[
        "show",
        &format!("{}:story/scripts/S-001.md", proposed.commit),
    ])?;
    let record = theos_content::Record::parse(&text)?;
    assert_eq!(record.body().beats().len(), 2);
    assert!(text.contains("Synthetic first beat."), "{text}");
    assert!(!text.contains("Synthetic line."), "{text}");
    assert!(text.contains("title: Synthetic new script"), "{text}");
    // Fields the request does not name stay.
    assert!(text.contains("status: draft"), "{text}");
    assert!(
        text.contains("# synthetic fixture (P07), not canon"),
        "{text}"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn bad_beat_is_named() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let mut request = script_request(&json!({}))?;
    request.beats[1].name = "two\nlines".to_owned();

    let error = script_propose(&mut session, &git, &request)
        .err()
        .ok_or("proposed")?;

    assert!(
        matches!(&error, ProposeError::Script { message } if message.contains("beat 2")),
        "{error}"
    );
    session.close(&git)?;
    Ok(())
}

// AC: CE-23.3
#[test]
fn paused_session_fails_script_propose_first() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    pause(repo.top(), session.id(), true)?;
    // A bad beat as well: the pause is answered before the script is written.
    let mut request = script_request(&json!({}))?;
    request.beats[1].name = "two\nlines".to_owned();

    let error = script_propose(&mut session, &git, &request)
        .err()
        .ok_or("a paused session proposed")?;

    assert!(matches!(error, ProposeError::Paused), "{error}");
    let file = Registry::at(repo.top()).read(session.id())?;
    assert!(
        file.log.iter().any(|line| line.tool == "script_propose"),
        "{:?}",
        file.log
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn script_rewrite_keeps_a_field_the_human_changed_since() -> TestResult {
    const S001: &str = "story/scripts/S-001.md";
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let text = std::fs::read_to_string(repo.top().join(S001))?;
    let human = text.replace(
        "status: draft
",
        "status: draft
tags: [synthetic-human]
",
    );
    assert_ne!(human, text);
    human_commit(&repo, S001, &human, "the human's status")?;
    let request = script_request(&json!({ "id": "S-001" }))?;

    let proposed = script_propose(&mut session, &git, &request)?;

    let text = repo.run(&["show", &format!("{}:{S001}", proposed.commit)])?;
    assert!(text.contains("tags: [synthetic-human]"), "{text}");
    assert!(text.contains("Synthetic first beat."), "{text}");
    session.close(&git)?;
    Ok(())
}

#[test]
fn script_propose_refuses_a_record_of_another_kind() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let before = tip(&repo, &session)?;
    let request = script_request(&json!({ "id": "fates-shrine" }))?;

    let error = script_propose(&mut session, &git, &request)
        .err()
        .ok_or("a location was written as a script")?;

    assert!(
        matches!(&error, ProposeError::Script { message }
            if message.contains("`fates-shrine` is a location, not a script")),
        "{error}"
    );
    assert_eq!(tip(&repo, &session)?, before);
    assert_clean(&repo, &session)?;
    session.close(&git)?;
    Ok(())
}
