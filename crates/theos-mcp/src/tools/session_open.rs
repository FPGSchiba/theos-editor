//! `session_open`: opens this process's session, with a brief and a scope.

use std::collections::BTreeMap;

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::proposing::client_name;
use crate::server::Server;

/// The parameters of `session_open`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// What the session is for; the human sees it in `theos session list`.
    brief: Option<String>,
    /// Project-relative folders a proposal may touch; empty or absent for any.
    scope: Option<Vec<String>>,
}

/// The session of this process.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SessionOpened {
    /// The session id, `s-0004`.
    id: String,
    /// The session's branch, `agent/<id>`.
    branch: String,
    /// What the session is for.
    brief: String,
    /// The folders a proposal may touch; empty for any.
    scope: Vec<String>,
    /// When it opened, as RFC 3339 UTC.
    opened_at: String,
    /// The reserved id blocks per prefix, as inclusive `[first, last]` pairs: the numbers a
    /// created record of that prefix may take.
    ids: BTreeMap<String, Vec<[u64; 2]>>,
    /// Set when the process already had a session: brief and scope are set once.
    note: Option<String>,
}

#[tool_router(router = session_open_router, vis = "pub(super)")]
impl Server {
    /// Opens the session of this process, or returns it unchanged.
    #[tool(
        name = "session_open",
        input_schema = super::input_schema::<Params>(),
        description = "Open this process's session: its own branch and worktree, from which proposals are made. Optional: the first propose call opens one too. Brief and scope are set once; a second call returns the session unchanged. Only the human can pause, resume or close a session."
    )]
    fn session_open(
        &self,
        Parameters(params): Parameters<Params>,
        RequestContext { peer, .. }: RequestContext<RoleServer>,
    ) -> Result<Json<SessionOpened>, String> {
        let client = client_name(&peer);
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = state.root()?;
        let brief = params.brief.unwrap_or_default();
        let scope = params.scope.unwrap_or_default();
        let agent = state.agent();
        let existed = agent.is_open();
        let (session, _) = agent.session(&root, &client, &brief, &scope)?;
        let file = &session.file;
        Ok(Json(SessionOpened {
            id: file.id.clone(),
            branch: file.branch.clone(),
            brief: file.brief.clone(),
            scope: file.scope.clone(),
            opened_at: file.opened_at.clone(),
            ids: file.ids.clone(),
            note: existed.then(|| {
                "this process already had a session; brief and scope are set once".to_owned()
            }),
        }))
    }
}
