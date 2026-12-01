//! How a `create` or `set` step that cannot run is refused on the agent route (P07 §5.5).

use serde_json::json;
use theos_studio::CommandError;
use theos_studio::propose::{ProposeError, propose};

use crate::common::TestResult;
use crate::propose::{git_of, open, project, request};

#[test]
fn create_of_an_unknown_kind_is_a_step_error() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let steps = request(
        "Synthetic",
        json!([{ "op": "create", "kind": "no-such-kind", "fields": {}, "body": "x\n" }]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::Command { step: 0, .. }),
        "{error}"
    );
    assert!(error.to_string().contains("no-such-kind"), "{error}");
    session.close(&git)?;
    Ok(())
}

#[test]
fn create_of_a_slug_kind_needs_an_id() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let steps = request(
        "Synthetic",
        json!([{ "op": "create", "kind": "person", "fields": {}, "body": "x\n" }]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(
            &error,
            ProposeError::Command {
                source: CommandError::Create(_),
                ..
            }
        ),
        "{error:?}"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn create_with_a_nested_field_value_is_refused() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let steps = request(
        "Synthetic",
        json!([{ "op": "create", "kind": "truth",
                 "fields": { "target": [["nested"]] }, "body": "x\n" }]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::Command { step: 0, .. }),
        "{error:?}"
    );
    assert!(error.to_string().contains("target"), "{error}");
    session.close(&git)?;
    Ok(())
}

#[test]
fn set_with_a_nested_field_value_is_refused() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let steps = request(
        "Synthetic",
        json!([{ "op": "set", "id": "T-001", "fields": { "title": [["nested"]] } }]),
    )?;

    let error = propose(&mut session, &git, "codex_propose", &steps)
        .err()
        .ok_or("committed")?;

    assert!(
        matches!(&error, ProposeError::Command { step: 0, .. }),
        "{error:?}"
    );
    session.close(&git)?;
    Ok(())
}

#[test]
fn write_and_delete_of_an_unknown_record_are_refused() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    for step in [
        json!({ "op": "write", "id": "T-404", "text": "x" }),
        json!({ "op": "delete", "id": "T-404" }),
        json!({ "op": "rename", "id": "T-404", "to": "T-405" }),
        json!({ "op": "edit", "id": "T-404", "edits": [{ "old": "a", "new": "b" }] }),
    ] {
        let steps = request("Synthetic", json!([step]))?;
        let error = propose(&mut session, &git, "codex_propose", &steps)
            .err()
            .ok_or("committed")?;
        assert!(
            matches!(&error, ProposeError::UnknownRecord { id } if id == "T-404"),
            "{error:?}"
        );
    }
    session.close(&git)?;
    Ok(())
}

#[test]
fn a_proposal_needing_more_numbers_than_a_block_reserves_another_block() -> TestResult {
    let repo = project()?;
    let git = git_of(&repo)?;
    let mut session = open(&repo, &git, &[])?;
    let creates: Vec<serde_json::Value> = (0..101)
        .map(|n| {
            json!({ "op": "create", "kind": "truth",
                    "fields": { "title": format!("Synthetic truth {n}"), "target": "hinted" },
                    "body": "Synthetic statement.\n" })
        })
        .collect();
    let steps = request("Synthetic many truths", json!(creates))?;

    propose(&mut session, &git, "codex_propose", &steps)?;

    let blocks = theos_studio::session::Registry::at(repo.top())
        .read(session.id())?
        .ids
        .get("T")
        .map_or(0, Vec::len);
    assert_eq!(blocks, 2);
    session.close(&git)?;
    Ok(())
}
