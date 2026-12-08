//! `gen_run` (P09 §5.10): a run that reads its parent, `from` and notes in the session's worktree
//! and runs in the main checkout's runs folder, owned by the session.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};
use theos_content::Index;

use crate::generate::request::{RunRequest, prepare, read_by_id};
use crate::generate::run::{Owner, RunFolder, RunHandle, start};
use crate::generate::{GenError, Registry};
use crate::propose::ProposeError;
use crate::propose::run::ensure_active;
use crate::session::Session;
use crate::user_settings;

/// A run request as an agent sends it.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GenRunRequest {
    /// The generator id, as `gen_catalogue` lists it.
    pub generator: String,
    /// The recipe id.
    pub recipe: String,
    /// The seeds: one to 64 distinct non-negative integers.
    pub seeds: Vec<u64>,
    /// The recipe's inputs; a missing input takes its default.
    #[serde(default)]
    pub inputs: Map<String, Value>,
    /// The `map` or `concept` record the run is for.
    pub parent: String,
    /// A version of the parent to start from; for a child map (a recipe with a `feature` input)
    /// a version of the parent map.
    pub from: Option<String>,
}

/// Starts the run of `request` for the session with the generators of `registry` and returns at
/// once. The request is checked against the session's worktree (its index synced first); the
/// run folder is in the runs folder of the project root, and `owner.by` is the session id.
///
/// # Errors
/// [`ProposeError::Paused`] and [`ProposeError::Closed`] from the registry, as for a proposal;
/// [`ProposeError::Generate`] for a parent that is no map or concept of the worktree, a request
/// the generator layer refuses or a run that cannot start; the errors of the session's workspace
/// and of the user settings.
pub fn run_propose(
    session: &mut Session,
    registry: &Registry,
    request: &GenRunRequest,
) -> Result<RunHandle, ProposeError> {
    ensure_active(session)?;
    let binaries = user_settings::binaries_root()?;
    let workspace = session.workspace()?;
    workspace.write(Index::sync)?;
    let (_, kind) = read_by_id(workspace, &request.parent)?;
    if kind != "map" && kind != "concept" {
        return Err(GenError::Refused(format!(
            "{} is a {kind}; a run is for a map or a concept",
            request.parent
        ))
        .into());
    }
    let prepared = prepare(
        registry,
        workspace,
        binaries.as_deref(),
        &RunRequest {
            generator: request.generator.clone(),
            recipe: request.recipe.clone(),
            seeds: request.seeds.clone(),
            inputs: request.inputs.clone(),
            parent: Some(request.parent.clone()),
            from: request.from.clone(),
        },
    )?;
    let folder = RunFolder::Cache {
        project_root: session.project_root().to_path_buf(),
    };
    let owner = Owner::Session(session.id().to_owned());
    Ok(start(registry, prepared, owner, folder)?)
}
