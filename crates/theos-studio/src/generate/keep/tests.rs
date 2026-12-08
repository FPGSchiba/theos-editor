use std::path::{Path, PathBuf};

use serde_json::Map;
use theos_content::yaml::{EntryValue, Value};

use super::*;
use crate::generate::Registry;
use crate::generate::request::{RunRequest, prepare};
use crate::generate::run::{Owner, RunFolder, read_run, start};
use crate::settings::resolve::load;
use crate::test_support::{FakeGenerator, TestResult, register_fake};
use crate::{BinariesFolder, check};

const PARENT: &str = "f01-test-terrain";
const V2: &str = "maps/f01-test-terrain/f01-test-terrain-v2.md";

/// The fake every keep test runs; registered under a name no other test uses.
const FAKE: &str = "fake-keep";

/// A copy of the fixture project at `root`, with the binaries folder `binaries` and the fake
/// registered as generator `fake-keep`.
struct Project {
    root: PathBuf,
    binaries: PathBuf,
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

impl Project {
    fn at(root: &Path, binaries: &Path) -> Result<Project, Box<dyn std::error::Error>> {
        register_fake(FAKE, FakeGenerator::default());
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generate");
        copy_tree(&fixture, root)?;
        copy_tree(&root.join("binaries"), binaries)?;
        let settings = root.join(".theos/settings.toml");
        let mut text = std::fs::read_to_string(&settings)?;
        let table = format!(
            "\n[generators.{FAKE}]\nadapter = \"builtin\"\ngenerator = \"{FAKE}\"\nproduces = [\"map\"]\n"
        );
        text.push_str(&table);
        std::fs::write(&settings, text)?;
        let workspace = Workspace::open(root)?;
        let layered = load(None, Some(root))?;
        let registry = Registry::load(&layered, &["maps".to_owned()], root);
        Ok(Project {
            root: root.to_path_buf(),
            binaries: binaries.to_path_buf(),
            workspace,
            registry,
        })
    }

    /// Runs the fake over `seeds` for the parent and returns the ended run as a reader sees it.
    fn run(&self, seeds: &[u64]) -> Result<RunFile, Box<dyn std::error::Error>> {
        let request = RunRequest {
            generator: FAKE.to_owned(),
            recipe: "plain".to_owned(),
            seeds: seeds.to_vec(),
            inputs: Map::new(),
            parent: Some(PARENT.to_owned()),
            from: None,
        };
        let prepared = prepare(
            &self.registry,
            &self.workspace,
            Some(&self.binaries),
            &request,
        )?;
        let folder = RunFolder::Cache {
            project_root: self.root.clone(),
        };
        let ended = start(&self.registry, prepared, Owner::Human, folder)?.wait();
        Ok(read_run(&self.root, &ended.id)?)
    }

    fn keep(
        &mut self,
        run: &RunFile,
        seed: u64,
        addresses: &[&str],
    ) -> Result<KeptVersion, StudioError> {
        let addresses: Vec<String> = addresses.iter().map(|a| (*a).to_owned()).collect();
        keep(&mut self.workspace, &self.binaries, run, seed, &addresses)
    }

