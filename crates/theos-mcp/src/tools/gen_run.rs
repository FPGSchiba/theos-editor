//! `gen_run`: a generator run started in the session's name, one at a time.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, tool, tool_router};
use schemars::JsonSchema;
use serde::Serialize;
use theos_studio::generate::Registry;
use theos_studio::generate::run::SeedState;
use theos_studio::propose::generate::{GenRunRequest, run_propose};
use theos_studio::propose::{ProposeError, ensure_active};

use super::proposing::{client_name, refused};
use crate::server::Server;

/// The result of `gen_run`: the run and its seeds, all queued when it started.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    /// The run id, for `gen_runs` and `gen_pick`.
    run: String,
    /// The seeds in the order given.
    seeds: Vec<QueuedSeed>,
}

/// One seed of a started run.
#[derive(Debug, Serialize, JsonSchema)]
pub struct QueuedSeed {
    /// The seed.
    seed: u64,
    /// `queued`.
    state: SeedState,
}

#[tool_router(router = gen_run_router, vis = "pub(super)")]
impl Server {
    /// A run of a generator over seeds, for a map or concept record, owned by the session.
    #[tool(
        name = "gen_run",
        input_schema = super::input_schema::<GenRunRequest>(),
        description = "Start a generator run for a map or concept record: the generator and recipe (from `gen_catalogue`), one to 64 distinct seeds, the recipe's inputs, the parent record and optionally `from`, a version of the parent to start from (for a child map, a map whose recipe has a `feature` input, a version of the parent map, which the kept version records as `frame.parent`). The parent, `from` and the parent's open notes are read in this session's worktree. It returns at once with the run id and the seeds as queued; follow the run with `gen_runs` and keep a seed with `gen_pick`. It writes no record, but acts in the session's name: the session opens on the first call, and a paused or closed session is refused. One run per session at a time: while the session's run has queued or running seeds, the error text starts with `busy` and the run id; other refusals start with `invalid`, `paused` or `closed`."
    )]
    fn gen_run(
        &self,
        Parameters(request): Parameters<GenRunRequest>,
        RequestContext { peer, .. }: RequestContext<RoleServer>,
    ) -> Result<Json<Output>, String> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // A session the human closed from outside answers `closed` (and its run stops) before a
        // live run of it could answer `busy`.
        let closed = state
            .agent()
            .open_session()
            .is_ok_and(|session| matches!(ensure_active(session), Err(ProposeError::Closed)));
        if closed {
            return Err(refused(&mut state, &ProposeError::Closed));
        }
        if let Some(run) = state.busy_run() {
            return Err(format!(
                "busy: {run} still has queued or running seeds; wait for it with `gen_runs`"
            ));
        }
        // A live run of a session the human closed is not this session's: it stops here, before
        // the new run starts and replaces it.
        state.stop_stale_run();
        let registry = state.with(|workspace| Registry::for_workspace(workspace))?;
        let started = state.with_session(&client_name(&peer), |session, _| {
            Ok(run_propose(session, &registry, &request))
        })?;
        let run = started.map_err(|error| refused(&mut state, &error))?;
        let output = Output {
            run: run.id().to_owned(),
            seeds: request
                .seeds
                .iter()
                .map(|&seed| QueuedSeed {
                    seed,
                    state: SeedState::Queued,
                })
                .collect(),
        };
        state.set_run(run);
        Ok(Json(output))
    }
}
