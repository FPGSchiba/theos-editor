//! `review_list` over stdio (CE-26.1): the review queue with the human workspace's marks.

use serde_json::json;
use theos_content::Index;
use theos_studio::review;
use theos_studio::views::review::ReviewListView;
use theos_studio::{Marks, Workspace};

use crate::common::{Repo, TestResult, assert_error, json as to_json, text};
use crate::propose::three_steps;

// AC: CE-26.1
#[tokio::test]
async fn review_list_equals_the_studio_view() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    client.structured("codex_propose", three_steps()).await?;

    let got = client.structured("review_list", json!({})).await?;

    let mut workspace = Workspace::open(&repo.project)?;
    workspace.write(Index::sync)?;
    let payloads = review::list(&workspace, &repo.studio_git()?)?;
    let marks = Marks::load(workspace.index())?;
    assert_eq!(got, to_json(&ReviewListView::new(&payloads, &marks))?);
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn review_list_filters() -> TestResult {
    let repo = Repo::review()?;
    let client = repo.client().await?;
    let before = client
        .structured("review_list", json!({ "session": "self" }))
        .await?;
    assert_eq!(before["entries"], json!([]));
    client.structured("codex_propose", three_steps()).await?;

    let own = client
        .structured("review_list", json!({ "session": "self" }))
        .await?;
    assert_eq!(own["entries"].as_array().map(Vec::len), Some(1));
    let named = client
        .structured("review_list", json!({ "session": "s-0001" }))
        .await?;
    assert_eq!(named, own);
    let other = client
        .structured("review_list", json!({ "session": "s-0042" }))
        .await?;
    assert_eq!(other["entries"], json!([]));
    let pending = client
        .structured("review_list", json!({ "state": "pending" }))
        .await?;
    assert_eq!(pending, own);
    let approved = client
        .structured("review_list", json!({ "state": "approved" }))
        .await?;
    assert_eq!(approved["entries"], json!([]));
    let bad = client
        .call("review_list", json!({ "state": "bogus" }))
        .await?;
    assert_error(&bad, "invalid")?;
    assert!(text(&bad)?.starts_with("invalid"), "{}", text(&bad)?);
    client.cancel().await?;
    Ok(())
}
