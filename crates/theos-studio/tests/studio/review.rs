//! Review entries, their state and rejection (P07 §5.8, §5.10, §5.11) in real repositories made
//! from the synthetic `review` fixture.

use serde_json::json;
use theos_studio::Workspace;
use theos_studio::review::{ContentEntry, EntryState, ReviewError, ReviewPayload, Significance};
use theos_studio::review::{find, list, reject};
use theos_studio::session::Registry;
use theos_studio::views::review::ReviewListView;
use theos_studio::views::session::session_list;

use crate::common::{Error, TestResult};
use crate::propose::{git_of, human_commit, open, project, request, set_title, tip};
use crate::repo::Repo;

const T001: &str = "lore/truths/T-001.md";
const SHRINE: &str = "world/synthetic-band/f04-synthetic/fates-shrine.md";

fn contents(payloads: Vec<ReviewPayload>) -> Vec<ContentEntry> {
    payloads
        .into_iter()
        .filter_map(|payload| match payload {
            ReviewPayload::Content(entry) => Some(entry),
            _ => None,
        })
        .collect()
}

fn entries(repo: &Repo) -> Result<Vec<ContentEntry>, Error> {
    let git = git_of(repo)?;
    let workspace = Workspace::open(repo.top())?;
    Ok(contents(list(&workspace, &git)?))
}

#[test]
fn lists_entries_with_records_and_state() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    let second = request(
        "Synthetic shrine",
        json!([{ "op": "edit", "id": "fates-shrine",
                 "edits": [{ "old": "Synthetic text of the shrine.", "new": "Synthetic edited." }] }]),
    )?;
    let one = theos_studio::propose::propose(&mut session, &git, "codex_propose", &first)?;
    let two = theos_studio::propose::propose(&mut session, &git, "codex_propose", &second)?;

    let listed = entries(&repo)?;

    assert_eq!(listed.len(), 2, "{listed:?}");
    assert_eq!(listed[0].id, "s-0001.2");
    assert_eq!(listed[0].commit, two.commit);
    assert_eq!(listed[0].summary, "Synthetic shrine");
    assert_eq!(listed[0].session, "s-0001");
    assert_eq!(listed[0].state, EntryState::Pending);
    assert_eq!(listed[0].records.len(), 1);
    assert_eq!(listed[0].records[0].id.as_deref(), Some("fates-shrine"));
    assert_eq!(listed[0].records[0].path, SHRINE);
    assert_eq!(listed[0].records[0].change, "modified");
    assert_eq!(listed[1].id, "s-0001.1");
    assert_eq!(listed[1].commit, one.commit);
    assert_eq!(listed[1].records[0].id.as_deref(), Some("T-001"));
    assert_eq!(listed[1].significance, Significance::Low);
    session.close(&git)?;

    // Closed sessions are listed too.
    assert_eq!(entries(&repo)?.len(), 2);
    Ok(())
}

#[test]
fn approved_state_is_read_from_the_human_branch() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    theos_studio::propose::propose(&mut session, &git, "codex_propose", &first)?;
    // Approval is Task 13's; its commit is made by hand here.
    repo.run(&[
        "-c",
        "user.name=Synthetic",
        "-c",
        "user.email=synthetic@example.invalid",
        "commit",
        "-q",
        "--allow-empty",
        "--no-verify",
        "-m",
        "Synthetic approval",
        "-m",
        "Proposal: s-0001.1\nApproved-by: Synthetic",
    ])?;

    let listed = entries(&repo)?;

    assert_eq!(listed[0].state, EntryState::Approved);
    session.close(&git)?;
    Ok(())
}

// AC: CE-24.4
#[test]
fn reject_marks_and_keeps_branch() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    let proposed = theos_studio::propose::propose(&mut session, &git, "codex_propose", &first)?;
    let before = tip(&repo, &session)?;
    let workspace = Workspace::open(repo.top())?;

    reject(&workspace, &git, &proposed.entry, "contradicts T-001")?;

    assert_eq!(tip(&repo, &session)?, before);
    let entry = find(&workspace, &git, &proposed.entry)?;
    let EntryState::Rejected { note, by, at } = &entry.state else {
        return Err(format!("expected Rejected, got {:?}", entry.state).into());
    };
    assert_eq!(note, "contradicts T-001");
    assert_eq!(by, "Synthetic");
    assert!(at.ends_with('Z'), "{at}");
    let file = Registry::at(repo.top()).read(session.id())?;
    let stored = file.rejected.get(&proposed.entry).ok_or("not stored")?;
    assert!(!stored.reverted);
    assert_eq!(entries(&repo)?[0].state, entry.state);
    session.close(&git)?;
    Ok(())
}

#[test]
fn reject_twice_is_not_pending() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    let proposed = theos_studio::propose::propose(&mut session, &git, "codex_propose", &first)?;
    let workspace = Workspace::open(repo.top())?;
    reject(&workspace, &git, &proposed.entry, "first")?;

    let error = reject(&workspace, &git, &proposed.entry, "second")
        .err()
        .ok_or("rejected twice")?;

    assert!(
        matches!(&error, ReviewError::NotPending { entry, state }
            if *entry == proposed.entry && state == "rejected"),
        "{error}"
    );
    let unknown = reject(&workspace, &git, "s-0001.9", "x")
        .err()
        .ok_or("unknown")?;
    assert!(
        matches!(unknown, ReviewError::UnknownEntry { .. }),
        "{unknown}"
    );
    session.close(&git)?;
    Ok(())
}

