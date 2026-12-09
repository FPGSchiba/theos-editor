use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Map;
use sysinfo::{Pid, ProcessesToUpdate, System};
use theos_gen_protocol::Recipe;

use super::*;
use crate::settings::resolve::load;
use crate::test_support::{FakeGenerator, FakeSeed, TestResult, register_fake};

/// A project folder whose settings register `tables`, and its registry.
fn project(tables: &str) -> Result<(tempfile::TempDir, Registry), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    std::fs::create_dir_all(dir.path().join(".theos"))?;
    std::fs::write(dir.path().join(".theos/settings.toml"), tables)?;
    let layered = load(None, Some(dir.path())).map_err(|e| e.to_string())?;
    let registry = Registry::load(&layered, &[], dir.path());
    Ok((dir, registry))
}

/// A project whose generator `g` is the fake registered as `name`.
fn fake_project(
    name: &str,
    fake: FakeGenerator,
) -> Result<(tempfile::TempDir, Registry), Box<dyn std::error::Error>> {
    register_fake(name, fake);
    project(&format!(
        "[generators.g]\nadapter = \"builtin\"\ngenerator = \"{name}\"\n"
    ))
}

fn prepared(seeds: &[u64]) -> PreparedRequest {
    PreparedRequest {
        generator: "g".into(),
        recipe: Recipe {
            id: "plain".into(),
            title: "Plain (synthetic fake)".into(),
            inputs: BTreeMap::new(),
            seeded: true,
        },
        seeds: seeds.to_vec(),
        inputs: Map::new(),
        from_path: None,
        from_version: None,
        from_kind: None,
        notes: Vec::new(),
        parent: None,
    }
}

fn cache(dir: &Path) -> RunFolder {
    RunFolder::Cache {
        project_root: dir.to_path_buf(),
    }
}

fn states(run: &RunFile) -> Vec<SeedState> {
    run.seeds.iter().map(|s| s.state).collect()
}

fn slow(seeds: &[u64], steps: u32) -> BTreeMap<u64, FakeSeed> {
    seeds
        .iter()
        .map(|&seed| (seed, FakeSeed::Slow { steps }))
        .collect()
}

