//! The fake built-in generator (P09 §5.13, CE-29.7): scripted per seed, registered by name in a
//! process-wide registry that the `builtin` adapter reads when it builds a generator (ledger
//! ruling R-pre1b).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Map, json};
use theos_gen_protocol::{Description, Frame, Manifest, PROTOCOL, Recipe};

use crate::generate::{Cancel, GenError, Generator, RunEvent, SeedJob};

/// What the fake does for one seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FakeSeed {
    /// Writes `s<seed>-image.png` and returns its manifest.
    Ok,
    /// Panics.
    Panic,
    /// Fails with this message.
    Fail(String),
    /// Reports `steps` progress events about 20 ms apart, stopping at a set cancel before each,
    /// then does what [`FakeSeed::Ok`] does.
    Slow {
        /// The number of steps.
        steps: u32,
    },
}

/// A scripted generator; seeds the script does not name are [`FakeSeed::Ok`].
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeGenerator {
    /// What each seed does.
    pub script: BTreeMap<u64, FakeSeed>,
    /// The memory estimate of every seed, in bytes.
    pub estimate: u64,
    /// What `describe` says about notes.
    pub accepts_notes: bool,
    /// The recipes `describe` lists; empty means one recipe `plain` without inputs.
    pub recipes: Vec<Recipe>,
    /// The `frame.origin_m` of every manifest: `Some` makes every seed a child map.
    pub origin_m: Option<[f64; 2]>,
}

static REGISTRY: Mutex<BTreeMap<String, FakeGenerator>> = Mutex::new(BTreeMap::new());

/// Registers `fake` under `name`, replacing an earlier one; the `builtin` adapter then builds it
/// for `generator = "<name>"`. Tests pick names of their own, as they share the process.
pub(crate) fn register_fake(name: &str, fake: FakeGenerator) {
    REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(name.to_owned(), fake);
}

/// The fake registered under `name`, as a generator.
pub(crate) fn registered_fake(name: &str) -> Option<NamedFake> {
    let fake = REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(name)
        .cloned()?;
    Some(NamedFake {
        name: name.to_owned(),
        fake,
    })
}

/// A registered fake with its name.
#[derive(Debug, Clone)]
pub(crate) struct NamedFake {
    name: String,
    fake: FakeGenerator,
}

impl NamedFake {
    fn manifest(&self, job: &SeedJob, out: &Path) -> Result<Manifest, GenError> {
        let image = format!("s{}-image.png", job.seed);
        let path = out.join(&image);
        std::fs::write(&path, format!("fake image of seed {}\n", job.seed))
            .map_err(|source| GenError::Io { path, source })?;
        let notes: Vec<&str> = job.notes.iter().map(|n| n.id.as_str()).collect();
        let mut results = Map::new();
        results.insert("seed".into(), json!(job.seed));
        results.insert(
            "thread".into(),
            json!(format!("{:?}", std::thread::current().id())),
        );
        results.insert("notes".into(), json!(notes.join(",")));
        Ok(Manifest {
            protocol: PROTOCOL,
            generator: format!("{}@1.0.0", self.name),
            recipe: job.recipe.clone(),
            seed: job.seed,
            inputs: job.inputs.clone(),
            outputs: BTreeMap::from([("image".to_owned(), image)]),
            results,
            frame: Some(Frame {
                size_m: [1000.0, 1000.0],
                origin_m: self.fake.origin_m,
                levels: None,
            }),
            rest: Map::new(),
        })
    }
}

impl Generator for NamedFake {
    fn describe(&self) -> Result<Description, GenError> {
        Ok(Description {
            protocol: PROTOCOL,
            name: self.name.clone(),
            version: "1.0.0".into(),
            produces: vec!["map".into()],
            accepts_notes: self.fake.accepts_notes,
            recipes: if self.fake.recipes.is_empty() {
                vec![Recipe {
                    id: "plain".into(),
                    title: "Plain (synthetic fake)".into(),
                    inputs: BTreeMap::new(),
                    seeded: true,
                }]
            } else {
                self.fake.recipes.clone()
            },
        })
    }

    fn run(
        &self,
        job: &SeedJob,
        out: &Path,
        events: &mut dyn FnMut(RunEvent),
        cancel: &Cancel,
    ) -> Result<Manifest, GenError> {
        match self.fake.script.get(&job.seed).unwrap_or(&FakeSeed::Ok) {
            FakeSeed::Ok => {}
            FakeSeed::Panic => panic!("the fake generator panics on seed {}", job.seed),
            FakeSeed::Fail(message) => return Err(GenError::Failed(message.clone())),
            FakeSeed::Slow { steps } => {
                for done in 0..*steps {
                    if cancel.is_cancelled() {
                        return Err(GenError::Cancelled);
                    }
                    events(RunEvent::Progress {
                        stage: "work".into(),
                        done,
                        total: *steps,
                    });
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
        events(RunEvent::Progress {
            stage: "image".into(),
            done: 0,
            total: 1,
        });
        events(RunEvent::Log(format!("fake seed {}", job.seed)));
        self.manifest(job, out)
    }

    fn memory_estimate(&self, _job: &SeedJob) -> Result<Option<u64>, GenError> {
        Ok(Some(self.fake.estimate))
    }
}
