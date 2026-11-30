//! Approving one proposal onto the human's branch and showing it (P07 §5.9, §5.12) in real
//! repositories made from the synthetic `review` fixture.

use std::collections::BTreeMap;

use serde_json::json;
use theos_content::Span;
use theos_content::diff::{FieldDelta, FieldsDiff, RecordDiff, WordOp};
use theos_studio::Workspace;
use theos_studio::diff::FileDiff;
use theos_studio::propose::{Proposed, propose};
use theos_studio::review::{
    EntryState, MergedResult, ReviewError, approve, approve_with, find, list, reject, show,
};
use theos_studio::session::{Registry, Session};
use theos_vcs::Git;

use crate::common::{Error, TestResult, files, holds, put};
use crate::propose::{
    edit, git_in, git_of, human_commit, open, project, request, set_title, worktree,
};
use crate::repo::Repo;

const T001: &str = "lore/truths/T-001.md";
const C001: &str = "lore/clues/C-001.md";
const S001: &str = "story/scripts/S-001.md";
const SHRINE: &str = "world/synthetic-band/f04-synthetic/fates-shrine.md";
const SHRINE_LINE: &str = "Synthetic text of the shrine.";

/// Proposes `steps` with `summary` in `session`.
fn proposal(
    session: &mut Session,
    git: &Git,
    summary: &str,
    steps: serde_json::Value,
) -> Result<Proposed, Error> {
    Ok(propose(
        session,
        git,
        "codex_propose",
        &request(summary, steps)?,
    )?)
}

/// A repository with one session that proposed a new title for `T-001` (entry `s-0001.1`).
fn retitled() -> Result<(Repo, Git, Session), Error> {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    proposal(
        &mut session,
        &git,
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitled")]),
    )?;
    Ok((repo, git, session))
}

fn head(repo: &Repo) -> Result<String, Error> {
    Ok(repo.run(&["rev-parse", "HEAD"])?.trim().to_owned())
}

fn read(repo: &Repo, path: &str) -> Result<Vec<u8>, Error> {
    Ok(std::fs::read(repo.top().join(path))?)
}

fn approve_in(
    repo: &Repo,
    git: &Git,
    entry: &str,
) -> Result<theos_studio::review::Approved, ReviewError> {
    let mut workspace = Workspace::open(repo.top()).map_err(ReviewError::from)?;
    approve(&mut workspace, git, entry)
}

fn state(repo: &Repo, git: &Git, entry: &str) -> Result<EntryState, Error> {
    let workspace = Workspace::open(repo.top())?;
    Ok(find(&workspace, git, entry)?.state)
}

/// `HEAD`, the bytes of git's index file, and the working-tree files by path.
type Untouched = (String, Vec<u8>, BTreeMap<String, Vec<u8>>);

/// What an approval must leave alone: `HEAD`, git's index file and every working-tree file
/// outside `.git` and `.theos` (whose lock files are held open).
fn untouched_state(repo: &Repo) -> Result<Untouched, Error> {
    let mut tree = BTreeMap::new();
    for entry in std::fs::read_dir(repo.top())? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" || name == ".theos" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            for (path, bytes) in files(&entry.path())? {
                tree.insert(format!("{name}/{path}"), bytes);
            }
        } else {
            tree.insert(name, std::fs::read(entry.path())?);
        }
    }
    Ok((head(repo)?, read(repo, ".git/index")?, tree))
}