/// Polls `handle` until `ready` holds for its snapshot, for at most 20 s.
fn until(handle: &RunHandle, ready: impl Fn(&RunFile) -> bool) -> Result<RunFile, String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let run = handle.snapshot();
        if ready(&run) {
            return Ok(run);
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting; last snapshot {run:?}"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

// AC: CE-29.2
#[test]
fn three_seeds_give_three_candidate_runs() -> TestResult {
    let (dir, registry) = fake_project("fake-run-three", FakeGenerator::default())?;
    let handle = start(
        &registry,
        prepared(&[1, 2, 3]),
        Owner::Human,
        cache(dir.path()),
    )?;
    let id = handle.id().to_owned();
    let run_dir = handle.dir().to_path_buf();
    assert_eq!(run_dir, runs_folder(dir.path()).join(&id));
    let run = handle.wait();
    assert_eq!(states(&run), [SeedState::Done; 3]);
    for seed in &run.seeds {
        let image = format!("s{0}/s{0}-image.png", seed.seed);
        assert_eq!(seed.outputs.get("image"), Some(&image));
        assert!(run_dir.join(&image).is_file());
        assert!(
            run_dir
                .join(format!("s{}/manifest.json", seed.seed))
                .is_file()
        );
        assert_eq!(seed.results["seed"], serde_json::json!(seed.seed));
    }
    assert_eq!(run.owner.by, Owner::Human);
    assert_eq!(read_run(dir.path(), &id)?, run);
    let text = std::fs::read_to_string(run_dir.join("run.json"))?;
    assert!(!text.contains('\r'));
    Ok(())
}

// AC: CE-29.4
#[test]
fn seeds_run_on_worker_threads_of_their_own() -> TestResult {
    let (dir, registry) = fake_project("fake-run-threads", FakeGenerator::default())?;
    let run = start(
        &registry,
        prepared(&[1, 2, 3]),
        Owner::Cli,
        cache(dir.path()),
    )?
    .wait();
    let threads: BTreeSet<String> = run
        .seeds
        .iter()
        .filter_map(|s| s.results.get("thread")?.as_str().map(str::to_owned))
        .collect();
    assert_eq!(threads.len(), 3, "{threads:?}");
    assert!(!threads.contains(&format!("{:?}", std::thread::current().id())));
    Ok(())
}

// AC: CE-29.4
#[test]
fn a_panicking_seed_fails_and_the_rest_go_on() -> TestResult {
    let fake = FakeGenerator {
        script: BTreeMap::from([(2, FakeSeed::Panic)]),
        ..FakeGenerator::default()
    };
    let (dir, registry) = fake_project("fake-run-panic", fake)?;
    let run = start(
        &registry,
        prepared(&[1, 2, 3]),
        Owner::Human,
        cache(dir.path()),
    )?
    .wait();
    assert_eq!(
        states(&run),
        [SeedState::Done, SeedState::Failed, SeedState::Done]
    );
    let message = run.seeds[1].message.clone().unwrap_or_default();
    assert!(
        message.contains("the fake generator panics on seed 2"),
        "{message}"
    );
    assert!(!handle_dir(dir.path(), &run.id).join("s2").exists());
    let again = start(&registry, prepared(&[1]), Owner::Human, cache(dir.path()))?.wait();
    assert_eq!(states(&again), [SeedState::Done]);
    Ok(())
}

fn handle_dir(root: &Path, id: &str) -> PathBuf {
    runs_folder(root).join(id)
}

#[test]
fn the_budget_admits_seeds_by_estimate() -> TestResult {
    let fake = FakeGenerator {
        script: slow(&[1, 2, 3, 4], 25),
        estimate: 4,
        ..FakeGenerator::default()
    };
    let (dir, registry) = fake_project("fake-run-budget", fake)?;
    let pool = Arc::new(MemoryPool::new(10, 8));
    let handle = start_on(
        &pool,
        &registry,
        prepared(&[1, 2, 3, 4]),
        Owner::Human,
        cache(dir.path()),
    )?;
    let mut most = 0;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if Instant::now() >= deadline {
            handle.cancel();
            return Err(format!("timed out; last snapshot {:?}", handle.snapshot()).into());
        }
        let run = handle.snapshot();
        let running = run
            .seeds
            .iter()
            .filter(|s| s.state == SeedState::Running)
            .count();
        most = most.max(running);
        if !run.seeds.iter().any(|s| s.state.is_open()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let run = handle.wait();
    assert_eq!(states(&run), [SeedState::Done; 4]);
    assert_eq!(most, 2, "two seeds of 4 fit a budget of 10");
    Ok(())
}

#[test]
fn one_seed_runs_even_above_the_budget() -> TestResult {
    let fake = FakeGenerator {
        estimate: 11,
        ..FakeGenerator::default()
    };
    let (dir, registry) = fake_project("fake-run-big", fake)?;
    let pool = Arc::new(MemoryPool::new(10, 8));
    let run = start_on(
        &pool,
        &registry,
        prepared(&[1, 2]),
        Owner::Human,
        cache(dir.path()),
    )?
    .wait();
    assert_eq!(states(&run), [SeedState::Done; 2]);
    Ok(())
}

// AC: CE-29.3
#[test]
fn cancel_discards_partial_outputs() -> TestResult {
    let fake = FakeGenerator {
        script: slow(&[1, 2, 3], 500),
        estimate: 10,
        ..FakeGenerator::default()
    };
    let (dir, registry) = fake_project("fake-run-cancel", fake)?;
    let out = dir.path().join("out");
    let pool = Arc::new(MemoryPool::new(10, 8));
    let handle = start_on(
        &pool,
        &registry,
        prepared(&[1, 2, 3]),
        Owner::Cli,
        RunFolder::At(out.clone()),
    )?;
    until(&handle, |run| run.seeds[0].progress.is_some())?;
    assert!(out.join("s1").is_dir());
    handle.cancel();
    let run = handle.wait();
    assert_eq!(states(&run), [SeedState::Cancelled; 3]);
    for seed in ["s1", "s2", "s3"] {
        assert!(!out.join(seed).exists(), "{seed} is left");
    }
    assert!(out.join("run.json").is_file(), "the --out folder stays");
    let on_disk = super::file::read(&out)?;
    assert_eq!(states(&on_disk), [SeedState::Cancelled; 3]);
    Ok(())
}

fn gone(pid: u32) -> Result<bool, sysinfo::Error> {
    let mut system = System::new()?;
    let pid = Pid::from_u32(pid);
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    Ok(system.process(pid).is_none())
}

fn read_pids(file: &Path) -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(file).ok()?;
    let pids: Vec<u32> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
    (pids.len() == 2 && text.ends_with('\n')).then_some(pids)
}

// AC: CE-29.3
#[test]
fn cancel_stops_a_process_seed_tree() -> TestResult {
    let (dir, registry) = project(&format!(
        "[generators.g]\nadapter = \"process\"\ncommand = ['{}', 'spawn-child']\n",
        theos_gen_protocol::fake_generator_path().display()
    ))?;
    let out = dir.path().join("out");
    let handle = start(
        &registry,
        prepared(&[1, 2]),
        Owner::Cli,
        RunFolder::At(out.clone()),
    )?;
    let deadline = Instant::now() + Duration::from_secs(20);
    let pids = loop {
        if let Some(pids) = read_pids(&out.join("s1/pids.txt")) {
            break pids;
        }
        if Instant::now() >= deadline {
            handle.cancel();
            return Err("the fake did not write its pids".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    for &pid in &pids {
        assert!(!gone(pid)?, "process {pid} must run before the cancel");
    }
    assert_eq!(
        handle.snapshot().seeds[1].state,
        SeedState::Queued,
        "process seeds run one at a time"
    );
    handle.cancel();
    let run = handle.wait();
    assert_eq!(states(&run), [SeedState::Cancelled; 2]);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && !pids.iter().all(|&p| gone(p).unwrap_or(false)) {
        std::thread::sleep(Duration::from_millis(50));
    }
    for pid in pids {
        assert!(gone(pid)?, "process {pid} still runs");
    }
    assert!(!out.join("s1").exists());
    Ok(())
}

fn hand_written(root: &Path, id: &str, state: SeedState) -> Result<PathBuf, GenError> {
    let dir = runs_folder(root).join(id);
    std::fs::create_dir_all(&dir).map_err(|source| GenError::Io {
        path: dir.clone(),
        source,
    })?;
    let mut seed = SeedFile::queued(1);
    seed.state = state;
    let run = RunFile {
        id: id.to_owned(),
        generator: "g".into(),
        recipe: "plain".into(),
        parent: None,
        from: None,
        inputs: Map::new(),
        notes: Vec::new(),
        owner: OwnerFile {
            by: Owner::Session("s-0004".into()),
            started: "2026-12-04T10:15:00Z".into(),
        },
        seeds: vec![seed],
    };
    super::file::write(&dir, &run)?;
    Ok(dir)
}

#[test]
fn a_dead_owner_reads_as_abandoned() -> TestResult {
    let dir = tempfile::tempdir()?;
    hand_written(dir.path(), "r-20261204-101500-3fa2", SeedState::Running)?;
    let run = read_run(dir.path(), "r-20261204-101500-3fa2")?;
    assert_eq!(states(&run), [SeedState::Abandoned]);
    assert_eq!(run.owner.by, Owner::Session("s-0004".into()));
    let listed = list_runs(dir.path())?;
    assert_eq!(states(&listed[0]), [SeedState::Abandoned]);
    Ok(())
}

#[test]
fn runs_are_listed_newest_first_with_their_keeps() -> TestResult {
    let dir = tempfile::tempdir()?;
    assert_eq!(list_runs(dir.path())?.len(), 0);
    hand_written(dir.path(), "r-20261201-090000-aaaa", SeedState::Done)?;
    let newer = hand_written(dir.path(), "r-20261202-090000-0000", SeedState::Done)?;
    std::fs::create_dir_all(newer.join("s1"))?;
    std::fs::write(
        newer.join("s1/kept.json"),
        r#"[{"version": "f04-terrain-v2", "by": "human"}]"#,
    )?;
    std::fs::create_dir_all(runs_folder(dir.path()).join("r-20261203-090000-ffff"))?;
    let runs = list_runs(dir.path())?;
    let ids: Vec<&str> = runs.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["r-20261202-090000-0000", "r-20261201-090000-aaaa"]);
    assert_eq!(runs[0].seeds[0].kept[0].version, "f04-terrain-v2");
    assert!(matches!(
        read_run(dir.path(), "../x"),
        Err(GenError::Refused(_))
    ));
    Ok(())
}

#[test]
fn discard_is_refused_while_the_owner_lives() -> TestResult {
    let fake = FakeGenerator {
        script: slow(&[1], 500),
        ..FakeGenerator::default()
    };
    let (dir, registry) = fake_project("fake-run-discard-live", fake)?;
    let handle = start(&registry, prepared(&[1]), Owner::Human, cache(dir.path()))?;
    let refused = discard(dir.path(), handle.id());
    assert!(matches!(refused, Err(GenError::Refused(_))), "{refused:?}");
    assert!(handle.dir().join("run.json").is_file());
    let snapshot = read_run(dir.path(), handle.id())?;
    assert!(
        snapshot.seeds[0].state.is_open(),
        "a live run is not abandoned"
    );
    handle.cancel();
    let _ = handle.wait();
    Ok(())
}

#[test]
fn discard_removes_a_finished_run() -> TestResult {
    let (dir, registry) = fake_project("fake-run-discard", FakeGenerator::default())?;
    let handle = start(&registry, prepared(&[1]), Owner::Human, cache(dir.path()))?;
    let id = handle.id().to_owned();
    let run_dir = handle.dir().to_path_buf();
    let _ = handle.wait();
    discard(dir.path(), &id)?;
    assert!(!run_dir.exists());
    assert!(matches!(
        read_run(dir.path(), &id),
        Err(GenError::Refused(_))
    ));
    assert!(matches!(
        discard(dir.path(), &id),
        Err(GenError::Refused(_))
    ));
    Ok(())
}
