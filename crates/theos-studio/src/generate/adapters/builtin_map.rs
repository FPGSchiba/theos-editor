//! The `theos-maps` built-in: runs `theos_maps` in-process and maps its description, manifest
//! and errors onto the protocol's (P09 §5.4).
//!
//! The recipe folders are the table's `recipes` folder (relative to the project root) when it
//! exists, then the context's extra folders; later folders win by recipe id.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Map, Value};
use theos_gen_protocol::process::Cancel;
use theos_gen_protocol::{Description, Frame, InputDecl, Level, Manifest, PROTOCOL, Recipe};
use theos_maps::{CancelToken, Progress, RunError, RunManifest, RunOptions, RunRequest};

use super::{AdapterContext, resolve};
use crate::generate::{GenError, Generator, RunEvent, SeedJob};

/// How often the run's helper thread looks at the run's [`Cancel`].
const CANCEL_POLL: Duration = Duration::from_millis(50);

/// Builds the map generator from the table's `recipes` folder and the context's extra folders.
///
/// # Errors
/// `recipes` is set but is not text.
pub fn build(ctx: &AdapterContext<'_>) -> Result<Box<dyn Generator>, String> {
    let mut recipe_dirs = Vec::new();
    if let Some(item) = ctx.table.get("recipes") {
        let folder = item
            .as_str()
            .ok_or("`recipes` must be the text of a folder")?;
        let folder = resolve(ctx.project_root, Path::new(folder));
        if folder.is_dir() {
            recipe_dirs.push(folder);
        }
    }
    recipe_dirs.extend(ctx.extra_recipe_dirs.iter().cloned());
    Ok(Box::new(MapGenerator { recipe_dirs }))
}

/// The `theos-maps` generator over its recipe folders.
struct MapGenerator {
    recipe_dirs: Vec<PathBuf>,
}

impl Generator for MapGenerator {
    fn describe(&self) -> Result<Description, GenError> {
        let described =
            theos_maps::describe(&self.recipe_dirs).map_err(|e| GenError::Failed(e.to_string()))?;
        for problem in &described.problems {
            tracing::warn!(
                file = %problem.file.display(),
                message = %problem.message,
                "a recipe of theos-maps is not offered"
            );
        }
        let recipes = described
            .recipes
            .into_iter()
            .map(|recipe| {
                Ok(Recipe {
                    inputs: inputs(&recipe.id, recipe.inputs)?,
                    id: recipe.id,
                    title: recipe.title,
                    seeded: recipe.seeded,
                })
            })
            .collect::<Result<_, GenError>>()?;
        Ok(Description {
            protocol: PROTOCOL,
            name: described.name,
            version: described.version,
            produces: described.produces,
            accepts_notes: described.accepts_notes,
            recipes,
        })
    }

    fn run(
        &self,
        job: &SeedJob,
        out: &Path,
        events: &mut dyn FnMut(RunEvent),
        cancel: &Cancel,
    ) -> Result<Manifest, GenError> {
        let request = request(job);
        mirrored(cancel, |token| {
            let mut progress = |p: &Progress| {
                events(RunEvent::Progress {
                    stage: p.stage.clone(),
                    done: p.done,
                    total: p.total,
                });
                if cancel.is_cancelled() {
                    token.cancel();
                }
            };
            theos_maps::run(&request, &self.recipe_dirs, out, &mut progress, token)
                .map(manifest)
                .map_err(|e| gen_error(&e))
        })
    }

    fn memory_estimate(&self, job: &SeedJob) -> Result<Option<u64>, GenError> {
        theos_maps::estimate_request(&request(job), &self.recipe_dirs)
            .map(|estimate| Some(estimate.bytes))
            .map_err(|e| gen_error(&e))
    }
}

/// The recipe's input declarations as the protocol reads them.
fn inputs(recipe: &str, raw: Map<String, Value>) -> Result<BTreeMap<String, InputDecl>, GenError> {
    raw.into_iter()
        .map(|(name, decl)| match serde_json::from_value(decl) {
            Ok(decl) => Ok((name, decl)),
            Err(e) => Err(GenError::Failed(format!(
                "recipe `{recipe}` declares input `{name}` in a shape the protocol does not read: {e}"
            ))),
        })
        .collect()
}

/// The `theos_maps` request of a seed.
fn request(job: &SeedJob) -> RunRequest {
    RunRequest {
        recipe: job.recipe.clone(),
        seed: job.seed,
        inputs: job.inputs.clone(),
        from: job.from.clone(),
        notes: job
            .notes
            .iter()
            .map(|n| theos_maps::Note {
                id: n.id.clone(),
                about: n.about.clone(),
                text: n.text.clone(),
            })
            .collect(),
        options: RunOptions {
            memory_budget: job.memory_budget,
        },
    }
}