#[test]
fn approve_applies_one_proposal() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = proposal(
        &mut session,
        &git,
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitled")]),
    )?;
    let second = proposal(
        &mut session,
        &git,
        "Synthetic shrine",
        json!([edit("fates-shrine", SHRINE_LINE, "Synthetic altar line.")]),
    )?;
    let old_head = head(&repo)?;

    let approved = approve_in(&repo, &git, &second.entry)?;

    assert_eq!(approved.entry, second.entry);
    assert_eq!(approved.commit.0, head(&repo)?);
    assert_eq!(repo.run(&["rev-parse", "HEAD^"])?.trim(), old_head);
    assert_eq!(
        repo.run(&["rev-list", "--count", "--merges", "-1", "HEAD"])?
            .trim(),
        "0"
    );
    let message = repo.run(&["log", "-1", "--format=%B"])?;
    assert!(message.starts_with("Synthetic shrine\n"), "{message}");
    for trailer in [
        "Session: s-0001",
        "Proposal: s-0001.2",
        "Approved-by: Synthetic <synthetic@example.invalid>",
    ] {
        assert!(message.lines().any(|l| l == trailer), "{message}");
    }
    let shrine = String::from_utf8(read(&repo, SHRINE)?)?;
    assert!(shrine.contains("Synthetic altar line."), "{shrine}");
    assert!(!String::from_utf8(read(&repo, T001)?)?.contains("Synthetic retitled"));
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    assert_eq!(state(&repo, &git, &first.entry)?, EntryState::Pending);
    assert_eq!(state(&repo, &git, &second.entry)?, EntryState::Approved);
    assert!(
        approved
            .check
            .findings
            .iter()
            .all(|f| f.path != SHRINE || !matches!(f.severity, theos_content::Severity::Error))
    );
    let again = approve_in(&repo, &git, &second.entry)
        .err()
        .ok_or("approved twice")?;
    assert!(
        matches!(&again, ReviewError::NotPending { state, .. } if state == "approved"),
        "{again}"
    );
    session.close(&git)?;
    Ok(())
}

// AC: CE-24.1
#[test]
fn approve_aborts_on_errors() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    // No clue reveals T-001, so the proposal itself has no error.
    let clue = String::from_utf8(read(&repo, C001)?)?.replace("reveals: T-001", "reveals: T-002");
    human_commit(&repo, C001, &clue, "the clue reveals T-002")?;
    let mut session = open(&repo, &git, &[])?;
    let proposed = proposal(
        &mut session,
        &git,
        "Synthetic hidden truth",
        json!([{ "op": "set", "id": "T-001", "fields": { "target": "never" } }]),
    )?;
    // The human then commits a clue that reveals T-001.
    let revealing = "---\n# synthetic fixture (P07), not canon\nid: C-090\nkind: clue\n\
                     title: Synthetic revealing clue\nstatus: draft\nreveals: T-001\n\
                     moves_to: hinted\nwhere: [fates-shrine]\ngate: T1\n\
                     vector: synthetic vector\n---\nSynthetic.\n";
    human_commit(
        &repo,
        "lore/clues/C-090.md",
        revealing,
        "a clue revealing T-001",
    )?;
    let before = untouched_state(&repo)?;

    let error = approve_in(&repo, &git, &proposed.entry)
        .err()
        .ok_or("approved")?;

    let ReviewError::Errors(view) = &error else {
        return Err(format!("expected Errors, got {error}").into());
    };
    assert!(view.check.blocks());
    assert!(holds(
        &view.check.findings,
        "lore/clues/C-090.md",
        "lore/never-confirm"
    ));
    assert!(holds(
        &view.introduced,
        "lore/clues/C-090.md",
        "lore/never-confirm"
    ));
    assert!(view.standing.is_empty(), "{:?}", view.standing);
    assert!(
        before == untouched_state(&repo)?,
        "the approval wrote something"
    );
    assert_eq!(state(&repo, &git, &proposed.entry)?, EntryState::Pending);
    session.close(&git)?;
    Ok(())
}

/// Approving `s-0001.1` (a new title of T-001) while T-001 has an uncommitted edit, staged when
/// `staged`, waits and names T-001; nothing is written.
fn waits_on_edit(staged: bool) -> TestResult {
    let (repo, git, session) = retitled()?;
    let text =
        String::from_utf8(read(&repo, T001)?)?.replace("Synthetic statement", "Human statement");
    put(repo.top(), T001, text.as_bytes())?;
    if staged {
        repo.run(&["add", "--", T001])?;
    }
    let before = untouched_state(&repo)?;

    let error = approve_in(&repo, &git, "s-0001.1")
        .err()
        .ok_or("approved")?;

    assert!(
        matches!(&error, ReviewError::Waiting { records } if records == &["T-001"]),
        "{error}"
    );
    assert!(
        before == untouched_state(&repo)?,
        "the approval wrote something"
    );
    assert_eq!(state(&repo, &git, "s-0001.1")?, EntryState::Pending);
    session.close(&git)?;
    Ok(())
}

