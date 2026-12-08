use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::settings::generators::GeneratorRow;
use crate::settings::resolve::load;
use crate::settings::view::{RowView, SecretState, SettingsView, describe_generators, view};
use crate::test_support::{FakeGenerator, TestResult, register_fake};

struct NoStore;

impl SecretState for NoStore {
    fn is_set(&self, _key: &str) -> Option<bool> {
        None
    }
}

/// A copy of the fixture project with these user and project settings.
fn project(user: &str, project: &str) -> Result<(tempfile::TempDir, Layered), std::io::Error> {
    let dir = tempfile::tempdir()?;
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generate");
    let recipes = dir.path().join("proj/tools/maps/recipes");
    std::fs::create_dir_all(&recipes)?;
    for entry in std::fs::read_dir(fixture.join("tools/maps/recipes"))? {
        let entry = entry?;
        std::fs::copy(entry.path(), recipes.join(entry.file_name()))?;
    }
    std::fs::create_dir_all(dir.path().join("proj/.theos"))?;
    std::fs::write(dir.path().join("settings.toml"), user)?;
    std::fs::write(dir.path().join("proj/.theos/settings.toml"), project)?;
    let layered = load(Some(dir.path()), Some(&dir.path().join("proj")))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok((dir, layered))
}

fn parts() -> Vec<String> {
    vec!["maps".to_string()]
}

fn fake_process_user_file() -> String {
    format!(
        "[generators.proc]\nadapter = \"process\"\ncommand = ['{}', 'ok']\nproduces = [\"map\"]\n",
        theos_gen_protocol::fake_generator_path().display()
    )
}

fn fake_builtin(name: &str) {
    register_fake(
        name,
        FakeGenerator {
            script: BTreeMap::new(),
            estimate: 0,
            accepts_notes: false,
            ..FakeGenerator::default()
        },
    );
}

fn find<'a>(entries: &'a [CatalogueEntry], id: &str) -> Result<&'a CatalogueEntry, String> {
    entries
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("no entry {id}"))
}

// AC: CE-29.1
#[test]
fn the_catalogue_lists_every_layer() -> TestResult {
    fake_builtin("fake-catalogue");
    let (dir, layered) = project(
        &fake_process_user_file(),
        "[generators.inproc]\nadapter = \"builtin\"\ngenerator = \"fake-catalogue\"\nproduces = [\"map\"]\n",
    )?;
    let registry = Registry::load(&layered, &parts(), &dir.path().join("proj"));
    let entries = catalogue(&registry);
    assert_eq!(
        entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
        ["maps", "proc", "inproc"]
    );
    let maps = find(&entries, "maps")?
        .describe
        .as_ref()
        .map_err(Clone::clone)?;
    assert_eq!(maps.name, "theos-maps");
    assert!(maps.recipes.iter().any(|r| r.id == "hearth-192"));
    assert!(maps.recipes.iter().any(|r| r.id == "basin-192"));
    let process = find(&entries, "proc")?
        .describe
        .as_ref()
        .map_err(Clone::clone)?;
    assert_eq!(process.name, "fake");
    assert_eq!(process.recipes.len(), 2);
    let inproc = find(&entries, "inproc")?
        .describe
        .as_ref()
        .map_err(Clone::clone)?;
    assert_eq!(inproc.name, "fake-catalogue");
    assert_eq!(inproc.recipes.len(), 1);
    assert!(registry.get("inproc").is_ok());
    Ok(())
}

