//! `codex_propose`: a list of steps proposed as one review entry.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, tool, tool_router};
use theos_studio::propose::{ProposalRequest, propose};
use theos_studio::views::propose::ProposedView;

use super::proposing::{client_name, proposing};
use crate::server::Server;

#[tool_router(router = codex_propose_router, vis = "pub(super)")]
impl Server {
    /// Steps proposed as one commit on the session's branch.
    #[tool(
        name = "codex_propose",
        input_schema = super::input_schema::<ProposalRequest>(),
        description = concat!("Propose changes to records: a summary (the commit's subject) and steps (create, edit, set, write, delete, rename), run in order in this session's own worktree and committed as one entry that the human reviews with `theos review`. Nothing reaches the project until the human approves it. A step that would introduce errors, touches a locked record or leaves the session's scope is refused and nothing is committed; the error text starts with `rejected`, `locked`, `out of scope`, `behind`, `invalid`, `paused` or `closed`. The session opens on the first call. ", marks_note!())
    )]
    fn codex_propose(
        &self,
        Parameters(request): Parameters<ProposalRequest>,
        RequestContext { peer, .. }: RequestContext<RoleServer>,
    ) -> Result<Json<ProposedView>, String> {
        proposing(self, &client_name(&peer), |session, git| {
            propose(session, git, "codex_propose", &request)
        })
    }
}
