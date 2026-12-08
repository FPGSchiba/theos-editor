//! `theos gen list | describe | run`. The fake generator is the fake process generator, registered
//! in the settings of a copy of the fixture project: the tests run the `theos` binary.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::common::{Error, Sandbox, TestResult, staged_project, stderr, stdout};

/// The P08 recipe the map tests copy under a new id.
const RECIPE: &str = include_str!("../../../theos-maps/recipes/fixture-small.toml");

/// A copy of the staged fixture project, a git repository, whose settings register the fake
/// process generator `proc`. The user's settings name an empty binaries folder, which is returned.
fn project(sandbox: &Sandbox) -> Result<(PathBuf, PathBuf), Error> {
    let top = sandbox.copy_project(&staged_project(), "project")?;
    let settings = top.join(".theos").join("settings.toml");
    let mut text = std::fs::read_to_string(&settings)?;
    write!(
        text,
        "\n[generators.proc]\nadapter = \"process\"\ncommand = ['{}', 'ok']\nproduces = [\"map\"]\n",
        theos_gen_protocol::fake_generator_path().display()
    )?;
    std::fs::write(&settings, text)?;
    sandbox.commit_all(&top)?;
    let binaries = sandbox.work().join("binaries");
    std::fs::create_dir(&binaries)?;
    std::fs::write(
        sandbox.config().join("settings.toml"),
        format!("binaries_root = '{}'\n", binaries.display()),
    )?;
    Ok((top, binaries))
}

fn names(folder: &Path) -> Result<BTreeSet<String>, Error> {
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(folder)? {
        names.insert(entry?.file_name().to_string_lossy().into_owned());
    }
    Ok(names)
}

/// The recipe `fixture-small` under the id `my-small`, written to `folder`.
fn recipe_file(folder: &Path) -> Result<PathBuf, Error> {
    std::fs::create_dir_all(folder)?;
    let file = folder.join("my-small.toml");
    std::fs::write(
        &file,
        RECIPE.replace("id      = \"fixture-small\"", "id      = \"my-small\""),
    )?;
    Ok(file)
}

// AC: CE-30.4
#[test]
fn gen_list_prints_the_catalogue() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, _) = project(&sandbox)?;
    let listed = sandbox.run(&["gen", "list"], &top)?;
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    let text = stdout(&listed);
    assert!(
        text.contains("proc") && text.contains("fake 1.0.0"),
        "{text}"
    );

    let json = sandbox.run(&["gen", "list", "--json"], &top)?;
    let view: Value = serde_json::from_str(&stdout(&json))?;
    let ids: Vec<&str> = view["generators"]
        .as_array()
        .ok_or("no generators")?
        .iter()
        .filter_map(|g| g["id"].as_str())
        .collect();
    assert!(ids.contains(&"proc") && ids.contains(&"maps"), "{ids:?}");
    Ok(())
}

// AC: CE-30.4
#[test]
fn gen_describe_prints_recipes_and_inputs() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, _) = project(&sandbox)?;
    let described = sandbox.run(&["gen", "describe", "proc"], &top)?;
    assert_eq!(described.status.code(), Some(0), "{}", stderr(&described));
    let text = stdout(&described);
    for expected in ["plain", "knobs", "floor", "season"] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let unknown = sandbox.run(&["gen", "describe", "nope"], &top)?;
    assert_eq!(unknown.status.code(), Some(2));
    Ok(())
}