/// Runs `work` with a [`CancelToken`] that is cancelled once `cancel` is set: a helper thread
/// looks every [`CANCEL_POLL`] and ends when `work` returns or unwinds.
fn mirrored<T>(cancel: &Cancel, work: impl FnOnce(&CancelToken) -> T) -> T {
    let token = CancelToken::new();
    if cancel.is_cancelled() {
        token.cancel();
    }
    let (finished, wait) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let watched = token.clone();
        scope.spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) = wait.recv_timeout(CANCEL_POLL) {
                if cancel.is_cancelled() {
                    watched.cancel();
                    return;
                }
            }
        });
        let result = work(&token);
        drop(finished);
        result
    })
}

/// The protocol manifest of a run: the fields one to one, `protocol` added, `timing` in `rest`.
fn manifest(run: RunManifest) -> Manifest {
    let timing: Map<String, Value> = run
        .timing
        .into_iter()
        .map(|(stage, seconds)| (stage, Value::from(seconds)))
        .collect();
    let mut rest = Map::new();
    rest.insert("timing".into(), Value::Object(timing));
    Manifest {
        protocol: PROTOCOL,
        generator: run.generator,
        recipe: run.recipe,
        seed: run.seed,
        inputs: run.inputs,
        outputs: run.outputs,
        results: run.results,
        frame: Some(Frame {
            size_m: run.frame.size_m,
            origin_m: run.frame.origin_m,
            levels: run.frame.levels.map(|levels| {
                levels
                    .into_iter()
                    .map(|l| Level {
                        id: l.id,
                        elevation_m: l.elevation_m,
                    })
                    .collect()
            }),
        }),
        rest,
    }
}

