//! `gen_runs`: the runs of the project, or one run in full, optionally waiting for it to end.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use theos_studio::generate::run::{RunFile, list_runs, read_run};
use theos_studio::review::{self, ReviewPayload};
use theos_studio::views::codex::RecordRef;
use theos_studio::views::generate::{RunSummaryView, RunView};
use theos_studio::{Marks, StudioError, Workspace};

use crate::server::Server;
use crate::state::State;

/// The longest `wait_s`.
const MAX_WAIT_S: u32 = 60;

/// How often a waiting call reads `run.json` again.
const POLL: Duration = Duration::from_millis(250);

/// The parameters of `gen_runs`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// A run id; absent for the list of runs.
    run: Option<String>,
    /// Seconds to wait (0 to 60, default 0) for the run to have no queued or running seed.
    wait_s: Option<u32>,
}

/// The result of `gen_runs`: `runs` without a `run` argument, `run` with one.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    /// The runs of the project, newest first; empty when `run` was asked for.
    runs: Vec<RunSummaryView>,
    /// The run asked for, in full; `null` for the list.
    run: Option<RunView>,
}

#[tool_router(router = gen_runs_router, vis = "pub(super)")]
impl Server {
    /// The runs of the project, or one run with every seed's state, results and outputs.
    #[tool(
        name = "gen_runs",
        input_schema = super::input_schema::<Params>(),
        description = concat!("List the generator runs of the project, newest first (id, generator, recipe, parent, owner, seed states), or with `run` show that run in full: every seed's state, progress, results, `pass`, message, absolute output paths and keeps. With `wait_s` (0 to 60) it returns as soon as the run has no queued or running seed, or after `wait_s` seconds. The parent carries `never` and `locked`. ", marks_note!(), " ", read_only_note!()),
        annotations(read_only_hint = true)
    )]
    async fn gen_runs(
        &self,
        Parameters(params): Parameters<Params>,
    ) -> Result<Json<Output>, String> {
        let wait = params.wait_s.unwrap_or(0);
        if wait > MAX_WAIT_S {
            return Err(format!(
                "invalid: wait_s is {wait}; use a number from 0 to {MAX_WAIT_S}"
            ));
        }
        let root = self.guard().root()?;
        let Some(id) = params.run else {
            let runs = list_runs(&root).map_err(|e| e.to_string())?;
            return self
                .guard()
                .with(|workspace| summaries(workspace, &runs))
                .map(|runs| Json(Output { runs, run: None }));
        };
        let deadline = Instant::now() + Duration::from_secs(u64::from(wait));
        let run = loop {
            let run = read_run(&root, &id).map_err(|e| e.to_string())?;
            if !run.seeds.iter().any(|seed| seed.state.is_open()) || Instant::now() >= deadline {
                break run;
            }
            tokio::time::sleep(POLL).await;
        };
        self.view(&root, &run).map(|run| {
            Json(Output {
                runs: Vec::new(),
                run: Some(run),
            })
        })
    }
}

impl Server {
    /// The state, locked. Never held across an `.await`.
    fn guard(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The full view of `run`: its parent's marks and the review state of its picks.
    fn view(&self, root: &std::path::Path, run: &RunFile) -> Result<RunView, String> {
        let picks = run
            .seeds
            .iter()
            .any(|seed| seed.kept.iter().any(|keep| keep.entry.is_some()));
        let mut state = self.guard();
        let parent = state.with(|workspace| parent_ref(workspace, run.parent.as_deref()))?;
        // A queue that cannot be read leaves the picks without a review state.
        let review = if picks {
            state
                .with_review(|workspace, git, _| {
                    Ok(review::list(workspace, git)
                        .map(|payloads| entry_states(&payloads))
                        .unwrap_or_default())
                })
                .unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        Ok(RunView::new(run, root, parent, &review))
    }
}

/// The list lines of `runs`, with their parents.
fn summaries(workspace: &Workspace, runs: &[RunFile]) -> Result<Vec<RunSummaryView>, StudioError> {
    let marks = Marks::load(workspace.index())?;
    let records = workspace.index().records()?;
    Ok(runs
        .iter()
        .map(|run| {
            let parent = run.parent.as_deref().map(|id| {
                records.iter().find(|summary| summary.id == id).map_or_else(
                    || RecordRef::missing(id),
                    |summary| RecordRef::from_summary(summary, &marks),
                )
            });
            RunSummaryView::new(run, parent)
        })
        .collect())
}

/// The record `id` names, with its marks; a reference without a path when no record has it.
fn parent_ref(workspace: &Workspace, id: Option<&str>) -> Result<Option<RecordRef>, StudioError> {
    let Some(id) = id else {
        return Ok(None);
    };
    let marks = Marks::load(workspace.index())?;
    let records = workspace.index().records()?;
    Ok(Some(
        records.iter().find(|summary| summary.id == id).map_or_else(
            || RecordRef::missing(id),
            |summary| RecordRef::from_summary(summary, &marks),
        ),
    ))
}

/// Review entry id to the word of its state.
fn entry_states(payloads: &[ReviewPayload]) -> BTreeMap<String, String> {
    payloads
        .iter()
        .filter_map(|payload| match payload {
            ReviewPayload::Content(entry) => {
                Some((entry.id.clone(), entry.state.word().to_owned()))
            }
            _ => None,
        })
        .collect()
}