// AC: CE-24.3
#[test]
fn approve_waits_on_unstaged_edit() -> TestResult {
    waits_on_edit(false)
}

// AC: CE-24.3
#[test]
fn approve_waits_on_staged_edit() -> TestResult {
    waits_on_edit(true)
}

// AC: CE-24.3
#[test]
fn approve_ignores_edits_to_other_records() -> TestResult {
    let (repo, git, session) = retitled()?;
    let clue =
        String::from_utf8(read(&repo, C001)?)?.replace("Synthetic clue text 1.", "Human clue.");
    put(repo.top(), C001, clue.as_bytes())?;
    let script =
        String::from_utf8(read(&repo, S001)?)?.replace("Synthetic opening", "Human opening");
    put(repo.top(), S001, script.as_bytes())?;
    repo.run(&["add", "--", S001])?;

    approve_in(&repo, &git, "s-0001.1")?;

    assert_eq!(read(&repo, C001)?, clue.as_bytes());
    assert_eq!(read(&repo, S001)?, script.as_bytes());
    assert_eq!(repo.run(&["diff", "--cached", "--name-only"])?.trim(), S001);
    assert_eq!(repo.run(&["diff", "--name-only"])?.trim(), C001);
    assert!(String::from_utf8(read(&repo, T001)?)?.contains("Synthetic retitled"));
    session.close(&git)?;
    Ok(())
}

