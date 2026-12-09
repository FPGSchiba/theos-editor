//! The generator tools over stdio (CE-30.1, CE-30.2, CE-30.3): `gen_catalogue`, `gen_runs` and
//! the propose tools `gen_run`, `gen_pick`, `note_add`, `note_resolve`. The fake generator is the
//! fake process generator, registered in the project's settings: the server is a separate process.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use theos_studio::generate::Registry;
use theos_studio::generate::notes::{Resolution, add_note_text, resolve_note_text};
use theos_studio::generate::request::{RunRequest, prepare};
use theos_studio::generate::run::{
    Owner, OwnerFile, RunFile, RunFolder, SeedFile, SeedState, runs_folder, start,
};

use crate::common::{
    Client, Error, Repo, TestResult, assert_error, client, client_with_env, copy_dir, fixture_copy,
    studio, text,
};

/// The four propose tools of the generator layer.
const PROPOSE_TOOLS: [&str; 4] = ["gen_run", "gen_pick", "note_add", "note_resolve"];

/// A copy of the fixture project whose settings register the fake process generator `proc`.
fn project_with_fake() -> Result<(tempfile::TempDir, PathBuf), Error> {
    let (dir, project) = fixture_copy()?;
    register_fake(&project)?;
    Ok((dir, project))
}

/// Appends the fake process generator `proc` (mode `ok`) to the project's settings.
fn register_fake(project: &Path) -> TestResult {
    register_fake_mode(project, "ok")
}

