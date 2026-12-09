//! The tools: one module each, registered in [`router`], and the shared [`run`] path.

/// The sentence every record-returning tool ends its description with. A macro, because
/// `concat!` takes literals and not constants.
macro_rules! marks_note {
    () => {
        "Records carry `never` (a truth Claude must never confirm) and `locked` (reasons it cannot be changed over MCP)."
    };
}

/// The sentence every read tool description ends with: changes go through the propose tools.
macro_rules! read_only_note {
    () => {
        "This tool only reads; changes go through the propose tools, which land in review."
    };
}

mod codex_graph;
mod codex_list;
mod codex_propose;
mod codex_read;
mod codex_search;
mod gen_catalogue;
mod gen_pick;
mod gen_run;
mod gen_runs;
mod ledger_check;
mod note_add;
mod note_resolve;
mod project_info;
mod proposing;
mod review_list;
mod script_propose;
mod session_open;

use std::sync::Arc;

use rmcp::handler::server::common::schema_for_input;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Json;
use rmcp::model::JsonObject;
use schemars::JsonSchema;
use serde::Serialize;
use theos_studio::{StudioError, Workspace};

use crate::server::Server;

/// Every tool. A new tool is one module and one `+` here.
pub fn router() -> ToolRouter<Server> {
    Server::project_info_router()
        + Server::codex_search_router()
        + Server::codex_read_router()
        + Server::codex_list_router()
        + Server::codex_graph_router()
        + Server::ledger_check_router()
        + Server::session_open_router()
        + Server::codex_propose_router()
        + Server::script_propose_router()
        + Server::review_list_router()
        + Server::gen_catalogue_router()
        + Server::gen_runs_router()
        + Server::gen_run_router()
        + Server::gen_pick_router()
        + Server::note_add_router()
        + Server::note_resolve_router()
}

/// The input schema of a tool whose parameters are `T`. The derived schema of a plain struct
/// is always valid, so an invalid one cannot reach a client; it would show there as an empty
/// schema, which the `tools/list` test (`tests/mcp/project_info.rs`) rejects: it checks that
/// every tool's input schema is an object schema with the expected properties.
pub fn input_schema<T: JsonSchema + std::any::Any>() -> Arc<JsonObject> {
    schema_for_input::<T>().unwrap_or_default()
}

/// The names of all tools.
pub fn names() -> Vec<String> {
    router()
        .list_all()
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect()
}

/// The path every tool takes: lock the state, sync the index, run `f`, report an error as
/// text. The lock is never held across an `.await`; a tool is synchronous.
///
/// # Errors
/// The `report` of the error; rmcp turns an `Err(String)` into a result with `isError: true`.
pub fn run<T: Serialize>(
    server: &Server,
    f: impl FnOnce(&mut Workspace) -> Result<T, StudioError>,
) -> Result<Json<T>, String> {
    let mut state = server
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.with(f).map(Json)
}