// AC: CE-29.1
#[test]
fn a_broken_entry_stays_listed_with_its_error() -> TestResult {
    let (dir, layered) = project(
        "[generators.odd]\nadapter = \"nope\"\n",
        "[generators.bare]\nproduces = [\"map\"]\n",
    )?;
    let registry = Registry::load(&layered, &parts(), &dir.path().join("proj"));
    let entries = catalogue(&registry);
    assert_eq!(
        find(&entries, "odd")?
            .describe
            .as_ref()
            .err()
            .map(String::as_str),
        Some("unknown adapter nope")
    );
    assert_eq!(
        find(&entries, "bare")?
            .describe
            .as_ref()
            .err()
            .map(String::as_str),
        Some("missing `adapter`")
    );
    assert!(matches!(
        registry.get("odd").err(),
        Some(GenError::Refused(m)) if m == "unknown adapter nope"
    ));
    assert!(matches!(
        registry.get("ghost").err(),
        Some(GenError::Refused(m)) if m == "unknown generator ghost"
    ));
    Ok(())
}

fn shown(layered: &Layered, describe: bool) -> SettingsView {
    let mut shown = view(layered, &parts(), &NoStore);
    if describe {
        describe_generators(&mut shown, layered, &parts());
    }
    shown
}

fn rows(layered: &Layered) -> Vec<GeneratorRow> {
    shown(layered, true)
        .pages
        .into_iter()
        .flat_map(|p| p.rows)
        .filter_map(|r| match r {
            RowView::Generator(g) => Some(g),
            _ => None,
        })
        .collect()
}

// AC: CE-29.1
#[test]
fn the_generators_page_shows_describe_in_detail() -> TestResult {
    fake_builtin("fake-page");
    let (_dir, layered) = project(
        &fake_process_user_file(),
        "[generators.inproc]\nadapter = \"builtin\"\ngenerator = \"fake-page\"\n\
         [generators.odd]\nadapter = \"nope\"\n",
    )?;
    let rows = rows(&layered);
    let detail = |id: &str| {
        rows.iter()
            .find(|r| r.id == id)
            .and_then(|r| r.detail.clone())
    };
    assert_eq!(
        detail("inproc").as_deref(),
        Some("fake-page@1.0.0 · 1 recipe")
    );
    assert_eq!(detail("proc").as_deref(), Some("fake@1.0.0 · 2 recipes"));
    assert_eq!(detail("odd").as_deref(), Some("unknown adapter nope"));
    Ok(())
}

// AC: CE-29.1
#[test]
fn building_the_view_does_not_describe() -> TestResult {
    // The `slow` mode of the fake process generator sleeps 60 s in describe.
    let user = format!(
        "[generators.slow]\nadapter = \"process\"\ncommand = ['{}', 'slow']\n",
        theos_gen_protocol::fake_generator_path().display()
    );
    let (_dir, layered) = project(&user, "")?;
    let started = std::time::Instant::now();
    let built = shown(&layered, false);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    let detail = built
        .pages
        .iter()
        .flat_map(|p| &p.rows)
        .find_map(|r| match r {
            RowView::Generator(g) if g.id == "slow" => Some(g.detail.clone()),
            _ => None,
        });
    assert_eq!(detail, Some(None));
    Ok(())
}

// AC: CE-29.1
#[test]
fn user_layer_relative_paths_resolve_against_the_project_root() -> TestResult {
    let user = "[generators.rel]\nadapter = \"process\"\ncommand = ['tools/fake-generator', 'ok']\n\
                [generators.maps]\nrecipes = \"tools/maps/recipes\"\n";
    let (dir, layered) = project(user, "")?;
    let root = dir.path().join("proj");
    std::fs::create_dir_all(root.join("tools"))?;
    std::fs::copy(
        theos_gen_protocol::fake_generator_path(),
        root.join("tools/fake-generator"),
    )?;
    let entries = catalogue(&Registry::load(&layered, &parts(), &root));
    let maps = find(&entries, "maps")?
        .describe
        .as_ref()
        .map_err(Clone::clone)?;
    assert!(maps.recipes.iter().any(|r| r.id == "hearth-192"));
    let rel = find(&entries, "rel")?
        .describe
        .as_ref()
        .map_err(Clone::clone)?;
    assert_eq!(rel.name, "fake");
    Ok(())
}
