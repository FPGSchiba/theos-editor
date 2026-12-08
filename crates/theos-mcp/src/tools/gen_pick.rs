//! `gen_pick`: a done seed of a run proposed as a new version, one review entry.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, tool, tool_router};
use theos_studio::propose::generate::{PickRequest, pick_propose};
use theos_studio::views::propose::ProposedView;

use super::proposing::{client_name, proposing};
use crate::server::Server;

#[tool_router(router = gen_pick_router, vis = "pub(super)")]
impl Server {
    /// A seed kept as the next version of the run's parent, proposed for review.
    #[tool(
        name = "gen_pick",
        input_schema = super::input_schema::<PickRequest>(),
        description = concat!("Propose keeping a done seed of a generator run (any owner's) as the next version of the run's parent: the run id, the seed, the parent's notes the version addresses and a summary. Its outputs are copied into the binaries folder and the version record is committed as one entry that the human reviews; `gen_runs` shows the pick with the entry's review state. Refusals are those of `codex_propose`; a seed that is not done or an address that is no note of the parent starts with `invalid`. The session opens on the first call. ", marks_note!())
    )]
    fn gen_pick(
        &self,
        Parameters(request): Parameters<PickRequest>,
        RequestContext { peer, .. }: RequestContext<RoleServer>,
    ) -> Result<Json<ProposedView>, String> {
        proposing(self, &client_name(&peer), |session, git| {
            pick_propose(session, git, &request)
        })
    }
}
