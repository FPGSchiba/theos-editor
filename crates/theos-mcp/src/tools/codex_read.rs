//! `codex_read`: one record with its text, links, lens and ledger.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use theos_studio::codex::{self, ReadTarget};
use theos_studio::views::codex::ReadView;

use super::run;
use crate::server::Server;

/// The parameters of `codex_read`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// The record id. Give this or `path`.
    id: Option<String>,
    /// The project-relative path of the record. Give this or `id`.
    path: Option<String>,
    /// `project` (default): the project as the human has it. `session`: this process's own
    /// session, which holds your proposals, approved or not.
    from: Option<String>,
}

/// Where `codex_read` reads from.
enum From {
    Project,
    Session,
}

impl Params {
    /// Where to read from.
    fn source(&self) -> Result<From, String> {
        match self.from.as_deref() {
            None | Some("project") => Ok(From::Project),
            Some("session") => Ok(From::Session),
            Some(other) => Err(format!(
                "invalid: `from` is `{other}`; use `project` or `session`"
            )),
        }
    }

    /// What to read; exactly one of `id` and `path` must be given.
    fn target(self) -> Result<ReadTarget, String> {
        match (self.id, self.path) {
            (Some(id), None) => Ok(ReadTarget::Id(id)),
            (None, Some(path)) => Ok(ReadTarget::Path(path)),
            _ => Err("give exactly one of `id` and `path`".to_owned()),
        }
    }
}

#[tool_router(router = codex_read_router, vis = "pub(super)")]
impl Server {
    /// One record in full.
    #[tool(
        name = "codex_read",
        input_schema = super::input_schema::<Params>(),
        description = concat!("Read one record by id or path (from the project, or with `from: \"session\"` as this session's worktree holds it): its full text, links, backlinks, children, findings, effective lens with beliefs and, for a truth, its reveal ledger. ", marks_note!(), " ", read_only_note!()),
        annotations(read_only_hint = true)
    )]
    fn codex_read(&self, Parameters(params): Parameters<Params>) -> Result<Json<ReadView>, String> {
        let source = params.source()?;
        let target = params.target()?;
        match source {
            From::Project => run(self, |ws| codex::read(ws, &target)),
            From::Session => {
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                state
                    .with_open_session(|ws| codex::read(ws, &target))
                    .map(Json)
            }
        }
    }
}