/// Appends the fake process generator `proc` in `mode` to the project's settings.
fn register_fake_mode(project: &Path, mode: &str) -> TestResult {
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
    text.push_str("', '");
    text.push_str(mode);
    text.push_str(
        "']
produces = [\"map\"]
",
    );
    std::fs::write(&settings, text)?;
    Ok(())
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
    for name in PROPOSE_TOOLS {
        let tool = tools
            .iter()
            .find(|tool| tool.name == name)
            .ok_or_else(|| format!("{name} not listed"))?;
        assert_ne!(
            tool.annotations.as_ref().and_then(|a| a.read_only_hint),
            Some(true),
            "{name}"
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
    // The first call opens the workspace and builds the index; the timed call comes after it.
    client.structured("gen_runs", json!({})).await?;
    let started = Instant::now();
    let got = client
        .structured("gen_runs", json!({ "run": id, "wait_s": 60 }))
        .await?;
    // Far below `wait_s`: the call did not wait for the run.
    assert!(
        started.elapsed() < Duration::from_secs(5),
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

/// The map of the `generate` fixture, its record and its first version.
const PARENT: &str = "f01-test-terrain";
const PARENT_PATH: &str = "maps/f01-test-terrain.md";
const V1: &str = "f01-test-terrain-v1";

/// A git repository of the `generate` fixture whose settings register the fake process generator
/// `proc`, with a binaries folder outside the project and a user settings folder that names it.
struct GenRepo {
    repo: Repo,
    config: PathBuf,
}

impl GenRepo {
    fn new() -> Result<GenRepo, Error> {
        GenRepo::with_mode("ok")
    }

    /// A repository whose fake process generator `proc` runs in `mode`.
    fn with_mode(mode: &str) -> Result<GenRepo, Error> {
        let repo = Repo::of("generate")?;
        register_fake_mode(&repo.project, mode)?;
        repo.git(&["commit", "-q", "-a", "-m", "register the fake"])?;
        let binaries = repo.dir().join("binaries folder");
        copy_dir(&repo.project.join("binaries"), &binaries)?;
        let config = repo.dir().join("config");
        std::fs::create_dir_all(&config)?;
        std::fs::write(
            config.join("settings.toml"),
            format!("binaries_root = '{}'\n", binaries.display()),
        )?;
        Ok(GenRepo { repo, config })
    }

    fn project(&self) -> &Path {
        &self.repo.project
    }

    /// A client whose server has the git isolation and the user settings folder.
    async fn client(&self) -> Result<Client, Error> {
        let mut env = self.repo.env();
        env.push(("THEOS_CONFIG_DIR", self.config.display().to_string()));
        client_with_env(self.project(), &[], &env).await
    }

    /// The git the studio decides review entries with: the isolation and the fixed identity.
    fn git(&self) -> Result<theos_vcs::Git, Error> {
        let env = self.repo.env();
        let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        Ok(theos_vcs::Git::find()?.with_env(&pairs))
    }

    /// The session worktree's copy of the project file `path`.
    fn in_worktree(&self, path: &str) -> PathBuf {
        self.project()
            .join(".theos/cache/worktrees/s-0001")
            .join(path)
    }
}

/// Starts `seeds` of the fake for the parent; the run id.
async fn gen_run(client: &Client, seeds: &[u64]) -> Result<String, Error> {
    let got = client
        .structured(
            "gen_run",
            json!({ "generator": "proc", "recipe": "plain", "seeds": seeds, "inputs": {},
                    "parent": PARENT }),
        )
        .await?;
    let run = got["run"].as_str().ok_or("no run id")?.to_owned();
    assert!(run.starts_with("r-"), "{got}");
    let queued: Vec<Value> = seeds
        .iter()
        .map(|&seed| json!({ "seed": seed, "state": "queued" }))
        .collect();
    assert_eq!(got["seeds"], Value::Array(queued));
    Ok(run)
}

/// `gen_runs` of `run`, waiting until it has ended (`calls` calls of up to 60 s each).
async fn ended(client: &Client, run: &str, calls: u32) -> Result<Value, Error> {
    for _ in 0..calls {
        let got = client
            .structured("gen_runs", json!({ "run": run, "wait_s": 60 }))
            .await?;
        if got["run"]["finished"] == true {
            return Ok(got["run"].clone());
        }
    }
    Err(format!("run {run} did not end").into())
}

/// Runs seed 1 of the fake and picks it, addressing `n1`; the pick's entry and the run id.
async fn pick_one(client: &Client) -> Result<(String, String), Error> {
    let run = gen_run(client, &[1]).await?;
    let got = ended(client, &run, 1).await?;
    assert_eq!(got["seeds"][0]["state"], "done", "{got}");
    let picked = client
        .structured(
            "gen_pick",
            json!({ "run": run, "seed": 1, "addresses": ["n1"],
                    "summary": "Synthetic pick of seed 1" }),
        )
        .await?;
    let entry = picked["entry"].as_str().ok_or("no entry")?.to_owned();
    Ok((entry, run))
}

// AC: CE-30.1
#[tokio::test]
async fn the_four_tools_are_propose_tools() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    let run = gen_run(&client, &[1]).await?;

    // The first call opened the session, which owns the run.
    let file = theos_studio::session::Registry::at(repo.project()).read("s-0001")?;
    assert!(file.closed_at.is_none());
    let got = ended(&client, &run, 1).await?;
    assert_eq!(got["owner"], "s-0001", "{got}");

    // Paused, every one of the four is refused as a proposal is.
    theos_studio::session::pause(repo.project(), "s-0001", true)?;
    let calls = [
        (
            "gen_run",
            json!({ "generator": "proc", "recipe": "plain", "seeds": [2], "parent": PARENT }),
        ),
        (
            "gen_pick",
            json!({ "run": run, "seed": 1, "summary": "Synthetic pick" }),
        ),
        (
            "note_add",
            json!({ "record": PARENT, "text": "Synthetic note.", "summary": "Synthetic note" }),
        ),
        (
            "note_resolve",
            json!({ "record": PARENT, "note": "n4", "dropped": true,
                    "summary": "Synthetic drop" }),
        ),
    ];
    for (name, arguments) in calls {
        let result = client.call(name, arguments).await?;
        assert_error(&result, "paused")?;
        assert!(
            text(&result)?.starts_with("paused"),
            "{name}: {}",
            text(&result)?
        );
    }
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.2
#[tokio::test]
async fn claude_runs_four_seeds_and_reads_them() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    let run = gen_run(&client, &[1, 2, 3, 4]).await?;

    let got = client
        .structured("gen_runs", json!({ "run": run, "wait_s": 30 }))
        .await?;
    let seeds = got["run"]["seeds"].as_array().ok_or("no seeds")?;
    assert_eq!(seeds.len(), 4, "{got}");
    for (seed, number) in seeds.iter().zip(1_u64..) {
        assert_eq!(seed["seed"], number, "{got}");
        assert_eq!(seed["state"], "done", "{got}");
        assert_eq!(seed["results"]["seed_echo"], number, "{got}");
        let outputs = seed["outputs"].as_object().ok_or("no outputs")?;
        assert!(!outputs.is_empty(), "{got}");
        for path in outputs.values() {
            let path = Path::new(path.as_str().ok_or("output is not text")?);
            assert!(path.is_absolute() && path.is_file(), "{}", path.display());
        }
    }
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.2
#[tokio::test]
async fn slow_claude_runs_four_seeds_of_a_map_recipe() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    let got = client
        .structured(
            "gen_run",
            json!({ "generator": "maps", "recipe": "hearth-192", "seeds": [1, 2, 3, 4],
                    "inputs": {}, "parent": PARENT }),
        )
        .await?;
    let run = got["run"].as_str().ok_or("no run id")?.to_owned();

    let got = ended(&client, &run, 20).await?;
    let seeds = got["seeds"].as_array().ok_or("no seeds")?;
    assert_eq!(seeds.len(), 4, "{got}");
    for seed in seeds {
        assert_eq!(seed["state"], "done", "{got}");
        assert!(seed["results"]["pass"].is_boolean(), "{seed}");
        // theos-maps reports the relief as `elevation_m_relief` (the plan's `relief_m`).
        assert!(seed["results"]["elevation_m_relief"].is_number(), "{seed}");
        for path in seed["outputs"].as_object().ok_or("no outputs")?.values() {
            let path = Path::new(path.as_str().ok_or("output is not text")?);
            assert!(path.is_absolute() && path.is_file(), "{}", path.display());
        }
    }
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.3
#[tokio::test]
async fn a_pick_is_a_review_entry() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    let (entry, run) = pick_one(&client).await?;
    assert_eq!(entry, "s-0001.1");

    let listed = client.structured("review_list", json!({})).await?;
    let entries = listed["entries"].as_array().ok_or("no entries")?;
    assert_eq!(entries.len(), 1, "{listed}");
    assert_eq!(entries[0]["id"], entry.as_str());
    assert_eq!(entries[0]["state"], "pending");
    let records: Vec<&str> = entries[0]["records"]
        .as_array()
        .ok_or("no records")?
        .iter()
        .filter_map(|r| r["id"].as_str())
        .collect();
    assert_eq!(records, ["f01-test-terrain-v2"], "{listed}");

    let kept = runs_folder(repo.project())
        .join(&run)
        .join("s1")
        .join("kept.json");
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(kept)?)?;
    assert_eq!(
        kept,
        json!([{ "version": "f01-test-terrain-v2", "by": "s-0001", "entry": entry }])
    );
    client.cancel().await?;

    let mut workspace = studio(repo.project())?;
    theos_studio::review::approve(&mut workspace, &repo.git()?, &entry)?;
    let landed = repo
        .project()
        .join("maps/f01-test-terrain/f01-test-terrain-v2.md");
    let text = std::fs::read_to_string(landed)?;
    for needle in ["map: f01-test-terrain", "seed: 1", "n1", "@sha256:"] {
        assert!(text.contains(needle), "{needle} not in {text}");
    }
    Ok(())
}

// AC: CE-30.3
#[tokio::test]
async fn note_add_and_note_resolve_are_review_entries() -> TestResult {
    let repo = GenRepo::new()?;
    let original = std::fs::read_to_string(repo.project().join(PARENT_PATH))?;
    let client = repo.client().await?;

    let added = client
        .structured(
            "note_add",
            json!({ "record": PARENT, "text": "Synthetic: lower the pass.", "about": V1,
                    "summary": "Synthetic note" }),
        )
        .await?;
    assert_eq!(added["entry"], "s-0001.1");
    let (expected, id) = add_note_text(&original, "Synthetic: lower the pass.", Some(V1))?;
    assert_eq!(id, "n5");
    assert_eq!(
        std::fs::read_to_string(repo.in_worktree(PARENT_PATH))?,
        expected
    );

    let resolved = client
        .structured(
            "note_resolve",
            json!({ "record": PARENT, "note": "n4", "resolved_by": V1,
                    "summary": "Synthetic resolve" }),
        )
        .await?;
    assert_eq!(resolved["entry"], "s-0001.2");
    let expected = resolve_note_text(&expected, "n4", &Resolution::ResolvedBy(V1.into()))?;
    assert_eq!(
        std::fs::read_to_string(repo.in_worktree(PARENT_PATH))?,
        expected
    );

    let listed = client.structured("review_list", json!({})).await?;
    assert_eq!(
        listed["entries"].as_array().map(Vec::len),
        Some(2),
        "{listed}"
    );

    for arguments in [
        json!({ "record": PARENT, "note": "n1", "summary": "Synthetic neither" }),
        json!({ "record": PARENT, "note": "n1", "resolved_by": V1, "dropped": true,
                "summary": "Synthetic both" }),
    ] {
        let result = client.call("note_resolve", arguments).await?;
        assert_error(&result, "invalid")?;
        assert!(text(&result)?.starts_with("invalid"), "{}", text(&result)?);
    }
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.3
/// `note_add` refuses a record that is neither a concept nor a map (data model §9.3).
#[tokio::test]
async fn note_add_refuses_a_record_that_is_no_map_or_concept() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    let result = client
        .call(
            "note_add",
            json!({ "record": "f01-test-floor", "text": "Synthetic: wetter.",
                    "summary": "Synthetic note on a floor" }),
        )
        .await?;
    assert_error(&result, "floor")?;
    assert!(text(&result)?.starts_with("invalid"), "{}", text(&result)?);
    let listed = client.structured("review_list", json!({})).await?;
    assert_eq!(
        listed["entries"].as_array().map(Vec::len),
        Some(0),
        "{listed}"
    );
    client.cancel().await?;
    Ok(())
}

/// Whether no process has the id `pid` any more.
fn gone(pid: u32) -> bool {
    // A system that cannot be read counts as the process still running.
    let Ok(mut system) = sysinfo::System::new() else {
        return false;
    };
    let pid = sysinfo::Pid::from_u32(pid);
    system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    system.process(pid).is_none()
}

/// The two process ids the fake's `spawn-child` mode writes to `file` once both run.
fn read_pids(file: &Path) -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(file).ok()?;
    let pids: Vec<u32> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
    (pids.len() == 2 && text.ends_with('\n')).then_some(pids)
}

// AC: CE-29.3
/// An agent's run ends with its server (P09 ruling 6): when the client closes stdin, the server
/// cancels its live run before it exits, so a process generator's whole tree is stopped. On Unix
/// the tree runs in a process group of its own and would outlive the server otherwise.
#[tokio::test]
async fn closing_stdin_stops_the_running_generator_tree() -> TestResult {
    let repo = GenRepo::with_mode("spawn-child")?;
    let client = repo.client().await?;
    let run = gen_run(&client, &[1]).await?;
    let file = runs_folder(repo.project())
        .join(&run)
        .join("s1")
        .join("pids.txt");
    let until = Instant::now() + Duration::from_secs(20);
    let pids = loop {
        if let Some(pids) = read_pids(&file) {
            break pids;
        }
        if Instant::now() >= until {
            return Err("the fake did not write both process ids".into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(
        pids.iter().all(|pid| !gone(*pid)),
        "both run before stdin closes"
    );

    // Closes the server's stdin and waits for it to exit.
    client.cancel().await?;
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && !pids.iter().all(|pid| gone(*pid)) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for pid in pids {
        assert!(gone(pid), "process {pid} still runs after the server ended");
    }
    Ok(())
}

#[tokio::test]
async fn a_second_run_while_busy_is_refused() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    // Process seeds run one at a time: 64 of them keep the run busy for a while.
    let seeds: Vec<u64> = (1..=64).collect();
    let run = gen_run(&client, &seeds).await?;

    let second = client
        .call(
            "gen_run",
            json!({ "generator": "proc", "recipe": "plain", "seeds": [1], "parent": PARENT }),
        )
        .await?;
    assert_error(&second, &run)?;
    assert!(
        text(&second)?.starts_with(&format!("busy: {run}")),
        "{}",
        text(&second)?
    );

    // Once the run has ended, the next one starts.
    ended(&client, &run, 2).await?;
    let third = gen_run(&client, &[1]).await?;
    assert_ne!(third, run);
    ended(&client, &third, 1).await?;
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn gen_run_refuses_a_parent_that_is_no_map_or_concept() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    for parent in ["f01-test-floor", "no-such-record"] {
        let result = client
            .call(
                "gen_run",
                json!({ "generator": "proc", "recipe": "plain", "seeds": [1], "parent": parent }),
            )
            .await?;
        assert_error(&result, parent)?;
        assert!(text(&result)?.starts_with("invalid"), "{}", text(&result)?);
    }
    assert!(!runs_folder(repo.project()).exists());
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn a_rejected_pick_reads_as_rejected() -> TestResult {
    let repo = GenRepo::new()?;
    let client = repo.client().await?;
    let (entry, run) = pick_one(&client).await?;

    let workspace = studio(repo.project())?;
    theos_studio::review::reject(&workspace, &repo.git()?, &entry, "synthetic rejection")?;

    let got = client.structured("gen_runs", json!({ "run": run })).await?;
    assert_eq!(
        got["run"]["seeds"][0]["kept"],
        json!([{ "version": "f01-test-terrain-v2", "by": "s-0001", "entry": entry,
                 "review": "rejected" }]),
        "{got}"
    );
    client.cancel().await?;
    Ok(())
}

/// Starts one seed of the fake in `spawn-child` mode, whose run never ends by itself, and
/// waits until both its processes run; the run id and the two process ids.
async fn endless_run(repo: &GenRepo, client: &Client) -> Result<(String, Vec<u32>), Error> {
    let run = gen_run(client, &[1]).await?;
    let file = runs_folder(repo.project())
        .join(&run)
        .join("s1")
        .join("pids.txt");
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(pids) = read_pids(&file) {
            return Ok((run, pids));
        }
        if Instant::now() >= until {
            return Err("the fake did not write both process ids".into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Asserts that `run` has ended with its only seed cancelled and both `pids` gone.
async fn assert_stopped(client: &Client, run: &str, pids: &[u32]) -> TestResult {
    let got = client
        .structured("gen_runs", json!({ "run": run, "wait_s": 0 }))
        .await?;
    assert_eq!(got["run"]["finished"], true, "{got}");
    assert_eq!(got["run"]["seeds"][0]["state"], "cancelled", "{got}");
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && !pids.iter().all(|pid| gone(*pid)) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for pid in pids {
        assert!(
            gone(*pid),
            "process {pid} still runs after the session closed"
        );
    }
    Ok(())
}

// AC: CE-30.1
/// When the human closes the session while its run goes on, the call that finds the session
/// closed also stops the run and its process tree: it does not go on detached from any session.
#[tokio::test]
async fn closing_the_session_stops_its_run() -> TestResult {
    let repo = GenRepo::with_mode("spawn-child")?;
    let client = repo.client().await?;
    let (run, pids) = endless_run(&repo, &client).await?;

    let closed = theos_studio::session::close_from_outside(repo.project(), &repo.git()?, "s-0001")?;
    assert_eq!(closed, theos_studio::session::Closed::WhenIdle);
    let refused = client
        .call(
            "note_add",
            json!({ "record": PARENT, "text": "Synthetic: lower the pass.",
                    "summary": "Synthetic note" }),
        )
        .await?;
    assert_error(&refused, "closed")?;
    assert_stopped(&client, &run, &pids).await?;
    client.cancel().await?;
    Ok(())
}

// AC: CE-30.1
/// `gen_run` on a session the human closed answers `closed`, not `busy`, and stops its run.
#[tokio::test]
async fn gen_run_on_a_closed_session_is_closed_not_busy() -> TestResult {
    let repo = GenRepo::with_mode("spawn-child")?;
    let client = repo.client().await?;
    let (run, pids) = endless_run(&repo, &client).await?;

    theos_studio::session::close_from_outside(repo.project(), &repo.git()?, "s-0001")?;
    let again = client
        .call(
            "gen_run",
            json!({ "generator": "proc", "recipe": "plain", "seeds": [2], "parent": PARENT }),
        )
        .await?;
    assert_error(&again, "closed")?;
    assert!(text(&again)?.starts_with("closed"), "{}", text(&again)?);
    assert_stopped(&client, &run, &pids).await?;
    client.cancel().await?;
    Ok(())
}
