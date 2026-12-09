use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use theos_gen_protocol::{InputDecl, Recipe};

use super::*;
use crate::Workspace;
use crate::settings::resolve::load;
use crate::test_support::{FakeGenerator, TestResult, register_fake};

const PACKAGE: &str = "maps/f01/s1.theosmap";
const VERSION: &str = "maps/f01-test-terrain/f01-test-terrain-v1.md";

/// A copy of the fixture project, its workspace, its registry and its binaries folder.
struct Project {
    dir: tempfile::TempDir,
    workspace: Workspace,
    registry: Registry,
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn recipe(id: &str, inputs: &[(&str, Value)]) -> Result<Recipe, serde_json::Error> {
    let mut declared = BTreeMap::new();
    for (name, decl) in inputs {
        declared.insert(
            (*name).to_owned(),
            serde_json::from_value::<InputDecl>(decl.clone())?,
        );
    }
    Ok(Recipe {
        id: id.to_owned(),
        title: id.to_owned(),
        inputs: declared,
        seeded: true,
    })
}

fn register(name: &str, accepts_notes: bool) -> Result<(), serde_json::Error> {
    register_fake(
        name,
        FakeGenerator {
            accepts_notes,
            recipes: vec![
                recipe("plain", &[])?,
                recipe(
                    "town",
                    &[(
                        "anchor",
                        json!({"type": "feature", "parent_types": ["town"]}),
                    )],
                )?,
                recipe("any", &[("anchor", json!({"type": "feature"}))])?,
                recipe("views", &[("cameras", json!({"type": "cameras"}))])?,
                recipe(
                    "count",
                    &[(
                        "n",
                        json!({"type": "number", "default": 3, "min": 1, "max": 5}),
                    )],
                )?,
            ],
            ..FakeGenerator::default()
        },
    );
    Ok(())
}

fn project() -> Result<Project, Box<dyn std::error::Error>> {
    register("fake-request-notes", true)?;
    register("fake-request-plain", false)?;
    let dir = tempfile::tempdir()?;
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generate");
    copy_tree(&fixture, dir.path())?;
    let workspace = Workspace::open(dir.path())?;
    let layered = load(None, Some(dir.path()))?;
    let registry = Registry::load(&layered, &["maps".to_owned()], dir.path());
    Ok(Project {
        dir,
        workspace,
        registry,
    })
}

impl Project {
    fn binaries(&self) -> PathBuf {
        self.dir.path().join("binaries")
    }

    fn prepare(&self, request: &RunRequest) -> Result<PreparedRequest, GenError> {
        prepare(
            &self.registry,
            &self.workspace,
            Some(&self.binaries()),
            request,
        )
    }

    /// Rewrites the version record and re-opens the workspace.
    fn edit_version(&mut self, edit: impl Fn(&str) -> String) -> TestResult {
        let path = self.dir.path().join(VERSION);
        let text = std::fs::read_to_string(&path)?;
        std::fs::write(&path, edit(&text))?;
        self.workspace = Workspace::open(self.dir.path())?;
        Ok(())
    }
}

fn request(generator: &str, recipe: &str) -> RunRequest {
    RunRequest {
        generator: generator.to_owned(),
        recipe: recipe.to_owned(),
        seeds: vec![1],
        inputs: Map::new(),
        parent: Some("f01-test-terrain".to_owned()),
        from: None,
    }
}

fn from_version(mut request: RunRequest) -> RunRequest {
    request.from = Some("f01-test-terrain-v1".to_owned());
    request
}

fn with_input(mut request: RunRequest, name: &str, value: Value) -> RunRequest {
    request.inputs.insert(name.to_owned(), value);
    request
}

fn refused(result: Result<PreparedRequest, GenError>) -> Result<String, String> {
    match result {
        Err(GenError::Refused(message)) => Ok(message),
        Err(other) => Err(format!("expected a refusal, got {other}")),
        Ok(_) => Err("expected a refusal, the request was prepared".to_owned()),
    }
}

// AC: CE-29.6
#[test]
fn only_open_notes_are_sent() -> TestResult {
    let project = project()?;
    let prepared = project.prepare(&request("fake-notes", "plain"))?;
    let ids: Vec<&str> = prepared.notes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["n1", "n4"]);
    assert_eq!(prepared.notes[0].about, "f01-test-terrain-v1");
    assert_eq!(prepared.notes[1].about, "f01-test-terrain");
    // The caption line (`— synthetic`) is not part of the text.
    assert_eq!(
        prepared.notes[0].text,
        "Too much relief; keep the floor walkable."
    );
    assert_eq!(prepared.notes[1].text, "Make the whole floor drier.");
    assert_eq!(prepared.parent.as_deref(), Some("f01-test-terrain"));
    Ok(())
}