#[test]
fn conflict_names_records() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let proposed = proposal(
        &mut session,
        &git,
        "Synthetic agent line",
        json!([edit("fates-shrine", SHRINE_LINE, "Agent line.")]),
    )?;
    let human = String::from_utf8(read(&repo, SHRINE)?)?.replace(SHRINE_LINE, "Human line.");
    human_commit(&repo, SHRINE, &human, "the human's line")?;
    let before = untouched_state(&repo)?;

    let error = approve_in(&repo, &git, &proposed.entry)
        .err()
        .ok_or("approved")?;

    assert!(
        matches!(&error, ReviewError::Conflict { records } if records == &["fates-shrine"]),
        "{error}"
    );
    assert!(
        before == untouched_state(&repo)?,
        "the approval wrote something"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn already_applied() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let proposed = proposal(
        &mut session,
        &git,
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitled")]),
    )?;
    let same = repo.run(&["show", &format!("{}:{T001}", proposed.commit)])?;
    human_commit(&repo, T001, &same, "the human makes the same change")?;
    let before = untouched_state(&repo)?;

    let error = approve_in(&repo, &git, &proposed.entry)
        .err()
        .ok_or("approved")?;

    assert!(matches!(error, ReviewError::AlreadyApplied), "{error}");
    assert!(
        before == untouched_state(&repo)?,
        "the approval wrote something"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn head_moved_during_approval() -> TestResult {
    let (repo, git, session) = retitled()?;
    let t001 = read(&repo, T001)?;
    let mut workspace = Workspace::open(repo.top())?;
    let human_moves = || {
        let moved = repo.run(&[
            "-c",
            "user.name=Synthetic",
            "-c",
            "user.email=synthetic@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "--no-verify",
            "-m",
            "the human commits meanwhile",
        ]);
        assert!(moved.is_ok(), "{moved:?}");
    };

    let error = approve_with(&mut workspace, &git, "s-0001.1", &human_moves)
        .err()
        .ok_or("approved")?;

    assert!(matches!(error, ReviewError::HeadMoved), "{error}");
    let subject = repo.run(&["log", "-1", "--format=%s"])?;
    assert_eq!(subject.trim(), "the human commits meanwhile");
    assert_eq!(read(&repo, T001)?, t001);
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    assert_eq!(state(&repo, &git, "s-0001.1")?, EntryState::Pending);
    session.close(&git)?;
    Ok(())
}

#[test]
fn landed_names_commit_and_paths_when_the_checkout_fails() -> TestResult {
    let (repo, git, session) = retitled()?;
    let mut workspace = Workspace::open(repo.top())?;
    let lock = repo.top().join(".git/index.lock");
    // Taken after the commit is made: `update-ref` lands, the checkout cannot take the index.
    let take_index = || {
        let taken = std::fs::write(&lock, b"");
        assert!(taken.is_ok(), "{taken:?}");
    };

    let error = approve_with(&mut workspace, &git, "s-0001.1", &take_index)
        .err()
        .ok_or("approved")?;
    std::fs::remove_file(&lock)?;

    let ReviewError::Landed { commit, paths, .. } = &error else {
        return Err(format!("expected Landed, got {error}").into());
    };
    assert_eq!(*commit, head(&repo)?);
    assert_eq!(paths, &[T001]);
    assert!(error.to_string().contains(commit.as_str()), "{error}");
    assert!(!error.to_string().contains("  "), "{error}");
    assert!(
        error
            .to_string()
            .contains("; run `git checkout HEAD -- <path>`"),
        "{error}"
    );
    assert_eq!(state(&repo, &git, "s-0001.1")?, EntryState::Approved);
    session.close(&git)?;
    Ok(())
}

#[test]
fn crlf_autocrlf_checkout() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    // The session's worktree is checked out before `core.autocrlf` is set: only the human's
    // T-001 is checked out with CRLF.
    let mut session = open(&repo, &git, &[])?;
    repo.run(&["config", "core.autocrlf", "true"])?;
    std::fs::remove_file(repo.top().join(T001))?;
    repo.run(&["checkout", "--", T001])?;
    assert!(
        read(&repo, T001)?.windows(2).any(|w| w == b"\r\n"),
        "not checked out with CRLF"
    );
    let proposed = proposal(
        &mut session,
        &git,
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitled")]),
    )?;

    approve_in(&repo, &git, &proposed.entry)?;

    let expected = repo.run(&["cat-file", "--filters", &format!("HEAD:{T001}")])?;
    let bytes = read(&repo, T001)?;
    assert_eq!(bytes, expected.as_bytes());
    assert!(bytes.windows(2).any(|w| w == b"\r\n"));
    assert!(String::from_utf8(bytes)?.contains("Synthetic retitled"));
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    session.close(&git)?;
    Ok(())
}

#[test]
fn project_path_with_space_and_accent() -> TestResult {
    let repo = Repo::committed_in("proj é x", "review")?;
    put(repo.top(), ".gitignore", b"/.theos/cache\n")?;
    repo.commit("ignore the cache")?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let proposed = proposal(
        &mut session,
        &git,
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitled")]),
    )?;
    let workspace = Workspace::open(repo.top())?;
    let listed = list(&workspace, &git)?;
    let theos_studio::review::ReviewPayload::Content(entry) = listed.first().ok_or("no entry")?
    else {
        return Err("not a content entry".into());
    };
    assert_eq!(entry.id, proposed.entry);
    assert_eq!(entry.records[0].id.as_deref(), Some("T-001"));
    drop(workspace);

    let approved = approve_in(&repo, &git, &proposed.entry)?;

    assert_eq!(approved.commit.0, head(&repo)?);
    assert!(String::from_utf8(read(&repo, T001)?)?.contains("Synthetic retitled"));
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    session.close(&git)?;
    Ok(())
}

fn branch_exists(repo: &Repo, id: &str) -> Result<bool, Error> {
    Ok(!repo
        .run(&["branch", "--list", &format!("agent/{id}")])?
        .trim()
        .is_empty())
}

// AC: CE-23.4
#[test]
fn last_approval_of_closed_session_removes_branch() -> TestResult {
    // One entry, approved after the session closed: branch and registry file go.
    let (repo, git, session) = retitled()?;
    let id = session.id().to_owned();
    session.close(&git)?;
    approve_in(&repo, &git, "s-0001.1")?;
    assert!(!branch_exists(&repo, &id)?);
    assert!(Registry::at(repo.top()).read(&id).is_err());

    // A rejected second entry keeps both.
    let (repo, git, mut session) = retitled()?;
    let id = session.id().to_owned();
    let second = proposal(
        &mut session,
        &git,
        "Synthetic shrine",
        json!([edit("fates-shrine", SHRINE_LINE, "Synthetic altar line.")]),
    )?;
    let workspace = Workspace::open(repo.top())?;
    reject(&workspace, &git, &second.entry, "synthetic note")?;
    drop(workspace);
    session.close(&git)?;
    approve_in(&repo, &git, "s-0001.1")?;
    assert!(branch_exists(&repo, &id)?);
    assert!(Registry::at(repo.top()).read(&id).is_ok());
    Ok(())
}

/// The text of each `Delete` and each `Insert` run of a body diff.
fn runs(old: &str, new: &str, ops: &[WordOp]) -> Result<(Vec<String>, Vec<String>), Error> {
    let text = |source: &str, span: Span| -> Result<String, Error> {
        Ok(span.get(source).ok_or("span outside the text")?.to_owned())
    };
    let (mut deleted, mut inserted) = (Vec::new(), Vec::new());
    for op in ops {
        match op {
            WordOp::Delete { old: span } => deleted.push(text(old, *span)?),
            WordOp::Insert { new: span } => inserted.push(text(new, *span)?),
            WordOp::Equal { .. } => {}
        }
    }
    Ok((deleted, inserted))
}

#[test]
fn show_has_diff_and_findings() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let proposed = proposal(
        &mut session,
        &git,
        "Synthetic shrine and title",
        json!([
            edit("fates-shrine", SHRINE_LINE, "Synthetic text of the altar."),
            set_title("T-001", "Synthetic retitled"),
        ]),
    )?;
    let before = untouched_state(&repo)?;
    let mut workspace = Workspace::open(repo.top())?;

    let shown = show(&mut workspace, &git, &proposed.entry)?;

    assert_eq!(shown.entry.id, proposed.entry);
    let by_path: BTreeMap<&str, &FileDiff> = shown
        .files
        .iter()
        .map(|(path, diff)| (path.as_str(), diff))
        .collect();
    assert_eq!(by_path.len(), 2, "{:?}", shown.files);
    let Some(FileDiff::Record(RecordDiff::Record { old, new, body, .. })) = by_path.get(SHRINE)
    else {
        return Err(format!("no record diff of the shrine: {:?}", shown.files).into());
    };
    let (deleted, inserted) = runs(old.as_str(), new.as_str(), &body.ops)?;
    assert_eq!(deleted, ["shrine."]);
    assert_eq!(inserted, ["altar."]);
    let Some(FileDiff::Record(RecordDiff::Record {
        old,
        new,
        fields: FieldsDiff::Fields(fields),
        ..
    })) = by_path.get(T001)
    else {
        return Err(format!("no record diff of T-001: {:?}", shown.files).into());
    };
    let Some(FieldDelta::Changed {
        old: before_field,
        new: after_field,
        ..
    }) = fields.iter().find(|f| f.key == "title").map(|f| &f.delta)
    else {
        return Err("no changed title".into());
    };
    assert_eq!(
        before_field.lines.get(old.as_str()),
        Some("title: Synthetic draft truth\n")
    );
    assert_eq!(
        after_field.lines.get(new.as_str()),
        Some("title: Synthetic retitled\n")
    );
    let MergedResult::Findings(check) = &shown.merged else {
        return Err(format!("expected findings, got {:?}", shown.merged).into());
    };
    assert!(holds(&check.findings, T001, "lore/three-clue"), "{check:?}");
    assert!(!check.blocks());
    assert!(before == untouched_state(&repo)?, "show wrote something");
    assert!(
        !repo
            .top()
            .join(".theos/cache")
            .read_dir()?
            .any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().ends_with(".index")))
    );

    // A wait is shown instead of the findings.
    let text =
        String::from_utf8(read(&repo, T001)?)?.replace("Synthetic statement", "Human statement");
    put(repo.top(), T001, text.as_bytes())?;
    let shown = show(&mut workspace, &git, &proposed.entry)?;
    assert!(
        matches!(&shown.merged, MergedResult::Waiting(records) if records == &["T-001"]),
        "{:?}",
        shown.merged
    );
    drop(workspace);
    session.close(&git)?;
    Ok(())
}