/// A proposal edits the draft truth `T-001`; the human then replaces `from` with `to` in it and
/// commits. The entry's significance is read against that branch.
fn significance_after(from: &str, to: &str) -> Result<Significance, Error> {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    theos_studio::propose::propose(&mut session, &git, "codex_propose", &first)?;
    assert_eq!(entries(&repo)?[0].significance, Significance::Low);
    let text = std::fs::read_to_string(repo.top().join(T001))?.replace(from, to);
    human_commit(&repo, T001, &text, "the human changes the truth")?;
    let level = entries(&repo)?[0].significance;
    session.close(&git)?;
    Ok(level)
}

// AC: CE-24.2
#[test]
fn significance_follows_branch() -> TestResult {
    assert_eq!(
        significance_after("status: draft", "status: canon")?,
        Significance::High
    );
    assert_eq!(
        significance_after("target: hinted", "target: never")?,
        Significance::High
    );
    Ok(())
}

#[test]
fn views_carry_every_key() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    let proposed = theos_studio::propose::propose(&mut session, &git, "codex_propose", &first)?;
    let workspace = Workspace::open(repo.top())?;
    reject(&workspace, &git, &proposed.entry, "contradicts T-001")?;
    let payloads = list(&workspace, &git)?;

    let marks = theos_studio::Marks::load(workspace.index())?;
    let review = serde_json::to_value(ReviewListView::new(&payloads, &marks))?;
    let sessions = serde_json::to_value(session_list(repo.top(), &payloads)?)?;

    let entry = &review["entries"][0];
    assert_eq!(entry["id"], "s-0001.1");
    assert_eq!(entry["state"], "rejected");
    assert_eq!(entry["note"], "contradicts T-001");
    assert_eq!(entry["significance"], "low");
    assert_eq!(entry["records"][0]["id"], "T-001");
    assert_eq!(entry["records"][0]["change"], "modified");
    assert_eq!(entry["records"][0]["path"], T001);
    assert_eq!(entry["records"][0]["never"], false);
    let one = &sessions["sessions"][0];
    assert_eq!(one["id"], "s-0001");
    assert_eq!(one["alive"], true);
    assert_eq!(one["rejected"], 1);
    assert_eq!(one["pending"], 0);
    assert!(one["closed_at"].is_null());
    session.close(&git)?;
    Ok(())
}

#[test]
fn proposal_trailer_without_approved_by_stays_pending() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    theos_studio::propose::propose(&mut session, &git, "codex_propose", &first)?;
    repo.run(&[
        "-c",
        "user.name=Synthetic",
        "-c",
        "user.email=synthetic@example.invalid",
        "commit",
        "-q",
        "--allow-empty",
        "--no-verify",
        "-m",
        "Synthetic mention",
        "-m",
        "Proposal: s-0001.1",
    ])?;

    assert_eq!(entries(&repo)?[0].state, EntryState::Pending);
    session.close(&git)?;
    Ok(())
}

#[test]
fn a_session_without_its_branch_is_skipped() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut gone = open(&repo, &git, &[])?;
    let mut kept = open(&repo, &git, &[])?;
    let first = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic one")]),
    )?;
    theos_studio::propose::propose(&mut gone, &git, "codex_propose", &first)?;
    let second = request(
        "Synthetic other",
        json!([set_title("T-001", "Synthetic two")]),
    )?;
    theos_studio::propose::propose(&mut kept, &git, "codex_propose", &second)?;
    let gone_id = gone.id().to_owned();
    gone.close(&git)?;
    repo.run(&["branch", "-D", &format!("agent/{gone_id}")])?;

    let listed = entries(&repo)?;

    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].session, kept.id());
    kept.close(&git)?;
    Ok(())
}

#[test]
fn approval_of_another_session_is_no_entry_after_a_fast_forward() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut first = open(&repo, &git, &[])?;
    let mut second = open(&repo, &git, &[])?;
    let retitle = request(
        "Synthetic retitle",
        json!([set_title("T-001", "Synthetic second")]),
    )?;
    let proposed = theos_studio::propose::propose(&mut second, &git, "codex_propose", &retitle)?;
    let mut workspace = Workspace::open(repo.top())?;
    theos_studio::review::approve(&mut workspace, &git, &proposed.entry)?;
    drop(workspace);
    // The first session's first proposal catches up by a fast-forward onto the approval.
    let shrine = request(
        "Synthetic shrine",
        json!([crate::propose::edit(
            "fates-shrine",
            "Synthetic text of the shrine.",
            "Synthetic shrine line."
        )]),
    )?;
    theos_studio::propose::propose(&mut first, &git, "codex_propose", &shrine)?;

    let listed = entries(&repo)?;

    let ids: Vec<(&str, &str)> = listed
        .iter()
        .map(|entry| (entry.session.as_str(), entry.id.as_str()))
        .collect();
    assert_eq!(ids, [("s-0002", "s-0002.1"), ("s-0001", "s-0001.1")]);
    first.close(&git)?;
    second.close(&git)?;
    Ok(())
}