/// A run error by its variant (P09 §5.4). The match names every variant, so a variant added
/// later fails to compile here until it is mapped.
fn gen_error(error: &RunError) -> GenError {
    match error {
        RunError::Recipe(_)
        | RunError::Child(_)
        | RunError::OverBudget { .. }
        | RunError::OutputExists { .. } => GenError::Refused(error.to_string()),
        RunError::Cancelled => GenError::Cancelled,
        RunError::StageFailed { .. }
        | RunError::StagePanicked { .. }
        | RunError::FindingFailed { .. }
        | RunError::NonFinite { .. }
        | RunError::NonFiniteValue { .. }
        | RunError::NonFiniteMetric { .. }
        | RunError::Io { .. }
        | RunError::Format(_)
        | RunError::Render { .. }
        | RunError::Output { .. } => GenError::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::Map;
    use theos_maps::RunError;
    use theos_maps::child::ChildError;
    use theos_maps::recipe::RecipeError;

    use super::*;
    use crate::generate::adapters::table;
    use crate::generate::{Cancel, ErrorClass, GenError, RunEvent, SeedJob};
    use crate::test_support::TestResult;

    fn map_generator(root: &Path) -> Result<Box<dyn Generator>, Box<dyn std::error::Error>> {
        let table =
            table("adapter = \"builtin\"\ngenerator = \"theos-maps\"\nrecipes = \"recipes\"\n")?;
        Ok(super::super::builtin::build(&AdapterContext {
            project_root: root,
            table: &table,
            extra_recipe_dirs: &[],
        })?)
    }

    fn job(recipe: &str) -> SeedJob {
        SeedJob {
            recipe: recipe.into(),
            seed: 1,
            inputs: Map::new(),
            from: None,
            notes: Vec::new(),
            memory_budget: None,
        }
    }

    #[test]
    // AC: CE-29.4
    fn the_map_adapter_describes_the_builtin_recipes() -> TestResult {
        let root = tempfile::tempdir()?;
        let description = map_generator(root.path())?.describe()?;
        assert_eq!(description.name, "theos-maps");
        assert_eq!(description.version, theos_maps::VERSION);
        assert_eq!(description.protocol, theos_gen_protocol::PROTOCOL);
        assert!(description.recipes.iter().all(|r| r.seeded));
        assert!(description.recipes.iter().any(|r| r.id == "fixture-small"));
        Ok(())
    }

    /// A synthetic recipe: P08's `fixture-small` with a number and an enum input declared.
    fn knobs_recipe() -> String {
        include_str!("../../../../theos-maps/recipes/fixture-small.toml")
            .replace("id      = \"fixture-small\"", "id      = \"knobs-small\"")
            .replacen(
                "[[stage]]",
                "[inputs]\nfloor = { type = \"number\", default = 1, min = 1, max = 10, \
                 integer = true }\nseason = { type = \"enum\", values = [\"spring\", \"autumn\"], \
                 default = \"spring\" }\n\n[[stage]]",
                1,
            )
    }

    #[test]
    // AC: CE-29.4
    fn recipe_inputs_map_into_the_protocol_declarations() -> TestResult {
        let root = tempfile::tempdir()?;
        std::fs::create_dir(root.path().join("recipes"))?;
        std::fs::write(root.path().join("recipes/knobs-small.toml"), knobs_recipe())?;
        let description = map_generator(root.path())?.describe()?;
        let recipe = |id: &str| {
            description
                .recipes
                .iter()
                .find(|r| r.id == id)
                .ok_or_else(|| format!("no recipe `{id}` in {:?}", description.recipes))
        };
        let knobs = &recipe("knobs-small")?.inputs;
        assert_eq!(
            knobs.get("floor"),
            Some(&InputDecl::Number {
                default: Some(1.0),
                min: Some(1.0),
                max: Some(10.0),
                integer: true,
            })
        );
        assert_eq!(
            knobs.get("season"),
            Some(&InputDecl::Enum {
                values: vec!["spring".into(), "autumn".into()],
                default: Some("spring".into()),
            })
        );
        assert_eq!(
            recipe("market-town")?.inputs.get("feature"),
            Some(&InputDecl::Feature {
                parent_types: vec!["town".into(), "city".into()],
            })
        );
        Ok(())
    }

    #[test]
    // AC: CE-29.4
    fn the_map_adapter_estimates_a_seed_and_refuses_an_unknown_recipe() -> TestResult {
        let root = tempfile::tempdir()?;
        let generator = map_generator(root.path())?;
        let bytes = generator.memory_estimate(&job("fixture-small"))?;
        assert!(bytes.is_some_and(|b| b > 0));
        let unknown = generator.memory_estimate(&job("no-such-recipe"));
        assert_eq!(
            unknown.map_err(|e| e.class()).err(),
            Some(ErrorClass::Refused)
        );
        Ok(())
    }

    #[test]
    fn run_errors_map_by_variant() {
        let refused = [
            RunError::Recipe(RecipeError::UnknownRecipe("r".into())),
            RunError::Child(ChildError::UnknownFeature {
                id: "f".into(),
                path: PathBuf::from("p"),
            }),
            RunError::OverBudget {
                needed: 9,
                budget: 3,
                largest: "x".into(),
            },
            RunError::OutputExists {
                path: PathBuf::from("s1-base.png"),
            },
        ];
        for error in refused {
            assert_eq!(gen_error(&error).class(), ErrorClass::Refused);
        }
        assert!(matches!(
            gen_error(&RunError::Cancelled),
            GenError::Cancelled
        ));
        let panicked = gen_error(&RunError::StagePanicked {
            stage: "erosion".into(),
            message: "index out of bounds".into(),
        });
        assert!(
            matches!(&panicked, GenError::Failed(m) if m.contains("index out of bounds")),
            "{panicked:?}"
        );
        let failed = [
            RunError::FindingFailed {
                stage: "s".into(),
                message: "m".into(),
            },
            RunError::NonFinite {
                stage: "s".into(),
                layer: "h".into(),
                cell: 1,
            },
            RunError::NonFiniteValue {
                stage: "s".into(),
                layer: "h".into(),
            },
            RunError::NonFiniteMetric {
                stage: "s".into(),
                metric: "m".into(),
            },
            RunError::Io {
                path: PathBuf::from("p"),
                source: std::io::Error::other("bad"),
            },
            RunError::Render {
                render: "base".into(),
                message: "no".into(),
            },
            RunError::Output {
                role: "features".into(),
                message: "no".into(),
            },
        ];
        for error in failed {
            let message = error.to_string();
            assert!(matches!(gen_error(&error), GenError::Failed(m) if m == message));
        }
    }

    #[test]
    fn a_set_cancel_reaches_the_token_while_the_run_works() {
        let cancel = Cancel::new();
        let setter = cancel.clone();
        let started = std::time::Instant::now();
        let seen = std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(100));
                setter.cancel();
            });
            mirrored(&cancel, |token| {
                while !token.is_cancelled() {
                    if started.elapsed() > std::time::Duration::from_secs(10) {
                        return false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                true
            })
        });
        assert!(seen, "the token was never cancelled");
    }

    #[test]
    // AC: CE-29.3
    fn slow_map_adapter_run_is_cancelled_at_a_cancel_point() -> TestResult {
        let root = tempfile::tempdir()?;
        let out = tempfile::tempdir()?;
        let generator = map_generator(root.path())?;
        let cancel = Cancel::new();
        let mut progress = 0;
        let result = generator.run(
            &job("fixture-small"),
            out.path(),
            &mut |event| {
                if matches!(event, RunEvent::Progress { .. }) {
                    progress += 1;
                    cancel.cancel();
                }
            },
            &cancel,
        );
        assert!(matches!(result, Err(GenError::Cancelled)), "{result:?}");
        assert_eq!(progress, 1);
        assert_eq!(std::fs::read_dir(out.path())?.count(), 0);
        Ok(())
    }
}