// AC: CE-29.6
#[test]
fn no_notes_when_the_generator_accepts_none() -> TestResult {
    let project = project()?;
    let prepared = project.prepare(&request("fake-plain", "plain"))?;
    assert_eq!(prepared.notes.len(), 0);
    Ok(())
}

#[test]
fn from_sends_the_package_path_after_checking_its_hash() -> TestResult {
    let project = project()?;
    let prepared = project.prepare(&from_version(request("fake-plain", "plain")))?;
    assert_eq!(prepared.from_path, Some(project.binaries().join(PACKAGE)));
    assert_eq!(
        prepared.from_version.as_deref(),
        Some("f01-test-terrain-v1")
    );
    Ok(())
}

#[test]
fn a_wrong_hash_refuses_the_run() -> TestResult {
    let project = project()?;
    std::fs::write(project.binaries().join(PACKAGE), "changed\n")?;
    let message = refused(project.prepare(&from_version(request("fake-plain", "plain"))))?;
    assert!(message.contains("hash"), "{message}");
    assert!(message.contains(PACKAGE), "{message}");
    Ok(())
}

#[test]
fn the_only_output_serves_when_there_is_no_package() -> TestResult {
    let mut project = project()?;
    project.edit_version(|text| {
        text.lines()
            .filter(|line| !line.contains("package:"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    })?;
    let prepared = project.prepare(&from_version(request("fake-plain", "plain")))?;
    assert_eq!(
        prepared.from_path,
        Some(project.binaries().join("maps/f01/s1-features.geojson"))
    );
    Ok(())
}

#[test]
fn several_outputs_and_no_package_are_refused_naming_the_roles() -> TestResult {
    let mut project = project()?;
    project.edit_version(|text| text.replace("  package:", "  base:"))?;
    let message = refused(project.prepare(&from_version(request("fake-plain", "plain"))))?;
    assert!(
        message.contains("base") && message.contains("features"),
        "{message}"
    );
    Ok(())
}

#[test]
fn a_feature_id_must_exist_in_the_from_version() -> TestResult {
    let project = project()?;
    let good = with_input(
        from_version(request("fake-plain", "town")),
        "anchor",
        json!("town-1"),
    );
    assert_eq!(project.prepare(&good)?.inputs["anchor"], json!("town-1"));
    let bad = with_input(
        from_version(request("fake-plain", "town")),
        "anchor",
        json!("nowhere"),
    );
    let message = refused(project.prepare(&bad))?;
    assert!(message.contains("nowhere"), "{message}");
    let no_from = with_input(request("fake-plain", "town"), "anchor", json!("town-1"));
    let message = refused(project.prepare(&no_from))?;
    assert!(message.contains("from"), "{message}");
    Ok(())
}

#[test]
fn a_feature_of_another_type_is_refused() -> TestResult {
    let project = project()?;
    let ruin = with_input(
        from_version(request("fake-plain", "town")),
        "anchor",
        json!("ruin-1"),
    );
    let message = refused(project.prepare(&ruin))?;
    assert!(message.contains("ruin"), "{message}");
    let any = with_input(
        from_version(request("fake-plain", "any")),
        "anchor",
        json!("ruin-1"),
    );
    assert_eq!(project.prepare(&any)?.inputs["anchor"], json!("ruin-1"));
    Ok(())
}

#[test]
fn a_cameras_input_is_refused_until_p22() -> TestResult {
    let project = project()?;
    let message = refused(project.prepare(&request("fake-plain", "views")))?;
    assert_eq!(message, "input type cameras needs the map cameras of P22");
    Ok(())
}

#[test]
fn inputs_are_checked_and_completed() -> TestResult {
    let project = project()?;
    let prepared = project.prepare(&request("fake-plain", "count"))?;
    assert_eq!(prepared.inputs["n"], json!(3));
    let bad = with_input(request("fake-plain", "count"), "n", json!(9));
    assert!(refused(project.prepare(&bad))?.contains("inputs.range"));
    assert!(refused(project.prepare(&request("fake-plain", "nope")))?.contains("nope"));
    Ok(())
}

#[test]
fn seeds_are_checked() -> TestResult {
    let project = project()?;
    let with_seeds = |seeds: Vec<u64>| RunRequest {
        seeds,
        ..request("fake-plain", "plain")
    };
    for bad in [vec![], vec![1, 1], (0..65).collect()] {
        refused(project.prepare(&with_seeds(bad)))?;
    }
    let sixty_four: Vec<u64> = (0..64).collect();
    assert_eq!(
        project.prepare(&with_seeds(sixty_four.clone()))?.seeds,
        sixty_four
    );
    Ok(())
}

#[test]
fn the_fixture_project_checks_clean() -> TestResult {
    let mut project = project()?;
    let folder = crate::check::BinariesFolder::Folder(project.binaries());
    let checked = crate::check::check(&mut project.workspace, folder)?;
    assert!(checked.findings.is_empty(), "{:?}", checked.findings);
    Ok(())
}

/// The copy of [`project`] whose settings also register the fake process generator twice:
/// `proc` (mode `ok`, accepts notes) and `proc-quiet` (mode `no-notes`, accepts none).
fn project_with_process() -> Result<Project, Box<dyn std::error::Error>> {
    let project = project()?;
    let settings = project.dir.path().join(".theos").join("settings.toml");
    let mut text = std::fs::read_to_string(&settings)?;
    let command = theos_gen_protocol::fake_generator()?;
    for (id, mode) in [("proc", "ok"), ("proc-quiet", "no-notes")] {
        let command = toml_edit::Value::from(command.display().to_string());
        writeln!(
            text,
            "\n[generators.{id}]\nadapter = \"process\"\ncommand = [{command}, \"{mode}\"]\n\
             produces = [\"map\"]"
        )?;
    }
    std::fs::write(&settings, text)?;
    let layered = load(None, Some(project.dir.path()))?;
    let registry = Registry::load(&layered, &["maps".to_owned()], project.dir.path());
    Ok(Project {
        registry,
        ..project
    })
}

/// What the fake process generator saw as notes when `generator` ran seed 1 on the parent.
fn notes_seen(project: &Project, generator: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let prepared = project.prepare(&request(generator, "plain"))?;
    let out = project.dir.path().join("out").join(generator);
    let run = crate::generate::run::start(
        &project.registry,
        prepared,
        crate::generate::run::Owner::Cli,
        crate::generate::run::RunFolder::At(out),
    )?
    .wait();
    let seed = &run.seeds[0];
    assert_eq!(
        seed.state,
        crate::generate::run::SeedState::Done,
        "{:?}",
        seed.message
    );
    Ok(seed.results["notes_seen"].clone())
}

// AC: CE-29.6
/// End to end (spec §5.14): a run of the fake process generator, which accepts notes, sees
/// exactly the parent's open notes; one whose generator accepts none sees none.
#[test]
fn the_fake_process_generator_sees_exactly_the_open_notes() -> TestResult {
    let project = project_with_process()?;
    assert_eq!(notes_seen(&project, "proc")?, json!("n1,n4"));
    assert_eq!(notes_seen(&project, "proc-quiet")?, json!(""));
    Ok(())
}

/// A request for the synthetic settlement map, the child map of the terrain.
fn for_settlement(mut request: RunRequest) -> RunRequest {
    request.parent = Some("f01-test-settlement".to_owned());
    request
}

// AC: CE-29.2
/// `docs/generators.md` §3: a child map starts from another map's version when its recipe has a
/// `feature` input; the request then says the `from` is the parent map's ([`FromKind::ParentMap`]).
#[test]
fn a_child_map_starts_from_another_maps_version_with_a_feature_input() -> TestResult {
    let project = project()?;
    let child = with_input(
        for_settlement(from_version(request("fake-plain", "town"))),
        "anchor",
        json!("town-1"),
    );
    let prepared = project.prepare(&child)?;
    assert_eq!(prepared.from_kind, Some(FromKind::ParentMap));
    assert_eq!(prepared.from_path, Some(project.binaries().join(PACKAGE)));
    assert_eq!(prepared.parent.as_deref(), Some("f01-test-settlement"));
    let refinement = project.prepare(&from_version(request("fake-plain", "plain")))?;
    assert_eq!(refinement.from_kind, Some(FromKind::SameRecord));
    Ok(())
}

// AC: CE-29.2
#[test]
fn another_maps_version_is_refused_without_a_feature_input() -> TestResult {
    let project = project()?;
    let message = refused(project.prepare(&for_settlement(from_version(request(
        "fake-plain",
        "plain",
    )))))?;
    assert!(
        message.contains("does not belong to f01-test-settlement"),
        "{message}"
    );
    Ok(())
}
