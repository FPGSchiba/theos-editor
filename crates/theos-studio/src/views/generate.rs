//! The JSON views of the generator layer (P09 §5.10): the catalogue and the runs, shared by the
//! MCP tools `gen_catalogue` and `gen_runs`. Every key is always present; an absent value is
//! `null`.

use std::collections::BTreeMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::codex::RecordRef;
use crate::generate::CatalogueEntry;
use crate::generate::run::{Kept, RunFile, SeedFile, SeedState, runs_folder};

/// Every generator of the project.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct CatalogueView {
    /// One element per generator, in the order of the settings.
    pub generators: Vec<GeneratorView>,
}

/// One generator.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct GeneratorView {
    /// The id, the table name.
    pub id: String,
    /// The adapter; empty when the table names none.
    pub adapter: String,
    /// What the table says it produces.
    pub produces: Vec<String>,
    /// What the generator reports about itself (name, version, recipes with their inputs);
    /// `null` when `error` is set.
    pub describe: Option<Value>,
    /// Why the generator could not be built or described; `null` when it can.
    pub error: Option<String>,
}

impl CatalogueView {
    /// The view of `entries`.
    #[must_use]
    pub fn new(entries: &[CatalogueEntry]) -> CatalogueView {
        CatalogueView {
            generators: entries
                .iter()
                .map(|entry| {
                    let (describe, error) = match &entry.describe {
                        Ok(description) => match serde_json::to_value(description) {
                            Ok(value) => (Some(value), None),
                            Err(e) => (None, Some(e.to_string())),
                        },
                        Err(message) => (None, Some(message.clone())),
                    };
                    GeneratorView {
                        id: entry.id.clone(),
                        adapter: entry.adapter.clone(),
                        produces: entry.produces.clone(),
                        describe,
                        error,
                    }
                })
                .collect(),
        }
    }
}

/// The runs of a project, newest first.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct RunListView {
    /// One element per run.
    pub runs: Vec<RunSummaryView>,
}

/// One run in the list: its seeds' states only.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct RunSummaryView {
    /// The run id.
    pub id: String,
    /// The generator id.
    pub generator: String,
    /// The recipe id.
    pub recipe: String,
    /// The parent record, when the run has one.
    pub parent: Option<RecordRef>,
    /// `human`, `cli` or a session id.
    pub owner: String,
    /// When the run started, RFC 3339 in UTC.
    pub started: String,
    /// The seeds and their states.
    pub seeds: Vec<SeedStateView>,
}

/// A seed and its state.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SeedStateView {
    /// The seed.
    pub seed: u64,
    /// `queued`, `running`, `done`, `failed`, `cancelled`, `refused` or `abandoned`.
    pub state: SeedState,
}

impl RunSummaryView {
    /// The line of `run`; `parent` is its parent record, looked up by the caller.
    #[must_use]
    pub fn new(run: &RunFile, parent: Option<RecordRef>) -> RunSummaryView {
        RunSummaryView {
            id: run.id.clone(),
            generator: run.generator.clone(),
            recipe: run.recipe.clone(),
            parent,
            owner: String::from(run.owner.by.clone()),
            started: run.owner.started.clone(),
            seeds: run
                .seeds
                .iter()
                .map(|seed| SeedStateView {
                    seed: seed.seed,
                    state: seed.state,
                })
                .collect(),
        }
    }
}

/// One run in full.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct RunView {
    /// The run id.
    pub id: String,
    /// The generator id.
    pub generator: String,
    /// The recipe id.
    pub recipe: String,
    /// The parent record, when the run has one.
    pub parent: Option<RecordRef>,
    /// The version the run started from.
    pub from: Option<String>,
    /// The checked and completed inputs.
    pub inputs: Map<String, Value>,
    /// The ids of the notes sent.
    pub notes: Vec<String>,
    /// `human`, `cli` or a session id.
    pub owner: String,
    /// When the run started, RFC 3339 in UTC.
    pub started: String,
    /// Whether no seed is `queued` or `running` any more.
    pub finished: bool,
    /// The seeds, in the order of the request.
    pub seeds: Vec<SeedView>,
}

/// One seed in full.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SeedView {
    /// The seed.
    pub seed: u64,
    /// `queued`, `running`, `done`, `failed`, `cancelled`, `refused` or `abandoned`.
    pub state: SeedState,
    /// The stage of a running seed.
    pub stage: Option<String>,
    /// Steps done of a running seed.
    pub done: Option<u32>,
    /// Steps in all of a running seed.
    pub total: Option<u32>,
    /// The manifest's results, once done.
    pub results: Map<String, Value>,
    /// The `pass` of the results, when the generator says one.
    pub pass: Option<bool>,
    /// Why the seed failed, was refused or abandoned.
    pub message: Option<String>,
    /// Output role to absolute path, once done.
    pub outputs: BTreeMap<String, String>,
    /// The keeps of the seed, each with the review state of an agent pick.
    pub kept: Vec<Kept>,
}

impl RunView {
    /// The view of `run`, a run of the project at `project_root`; `parent` is its parent record,
    /// looked up by the caller, and `review` maps a review entry id to its state word, so a pick
    /// shows as pending, approved or rejected. Output paths are absolute.
    #[must_use]
    pub fn new(
        run: &RunFile,
        project_root: &Path,
        parent: Option<RecordRef>,
        review: &BTreeMap<String, String>,
    ) -> RunView {
        let folder = runs_folder(project_root).join(&run.id);
        RunView {
            id: run.id.clone(),
            generator: run.generator.clone(),
            recipe: run.recipe.clone(),
            parent,
            from: run.from.clone(),
            inputs: run.inputs.clone(),
            notes: run.notes.clone(),
            owner: String::from(run.owner.by.clone()),
            started: run.owner.started.clone(),
            finished: !run.seeds.iter().any(|seed| seed.state.is_open()),
            seeds: run
                .seeds
                .iter()
                .map(|seed| seed_view(seed, &folder, review))
                .collect(),
        }
    }
}

fn seed_view(seed: &SeedFile, folder: &Path, review: &BTreeMap<String, String>) -> SeedView {
    SeedView {
        seed: seed.seed,
        state: seed.state,
        stage: seed.progress.as_ref().map(|p| p.stage.clone()),
        done: seed.progress.as_ref().map(|p| p.done),
        total: seed.progress.as_ref().map(|p| p.total),
        results: seed.results.clone(),
        pass: seed.results.get("pass").and_then(Value::as_bool),
        message: seed.message.clone(),
        outputs: seed
            .outputs
            .iter()
            .map(|(role, relative)| {
                let absolute = folder.join(relative);
                (role.clone(), absolute.to_string_lossy().into_owned())
            })
            .collect(),
        kept: seed
            .kept
            .iter()
            .map(|keep| Kept {
                review: keep
                    .entry
                    .as_ref()
                    .and_then(|entry| review.get(entry).cloned()),
                ..keep.clone()
            })
            .collect(),
    }
}
