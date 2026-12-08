//! The `builtin` adapter: a generator linked into this build, named by the table's `generator`.

use super::{AdapterContext, builtin_map, text};
use crate::generate::Generator;

/// Builds one built-in generator.
pub type BuiltinFn = fn(&AdapterContext<'_>) -> Result<Box<dyn Generator>, String>;

const TABLE: [(&str, BuiltinFn); 1] = [("theos-maps", builtin_map::build)];

/// The generators linked into this build, by name.
pub const BUILTINS: &[(&str, BuiltinFn)] = &TABLE;

/// The names of [`BUILTINS`].
pub const NAMES: &[&str] = &names(TABLE);

const fn names<const N: usize>(table: [(&'static str, BuiltinFn); N]) -> [&'static str; N] {
    let mut out = [""; N];
    let mut at = 0;
    while at < N {
        out[at] = table[at].0;
        at += 1;
    }
    out
}

/// Builds the built-in generator the table's `generator` names.
///
/// # Errors
/// `generator` is missing or names no generator of this build.
pub fn build(ctx: &AdapterContext<'_>) -> Result<Box<dyn Generator>, String> {
    let name = text(ctx.table, "generator")?;
    if let Some((_, build)) = BUILTINS.iter().find(|(known, _)| *known == name) {
        return build(ctx);
    }
    #[cfg(test)]
    if let Some(fake) = crate::test_support::registered_fake(name) {
        return Ok(Box::new(fake));
    }
    Err(format!("no built-in generator `{name}` in this build"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::Path;

    use serde_json::{Map, json};

    use super::*;
    use crate::generate::adapters::{ADAPTERS, table};
    use crate::generate::{Cancel, ErrorClass, GenError, RunEvent, SeedJob};
    use crate::test_support::{FakeGenerator, FakeSeed, TestResult, register_fake};

    fn adapter(name: &str) -> Option<super::super::AdapterFn> {
        ADAPTERS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
    }

    fn job(seed: u64) -> SeedJob {
        SeedJob {
            recipe: "plain".into(),
            seed,
            inputs: Map::new(),
            from: None,
            notes: Vec::new(),
            memory_budget: None,
        }
    }

    fn built(name: &str) -> Result<Box<dyn Generator>, Box<dyn std::error::Error>> {
        let table = table(&format!("adapter = \"builtin\"\ngenerator = \"{name}\"\n"))?;
        let build = adapter("builtin").ok_or("no builtin adapter")?;
        Ok(build(&AdapterContext {
            project_root: Path::new("."),
            table: &table,
            extra_recipe_dirs: &[],
        })?)
    }

    // AC: CE-29.7
    #[test]
    fn the_fake_runs_through_the_trait() -> TestResult {
        register_fake(
            "fake-trait",
            FakeGenerator {
                script: BTreeMap::from([
                    (2, FakeSeed::Fail("no luck".into())),
                    (3, FakeSeed::Panic),
                    (4, FakeSeed::Slow { steps: 50 }),
                ]),
                estimate: 1234,
                accepts_notes: true,
                ..FakeGenerator::default()
            },
        );
        let generator = built("fake-trait")?;
        let description = generator.describe()?;
        assert_eq!(description.name, "fake-trait");
        assert!(description.accepts_notes);
        assert!(description.recipes.iter().all(|r| r.seeded));
        assert_eq!(generator.memory_estimate(&job(1))?, Some(1234));

        let dir = tempfile::tempdir()?;
        let mut events = Vec::new();
        let manifest =
            generator.run(&job(1), dir.path(), &mut |e| events.push(e), &Cancel::new())?;
        assert_eq!(manifest.generator, "fake-trait@1.0.0");
        assert_eq!(manifest.outputs["image"], "s1-image.png");
        assert!(dir.path().join("s1-image.png").is_file());
        assert!(manifest.results["thread"].is_string());
        assert!(events.iter().any(|e| matches!(e, RunEvent::Log(_))));

        let failed = generator.run(&job(2), dir.path(), &mut |_| {}, &Cancel::new());
        assert!(
            matches!(&failed, Err(GenError::Failed(m)) if m == "no luck"),
            "{failed:?}"
        );

        let panicked = catch_unwind(AssertUnwindSafe(|| {
            generator.run(&job(3), dir.path(), &mut |_| {}, &Cancel::new())
        }));
        assert!(panicked.is_err());

        let cancel = Cancel::new();
        let slow_dir = tempfile::tempdir()?;
        let slow = generator.run(
            &job(4),
            slow_dir.path(),
            &mut |e| {
                if matches!(e, RunEvent::Progress { done: 2, .. }) {
                    cancel.cancel();
                }
            },
            &cancel,
        );
        assert_eq!(
            slow.map_err(|e| e.class()).err(),
            Some(ErrorClass::Cancelled)
        );
        assert_eq!(std::fs::read_dir(slow_dir.path())?.count(), 0);
        Ok(())
    }

    // AC: CE-29.7
    #[test]
    fn the_fake_records_the_notes_it_was_sent() -> TestResult {
        register_fake(
            "fake-notes",
            FakeGenerator {
                script: BTreeMap::new(),
                estimate: 0,
                accepts_notes: true,
                ..FakeGenerator::default()
            },
        );
        let generator = built("fake-notes")?;
        let mut job = job(5);
        job.notes = vec![theos_gen_protocol::Note {
            id: "n3".into(),
            about: "f04-terrain".into(),
            text: "Too much relief.".into(),
        }];
        let dir = tempfile::tempdir()?;
        let manifest = generator.run(&job, dir.path(), &mut |_| {}, &Cancel::new())?;
        assert_eq!(manifest.results["notes"], json!("n3"));
        Ok(())
    }

    #[test]
    fn an_unknown_or_missing_builtin_does_not_build() -> TestResult {
        let unknown = built("no-such-generator").err().map(|e| e.to_string());
        assert_eq!(
            unknown.as_deref(),
            Some("no built-in generator `no-such-generator` in this build")
        );
        let table = table("adapter = \"builtin\"\n")?;
        let missing = build(&AdapterContext {
            project_root: Path::new("."),
            table: &table,
            extra_recipe_dirs: &[],
        });
        assert!(missing.is_err());
        Ok(())
    }

    #[test]
    fn the_names_follow_the_table() {
        assert_eq!(NAMES, ["theos-maps"]);
        assert_eq!(NAMES.len(), BUILTINS.len());
    }
}
