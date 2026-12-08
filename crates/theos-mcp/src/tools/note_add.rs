//! `note_add`: a note added to a map or concept record, one review entry.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, tool, tool_router};
use theos_studio::propose::generate::{NoteAddRequest, note_add_propose};
use theos_studio::views::propose::ProposedView;

use super::proposing::{client_name, proposing};
use crate::server::Server;

#[tool_router(router = note_add_router, vis = "pub(super)")]
impl Server {
    /// A new open note at the end of the record's notes, proposed for review.
    #[tool(
        name = "note_add",
        input_schema = super::input_schema::<NoteAddRequest>(),
        description = concat!("Propose a note on a map or concept record: the record, the note's text, optionally the version it is about, and a summary. The note takes the next number (`n<k>`), is open, and is written at the end of the record's `## Notes` section in the project's syntax for you; generators that accept notes get the open ones with their next run. It lands in review like `codex_propose`, with the same refusals. The session opens on the first call. ", marks_note!())
    )]
    fn note_add(
        &self,
        Parameters(request): Parameters<NoteAddRequest>,
        RequestContext { peer, .. }: RequestContext<RoleServer>,
    ) -> Result<Json<ProposedView>, String> {
        proposing(self, &client_name(&peer), |session, git| {
            note_add_propose(session, git, &request)
        })
    }
}
