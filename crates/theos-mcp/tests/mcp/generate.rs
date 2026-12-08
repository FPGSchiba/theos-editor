//! `gen_catalogue` and `gen_runs` over stdio (CE-30.1, CE-30.2). The fake generator is the fake
//! process generator, registered in the project's settings: the server is a separate process.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use theos_studio::generate::Registry;
use theos_studio::generate::request::{RunRequest, prepare};
use theos_studio::generate::run::{
    Owner, OwnerFile, RunFile, RunFolder, SeedFile, SeedState, runs_folder, start,
};

use crate::common::{Error, TestResult, assert_error, client, fixture_copy, studio, text};

/// A copy of the fixture project whose settings register the fake process generator `proc`.
fn project_with_fake() -> Result<(tempfile::TempDir, PathBuf), Error> {
    let (dir, project) = fixture_copy()?;
    let settings = project.join(".theos").join("settings.toml");
    let mut text = std::fs::read_to_string(&settings)?;
    let command = theos_gen_protocol::fake_generator_path();
    text.push_str(
        "
[generators.proc]
adapter = \"process\"
command = ['",
    );
    text.push_str(&command.display().to_string());
    text.push_str(
        "', 'ok']
produces = [\"map\"]
",
    );

    std::fs::write(&settings, text)?;
    Ok((dir, project))
}

/// Writes a `run.json` for a run nobody owns, with the seeds in `states`.
fn hand_written(project: &Path, states: &[SeedState]) -> Result<String, Error> {
    let id = "r-20261204-101500-3fa2";
    let dir = runs_folder(project).join(id);
    std::fs::create_dir_all(&dir)?;
    let seeds = states
        .iter()
        .zip(1_u64..)
        .map(|(state, seed)| SeedFile {
            state: *state,
            ..SeedFile::queued(seed)
        })
        .collect();
    let run = RunFile {
        id: id.to_owned(),
        generator: "proc".into(),
        recipe: "plain".into(),
        parent: None,
        from: None,
        inputs: Map::new(),
        notes: Vec::new(),
        owner: OwnerFile {
            by: Owner::Human,
            started: "2026-12-04T10:15:00Z".into(),
        },
        seeds,
    };
    std::fs::write(dir.join("run.json"), serde_json::to_string_pretty(&run)?)?;
    Ok(id.to_owned())
}

// AC: CE-30.1
#[tokio::test]
async fn tools_list_has_the_generator_tools() -> TestResult {
    let (_dir, project) = project_with_fake()?;
    let client = client(&project, &[]).await?;
    let tools = client.list_all_tools().await?;
    // The four propose tools arrive with their own task; here the two read tools.
    for name in ["gen_catalogue", "gen_runs"] {
        let tool = tools
            .iter()
            .find(|tool| tool.name == name)
            .ok_or_else(|| format!("{name} not listed"))?;
        let description = tool.description.as_deref().unwrap_or_default();
        assert!(
            description.ends_with(
                "This tool only reads; changes go through the propose tools, which land in review."
            ),
            "{name}: {description}"
        );
        assert_eq!(
            tool.annotations.as_ref().and_then(|a| a.read_only_hint),
            Some(true)
        );
    }
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.1
#[tokio::test]
async fn gen_catalogue_lists_the_fake() -> TestResult {
    let (_dir, project) = project_with_fake()?;
    let client = client(&project, &[]).await?;
    let got = client.structured("gen_catalogue", json!({})).await?;
    let generators = got["generators"].as_array().ok_or("no generators")?;
    let proc = generators
        .iter()
        .find(|g| g["id"] == "proc")
        .ok_or("proc is not listed")?;
    assert_eq!(proc["adapter"], "process");
    assert_eq!(proc["produces"], json!(["map"]));
    assert_eq!(proc["error"], Value::Null);
    let recipes = proc["describe"]["recipes"].as_array().ok_or("no recipes")?;
    assert!(recipes.iter().any(|r| r["id"] == "plain"), "{recipes:?}");
    assert!(recipes.iter().any(|r| r["id"] == "knobs"), "{recipes:?}");
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.2
#[tokio::test]
async fn gen_runs_waits_until_the_run_ends() -> TestResult {
    let (_dir, project) = project_with_fake()?;
    let workspace = studio(&project)?;
    let registry = Registry::for_workspace(&workspace)?;
    let prepared = prepare(
        &registry,
        &workspace,
        None,
        &RunRequest {
            generator: "proc".into(),
            recipe: "plain".into(),
            seeds: vec![1, 2, 3],
            inputs: Map::new(),
            parent: None,
            from: None,
        },
    )?;
    let handle = start(
        &registry,
        prepared,
        Owner::Human,
        RunFolder::Cache {
            project_root: workspace.project().root().to_path_buf(),
        },
    )?;
    let id = handle.id().to_owned();
    let client = client(&project, &[]).await?;

    let got = client
        .structured("gen_runs", json!({ "run": id, "wait_s": 30 }))
        .await?;
    let seeds = got["run"]["seeds"].as_array().ok_or("no seeds")?;
    assert_eq!(seeds.len(), 3);
    for seed in seeds {
        assert_eq!(seed["state"], "done", "{got}");
        for path in seed["outputs"].as_object().ok_or("no outputs")?.values() {
            let path = path.as_str().ok_or("output is not text")?;
            assert!(Path::new(path).is_absolute(), "{path}");
        }
    }
    assert_eq!(got["run"]["finished"], true);
    let listed = client.structured("gen_runs", json!({})).await?;
    assert_eq!(listed["runs"][0]["id"], id.as_str());
    assert_eq!(listed["run"], Value::Null);
    let _ = handle.wait();
    client.cancel().await?;
    Ok(())
}

/// A run that nobody owns, with `states`, returns at once although `wait_s` is 60.
async fn returns_at_once(states: &[SeedState], expected: &str) -> TestResult {
    let (_dir, project) = project_with_fake()?;
    let id = hand_written(&project, states)?;
    let client = client(&project, &[]).await?;
    let started = Instant::now();
    let got = client
        .structured("gen_runs", json!({ "run": id, "wait_s": 60 }))
        .await?;
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    for seed in got["run"]["seeds"].as_array().ok_or("no seeds")? {
        assert_eq!(seed["state"], expected, "{got}");
    }
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.2
#[tokio::test]
async fn gen_runs_returns_at_once_for_a_cancelled_run() -> TestResult {
    returns_at_once(&[SeedState::Cancelled, SeedState::Cancelled], "cancelled").await
}

// AC: CE-30.2
#[tokio::test]
async fn gen_runs_returns_at_once_for_an_abandoned_run() -> TestResult {
    returns_at_once(&[SeedState::Running, SeedState::Queued], "abandoned").await
}

#[tokio::test]
async fn gen_runs_refuses_a_wait_out_of_range_and_an_unknown_run() -> TestResult {
    let (_dir, project) = project_with_fake()?;
    let client = client(&project, &[]).await?;
    let result = client.call("gen_runs", json!({ "wait_s": 61 })).await?;
    assert_error(&result, "invalid: wait_s")?;
    assert!(text(&result)?.starts_with("invalid: wait_s"));
    let result = client
        .call("gen_runs", json!({ "run": "r-20261204-101500-0000" }))
        .await?;
    assert_error(&result, "no run")?;
    client.cancel().await?;
    Ok(())
}
