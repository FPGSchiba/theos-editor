//! `note_resolve`: an open note resolved by a version or dropped, one review entry.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, tool, tool_router};
use theos_studio::propose::generate::{NoteResolveRequest, note_resolve_propose};
use theos_studio::views::propose::ProposedView;

use super::proposing::{client_name, proposing};
use crate::server::Server;

#[tool_router(router = note_resolve_router, vis = "pub(super)")]
impl Server {
    /// An open note closed, proposed for review.
    #[tool(
        name = "note_resolve",
        input_schema = super::input_schema::<NoteResolveRequest>(),
        description = concat!("Propose closing an open note of a map or concept record: the record, the note (`n4`), and exactly one of `resolved_by` (a version of the record) or `dropped: true`, and a summary. Only the note's state changes. It lands in review like `codex_propose`, with the same refusals; giving both or neither starts with `invalid`. The session opens on the first call. ", marks_note!())
    )]
    fn note_resolve(
        &self,
        Parameters(request): Parameters<NoteResolveRequest>,
        RequestContext { peer, .. }: RequestContext<RoleServer>,
    ) -> Result<Json<ProposedView>, String> {
        proposing(self, &client_name(&peer), |session, git| {
            note_resolve_propose(session, git, &request)
        })
    }
}