const C002: &str = "lore/clues/C-002.md";

/// The paths the commit `commit` adds, as `git show` lists them.
fn added_paths(repo: &Repo, commit: &str) -> Result<Vec<String>, Error> {
    let status = repo.run(&["show", "--name-status", "--no-renames", "--format=", commit])?;
    Ok(status
        .lines()
        .filter_map(|line| line.strip_prefix("A\t"))
        .map(str::to_owned)
        .collect())
}

#[test]
fn approve_delete_and_rename_bring_the_tree_in_line() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let deleted = proposal(
        &mut session,
        &git,
        "Synthetic delete",
        json!([{ "op": "delete", "id": "C-002" }]),
    )?;
    let renamed = proposal(
        &mut session,
        &git,
        "Synthetic rename",
        json!([{ "op": "rename", "id": "fates-shrine", "to": "fates-altar" }]),
    )?;
    human_commit(
        &repo,
        "notes.txt",
        "Synthetic human note.\n",
        "a human note",
    )?;

    approve_in(&repo, &git, &deleted.entry)?;
    approve_in(&repo, &git, &renamed.entry)?;

    assert!(!repo.top().join(C002).exists());
    assert!(!repo.top().join(SHRINE).exists());
    let altar = SHRINE.replace("fates-shrine", "fates-altar");
    assert!(String::from_utf8(read(&repo, &altar)?)?.contains(SHRINE_LINE));
    assert!(String::from_utf8(read(&repo, C001)?)?.contains("fates-altar"));
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    session.close(&git)?;
    Ok(())
}