    fn seed_file(&self, run: &RunFile, seed: u64, name: &str) -> PathBuf {
        runs_folder(&self.root)
            .join(&run.id)
            .join(seed_folder(seed))
            .join(name)
    }
}

fn project(dir: &Path) -> Result<Project, Box<dyn std::error::Error>> {
    Project::at(&dir.join("project"), &dir.join("binaries"))
}

/// The front matter of the record at `path` of the project.
fn front(
    root: &Path,
    path: &str,
) -> Result<theos_content::yaml::FrontMatter, Box<dyn std::error::Error>> {
    let record = theos_content::read_record(&root.join(path))?;
    Ok(record.front_matter().map_err(ToString::to_string)?.clone())
}

fn scalar(front: &theos_content::yaml::FrontMatter, key: &str) -> Option<String> {
    match &front.get(key)?.value {
        Value::Scalar(s) => Some(s.as_text().to_owned()),
        _ => None,
    }
}

/// The entries of the map field `key`, scalars as text and lists joined by `, `.
fn entries(front: &theos_content::yaml::FrontMatter, key: &str) -> Vec<(String, String)> {
    let Some(Value::Map(map)) = front.get(key).map(|f| &f.value) else {
        return Vec::new();
    };
    map.entries
        .iter()
        .map(|entry| {
            let text = match &entry.value {
                EntryValue::Scalar(s) => s.as_text().to_owned(),
                EntryValue::List(list) => list
                    .items
                    .iter()
                    .map(|i| i.scalar.as_text())
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            (entry.key.clone(), text)
        })
        .collect()
}

/// Asserts that the keep wrote `f01-test-terrain-v2` with hashed outputs and listed it.
fn assert_kept(project: &mut Project, run: &RunFile, kept: &KeptVersion) -> TestResult {
    assert_eq!(kept.id, "f01-test-terrain-v2");
    assert_eq!(kept.path, V2);
    let front = front(&project.root, V2)?;
    assert_eq!(scalar(&front, "map").as_deref(), Some(PARENT));
    assert_eq!(
        scalar(&front, "generator").as_deref(),
        Some("fake-keep@1.0.0")
    );
    assert_eq!(scalar(&front, "recipe").as_deref(), Some("plain"));
    assert_eq!(scalar(&front, "seed").as_deref(), Some("2"));
    assert_eq!(scalar(&front, "rating").as_deref(), Some("unrated"));
    assert_eq!(
        entries(&front, "frame"),
        [("size_m".to_owned(), "1000, 1000".to_owned())]
    );
    let outputs = entries(&front, "outputs");
    assert_eq!(outputs.len(), 1);
    let (role, reference) = &outputs[0];
    assert_eq!(role, "image");
    let (path, hash) = reference.split_once("@sha256:").ok_or("no hash")?;
    let copied = project.binaries.join(path);
    assert_eq!(hash_file(&copied)?, hash);
    assert_eq!(
        path,
        format!("maps/{PARENT}/f01-test-terrain-v2-image-{}.png", &hash[..8])
    );
    assert_eq!(
        std::fs::read(&copied)?,
        std::fs::read(project.seed_file(run, 2, "s2-image.png"))?,
        "keeping never changes the seed's outputs"
    );

    let checked = check(
        &mut project.workspace,
        BinariesFolder::Folder(project.binaries.clone()),
    )?;
    let on_it: Vec<_> = checked.findings.iter().filter(|f| f.path == V2).collect();
    assert!(on_it.is_empty(), "{on_it:?}");

    let reread = read_run(&project.root, &run.id)?;
    assert_eq!(
        reread.seeds[0].kept,
        [Kept {
            version: kept.id.clone(),
            by: "human".to_owned(),
            entry: None,
            review: None,
        }]
    );
    Ok(())
}

// AC: CE-29.2
#[test]
fn keeping_writes_a_version_record_with_hashed_outputs() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut project = project(dir.path())?;
    let run = project.run(&[2])?;
    let kept = project.keep(&run, 2, &[])?;
    assert_kept(&mut project, &run, &kept)?;
    let text = std::fs::read_to_string(project.root.join(V2))?;
    assert!(!text.contains('\r'));
    Ok(())
}

// AC: CE-29.2
#[test]
fn an_existing_binary_with_other_bytes_refuses_the_keep() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut project = project(dir.path())?;
    let run = project.run(&[2])?;
    let hash = hash_file(&project.seed_file(&run, 2, "s2-image.png"))?;
    let folder = project.binaries.join("maps").join(PARENT);
    std::fs::create_dir_all(&folder)?;
    let squatter = folder.join(format!("f01-test-terrain-v2-image-{}.png", &hash[..8]));
    std::fs::write(&squatter, "not the editor's")?;
    let result = project.keep(&run, 2, &[]);
    assert!(
        matches!(&result, Err(StudioError::Generate { message }) if message.contains("other bytes")),
        "{result:?}"
    );
    assert_eq!(std::fs::read_to_string(&squatter)?, "not the editor's");
    assert!(!project.root.join(V2).exists());
    assert!(!project.seed_file(&run, 2, "kept.json").exists());
    Ok(())
}