// AC: CE-30.4
#[test]
fn gen_run_writes_seeds_results_and_a_sheet() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, binaries) = project(&sandbox)?;
    let out = sandbox.work().join("out");
    let run = sandbox.run(
        &[
            "gen",
            "run",
            "proc",
            "plain",
            "--seeds",
            "1-2",
            "--out",
            &out.to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    let listed = names(&out)?;
    for expected in ["s1", "s2", "run.json", "contact-sheet.png"] {
        assert!(listed.contains(expected), "{expected}: {listed:?}");
    }
    let file: Value = serde_json::from_str(&std::fs::read_to_string(out.join("run.json"))?)?;
    assert_eq!(file["owner"]["by"], "cli");
    assert_eq!(file["seeds"][1]["state"], "done");
    assert!(stderr(&run).contains("s1: done"), "{}", stderr(&run));
    assert!(
        names(&binaries)?.is_empty(),
        "the binaries folder was written"
    );
    let status = sandbox.git(&["status", "--porcelain"], &top)?;
    assert_eq!(status, "", "the project changed");
    // `git status` does not list ignored paths: the run cache must hold no run either.
    let runs = top.join(".theos").join("cache").join("runs");
    assert!(
        !runs.exists() || names(&runs)?.is_empty(),
        "a run in the cache"
    );

    let json = sandbox.run(
        &[
            "gen",
            "run",
            "proc",
            "plain",
            "--seeds",
            "3",
            "--json",
            "--out",
            &sandbox.work().join("out-json").to_string_lossy(),
        ],
        &top,
    )?;
    let view: Value = serde_json::from_str(&stdout(&json))?;
    assert_eq!(view["seeds"][0]["seed"], 3);
    Ok(())
}

// AC: CE-30.4
#[test]
fn gen_run_refuses_a_non_empty_out() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, _) = project(&sandbox)?;
    let out = sandbox.work().join("taken");
    std::fs::create_dir(&out)?;
    std::fs::write(out.join("keep.txt"), "mine")?;
    let refused = sandbox.run(
        &[
            "gen",
            "run",
            "proc",
            "plain",
            "--seeds",
            "1",
            "--out",
            &out.to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(refused.status.code(), Some(2));
    assert!(stderr(&refused).contains("not an empty folder"));
    assert_eq!(names(&out)?, BTreeSet::from(["keep.txt".to_owned()]));

    let backwards = sandbox.run(
        &[
            "gen",
            "run",
            "proc",
            "plain",
            "--seeds",
            "4-1",
            "--out",
            &sandbox.work().join("never").to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(backwards.status.code(), Some(2));
    Ok(())
}

// AC: CE-30.4
#[test]
fn paths_with_spaces_work_on_windows() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, _) = project(&sandbox)?;
    let spaced = sandbox.work().join("a b ü");
    let out = spaced.join("run out");
    let run = sandbox.run(
        &[
            "gen",
            "run",
            "proc",
            "plain",
            "--seeds",
            "1",
            "--out",
            &out.to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    assert!(out.join("s1").is_dir() && out.join("contact-sheet.png").is_file());

    // A process generator takes no recipe file; the refusal shows the spaced path was read.
    let file = recipe_file(&spaced.join("recipes dir"))?;
    let refused = sandbox.run(
        &[
            "gen",
            "run",
            "proc",
            "plain",
            "--seeds",
            "1",
            "--recipe-file",
            &file.to_string_lossy(),
            "--out",
            &spaced.join("second").to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(refused.status.code(), Some(2));
    assert!(
        stderr(&refused).contains("built-in"),
        "{}",
        stderr(&refused)
    );
    Ok(())
}

// AC: CE-30.4
#[test]
fn slow_gen_run_with_a_recipe_file() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, binaries) = project(&sandbox)?;
    let spaced = sandbox.work().join("a b ü");
    let file = recipe_file(&spaced.join("recipes dir"))?;
    let out = spaced.join("run out");
    let run = sandbox.run(
        &[
            "gen",
            "run",
            "maps",
            "my-small",
            "--seeds",
            "1",
            "--recipe-file",
            &file.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    let file: Value = serde_json::from_str(&std::fs::read_to_string(out.join("run.json"))?)?;
    assert_eq!(file["recipe"], "my-small");
    assert_eq!(file["seeds"][0]["state"], "done");
    assert!(names(&binaries)?.is_empty());
    Ok(())
}

// AC: CE-30.4
#[test]
fn slow_gen_run_a_child_map_from_a_package() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, _) = project(&sandbox)?;
    let region = sandbox.work().join("region");
    let first = sandbox.run(
        &[
            "gen",
            "run",
            "maps",
            "fixture-small",
            "--seeds",
            "1",
            "--out",
            &region.to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let region_run: Value =
        serde_json::from_str(&std::fs::read_to_string(region.join("run.json"))?)?;
    let output = |role: &str| -> Result<PathBuf, Error> {
        let relative = region_run["seeds"][0]["outputs"][role]
            .as_str()
            .ok_or(format!("no {role} output"))?;
        Ok(region.join(relative))
    };
    let features: Value = serde_json::from_slice(&std::fs::read(output("features")?)?)?;
    let town = features["features"]
        .as_array()
        .ok_or("no features")?
        .iter()
        .find(|f| matches!(f["properties"]["type"].as_str(), Some("town" | "city")))
        .and_then(|f| f["id"].as_str())
        .ok_or("the region has no town")?
        .to_owned();

    let child = sandbox.work().join("child");
    let run = sandbox.run(
        &[
            "gen",
            "run",
            "maps",
            "market-town",
            "--seeds",
            "1",
            "--from",
            &output("package")?.to_string_lossy(),
            "--input",
            &format!("feature=\"{town}\""),
            "--out",
            &child.to_string_lossy(),
        ],
        &top,
    )?;
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(child.join("s1").join("manifest.json"))?)?;
    assert!(manifest["frame"]["origin_m"].is_array(), "{manifest}");
    Ok(())
}

// AC: CE-29.4
#[test]
fn slow_gen_run_needs_no_python_uv_or_network() -> TestResult {
    let sandbox = Sandbox::new()?;
    let (top, _) = project(&sandbox)?;
    let empty_path = tempfile::tempdir()?;
    let out = sandbox.work().join("out");
    let run = sandbox.run_with_path(
        &[
            "gen",
            "run",
            "maps",
            "fixture-small",
            "--seeds",
            "1",
            "--out",
            &out.to_string_lossy(),
        ],
        &top,
        empty_path.path().as_os_str(),
    )?;
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    assert!(out.join("s1").is_dir());
    Ok(())
}

// AC: CE-29.4
#[test]
fn the_map_generator_has_no_network_crate() -> TestResult {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../theos-maps/Cargo.toml");
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--manifest-path",
        ])
        .arg(&manifest)
        .output()?;
    assert!(output.status.success(), "{}", stderr(&output));
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let nodes = metadata["resolve"]["nodes"].as_array().ok_or("no nodes")?;
    let root = metadata["resolve"]["root"].as_str().ok_or("no root")?;
    let node = |id: &str| nodes.iter().find(|n| n["id"] == id);
    // The normal dependencies reachable from `theos-maps`: dev and build ones are no part of it.
    let mut seen = BTreeSet::new();
    let mut todo = vec![root.to_owned()];
    while let Some(id) = todo.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        for dep in node(&id)
            .and_then(|n| n["deps"].as_array())
            .into_iter()
            .flatten()
        {
            let normal = dep["dep_kinds"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|k| k["kind"].is_null()));
            if let (true, Some(pkg)) = (normal, dep["pkg"].as_str()) {
                todo.push(pkg.to_owned());
            }
        }
    }
    let names: BTreeSet<&str> = metadata["packages"]
        .as_array()
        .ok_or("no packages")?
        .iter()
        .filter(|p| p["id"].as_str().is_some_and(|id| seen.contains(id)))
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert!(
        names.contains("tiny-skia"),
        "the walk found nothing: {names:?}"
    );
    for banned in ["reqwest", "ureq", "hyper", "isahc", "curl"] {
        assert!(
            !names.contains(banned),
            "{banned} is a dependency of theos-maps"
        );
    }
    Ok(())
}