#[test]
fn approve_case_only_rename_keeps_the_new_name() -> TestResult {
    // P06's rename refuses a change of case alone, so the entry is made by hand in the session's
    // worktree, as a proposal commit would be.
    let repo = project()?;
    let git = git_of(&repo)?;
    let session = open(&repo, &git, &[])?;
    let dir = worktree(&repo, &session);
    git_in(&repo, &dir, &["mv", "README", "Readme"])?;
    git_in(
        &repo,
        &dir,
        &[
            "-c",
            "user.name=Synthetic",
            "-c",
            "user.email=synthetic@example.invalid",
            "commit",
            "-q",
            "-m",
            "Synthetic case rename",
            "--trailer",
            "Session: s-0001",
            "--trailer",
            "Proposal: s-0001.1",
            "--trailer",
            "Significance: low",
        ],
    )?;

    approve_in(&repo, &git, "s-0001.1")?;

    let names: Vec<String> = std::fs::read_dir(repo.top())?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    assert!(names.iter().any(|n| n == "Readme"), "{names:?}");
    assert!(!names.iter().any(|n| n == "README"), "{names:?}");
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    session.close(&git)?;
    Ok(())
}

#[test]
fn delete_of_a_record_the_human_changed_is_a_conflict() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let deleted = proposal(
        &mut session,
        &git,
        "Synthetic delete",
        json!([{ "op": "delete", "id": "C-002" }]),
    )?;
    let human = String::from_utf8(read(&repo, C002)?)?
        .replace("Synthetic clue text 2.", "Synthetic clue text 2, human.");
    human_commit(&repo, C002, &human, "the human's clue")?;
    let before = untouched_state(&repo)?;

    let error = approve_in(&repo, &git, &deleted.entry)
        .err()
        .ok_or("approved")?;

    assert!(
        matches!(&error, ReviewError::Conflict { records } if records == &["C-002"]),
        "{error}"
    );
    assert!(
        before == untouched_state(&repo)?,
        "the approval wrote something"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn slug_create_meeting_a_human_create_is_a_conflict() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let created = proposal(
        &mut session,
        &git,
        "Synthetic well",
        json!([{ "op": "create", "kind": "location", "id": "synthetic-well",
                 "fields": { "title": "Synthetic well", "parent": "f04-synthetic" },
                 "body": "Synthetic text of the agent's well.\n" }]),
    )?;
    let added = added_paths(&repo, &created.commit)?;
    let [path] = added.as_slice() else {
        return Err(format!("expected one added path, got {added:?}").into());
    };
    let human = "---\n# synthetic fixture (P07), not canon\nid: synthetic-well\nkind: location\n\
                 title: Synthetic human well\nparent: f04-synthetic\n---\n\
                 Synthetic text of the human's well.\n";
    human_commit(&repo, path, human, "the human's well")?;
    let before = untouched_state(&repo)?;

    let error = approve_in(&repo, &git, &created.entry)
        .err()
        .ok_or("approved")?;

    assert!(
        matches!(&error, ReviewError::Conflict { records } if records == &["synthetic-well"]),
        "{error}"
    );
    assert!(
        before == untouched_state(&repo)?,
        "the approval wrote something"
    );
    session.close(&git)?;
    Ok(())
}