// AC: CE-29.2
#[test]
fn addresses_must_be_notes_of_the_parent() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut project = project(dir.path())?;
    let run = project.run(&[2])?;
    let result = project.keep(&run, 2, &["n1", "n9"]);
    assert!(
        matches!(&result, Err(StudioError::Generate { message }) if message.contains("n9")),
        "{result:?}"
    );
    assert!(!project.root.join(V2).exists());
    let kept = project.keep(&run, 2, &["n1", "n4"])?;
    let front = front(&project.root, &kept.path)?;
    let Some(Value::List(list)) = front.get("addresses").map(|f| &f.value) else {
        return Err("no addresses".into());
    };
    let ids: Vec<&str> = list.items.iter().map(|i| i.scalar.as_text()).collect();
    assert_eq!(ids, ["n1", "n4"]);
    Ok(())
}

// AC: CE-29.2
#[test]
fn a_seed_that_is_not_done_or_a_run_without_parent_is_refused() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut project = project(dir.path())?;
    let mut run = project.run(&[2])?;
    let result = project.keep(&run, 5, &[]);
    assert!(
        matches!(result, Err(StudioError::Generate { .. })),
        "{result:?}"
    );
    run.parent = None;
    let result = project.keep(&run, 2, &[]);
    assert!(
        matches!(result, Err(StudioError::Generate { .. })),
        "{result:?}"
    );
    Ok(())
}

// AC: CE-29.2
#[test]
fn a_second_keep_is_the_next_version() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut project = project(dir.path())?;
    let run = project.run(&[2, 3])?;
    assert_eq!(project.keep(&run, 2, &[])?.id, "f01-test-terrain-v2");
    assert_eq!(project.keep(&run, 3, &[])?.id, "f01-test-terrain-v3");
    let reread = read_run(&project.root, &run.id)?;
    assert_eq!(reread.seeds[1].kept.len(), 1);
    assert_eq!(reread.seeds[1].kept[0].version, "f01-test-terrain-v3");
    Ok(())
}

// AC: CE-29.2
#[test]
fn paths_with_spaces_and_non_ascii_work() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Proj ü 1");
    let binaries = dir.path().join("bin").join("Proj ü 1");
    let mut project = Project::at(&root, &binaries)?;
    let run = project.run(&[2])?;
    let kept = project.keep(&run, 2, &[])?;
    assert_kept(&mut project, &run, &kept)?;
    Ok(())
}

// AC: CE-29.2
#[test]
fn a_kept_file_that_cannot_be_updated_leaves_the_keep_standing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut project = project(dir.path())?;
    let run = project.run(&[2])?;
    let kept_file = project.seed_file(&run, 2, "kept.json");
    std::fs::write(&kept_file, "not json")?;
    let kept = project.keep(&run, 2, &[])?;
    assert_eq!(kept.path, V2);
    assert!(project.root.join(V2).is_file());
    assert_eq!(std::fs::read_to_string(&kept_file)?, "not json");
    assert_eq!(project.workspace.undo_entries().len(), 1);
    Ok(())
}

// AC: CE-29.2
#[test]
fn a_child_map_seed_of_a_run_without_from_is_refused() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut project = project(dir.path())?;
    let run = project.run(&[2])?;
    let manifest_path = project.seed_file(&run, 2, "manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path)?)?;
    manifest["frame"]["origin_m"] = serde_json::json!([10, 20]);
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    let result = project.keep(&run, 2, &[]);
    let expected = format!(
        "refused: seed 2 of run {} is a child map (its frame has `origin_m`); a child map run \
         needs `from`, the parent map's version",
        run.id
    );
    assert!(
        matches!(&result, Err(StudioError::Generate { message }) if *message == expected),
        "{result:?}"
    );
    assert!(!project.root.join(V2).exists());
    assert!(!project.binaries.join("maps").join(PARENT).exists());
    Ok(())
}
