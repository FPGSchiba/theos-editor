//! `script_propose`: a structured script proposed as one review entry.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, tool, tool_router};
use theos_studio::propose::propose;
use theos_studio::propose::script::{ScriptRequest, script_steps};
use theos_studio::views::propose::ProposedView;

use super::proposing::{client_name, proposing};
use crate::server::Server;

#[tool_router(router = script_propose_router, vis = "pub(super)")]
impl Server {
    /// A script as beats, written by the beat renderer, proposed as one entry.
    #[tool(
        name = "script_propose",
        input_schema = super::input_schema::<ScriptRequest>(),
        description = concat!("Propose a script: a summary, title, the places it is set in and its beats (name, place, who is present, who speaks, what it reveals, the moment, text). The beats are written in the project's syntax for you; give an existing script's `id` to replace it. It lands in review like `codex_propose`, with the same refusals. ", marks_note!())
    )]
    fn script_propose(
        &self,
        Parameters(request): Parameters<ScriptRequest>,
        RequestContext { peer, .. }: RequestContext<RoleServer>,
    ) -> Result<Json<ProposedView>, String> {
        proposing(self, &client_name(&peer), |session, git| {
            let steps = script_steps(session, &request)?;
            propose(session, git, "script_propose", &steps)
        })
    }
}