// AC: CE-23.4
#[test]
fn close_after_every_entry_is_approved_removes_branch() -> TestResult {
    let (repo, git, session) = retitled()?;
    let id = session.id().to_owned();
    approve_in(&repo, &git, "s-0001.1")?;
    assert!(
        branch_exists(&repo, &id)?,
        "an open session keeps its branch"
    );
    session.close(&git)?;
    assert!(!branch_exists(&repo, &id)?);
    assert!(Registry::at(repo.top()).read(&id).is_err());
    Ok(())
}

// AC: CE-23.4
#[test]
fn close_of_a_session_without_entries_removes_it() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let session = open(&repo, &git, &[])?;
    let id = session.id().to_owned();
    session.close(&git)?;
    assert!(!branch_exists(&repo, &id)?);
    assert!(Registry::at(repo.top()).read(&id).is_err());
    Ok(())
}

// AC: CE-23.4
#[test]
fn close_with_a_rejected_entry_keeps_branch() -> TestResult {
    let (repo, git, session) = retitled()?;
    let id = session.id().to_owned();
    let workspace = Workspace::open(repo.top())?;
    reject(&workspace, &git, "s-0001.1", "synthetic note")?;
    drop(workspace);
    session.close(&git)?;
    assert!(branch_exists(&repo, &id)?);
    assert!(Registry::at(repo.top()).read(&id).is_ok());
    Ok(())
}

#[test]
fn project_in_a_subfolder_opens_proposes_and_approves() -> TestResult {
    let repo = Repo::committed_from("review", "content")?;
    put(repo.top(), ".gitignore", b"/content/.theos/cache\n")?;
    repo.commit("ignore the cache")?;
    let git = git_of(&repo)?;
    let root = repo.top().join("content");
    let mut session = Session::open(&root, &git, "synthetic-client 1.0", "", &[])?;
    let proposed = proposal(
        &mut session,
        &git,
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic retitled")]),
    )?;
    let files = repo.run(&["show", "--name-only", "--format=", &proposed.commit])?;
    assert_eq!(files.trim(), format!("content/{T001}"));

    let mut workspace = Workspace::open(&root)?;
    approve(&mut workspace, &git, &proposed.entry)?;
    drop(workspace);

    let text = std::fs::read_to_string(root.join(T001))?;
    assert!(text.contains("Synthetic retitled"), "{text}");
    assert_eq!(repo.run(&["status", "--porcelain"])?, "");
    session.close(&git)?;
    Ok(())
}
