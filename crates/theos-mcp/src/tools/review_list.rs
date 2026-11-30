//! `review_list`: the review queue, with the marks of the human's workspace.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use theos_studio::review::{self, ReviewPayload};
use theos_studio::views::review::ReviewListView;
use theos_studio::{Marks, report};

use crate::server::Server;

/// The parameters of `review_list`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// `self` for this process's session, or a session id; absent for every session.
    session: Option<String>,
    /// `pending`, `approved` or `rejected`; absent for every state.
    state: Option<String>,
}

#[tool_router(router = review_list_router, vis = "pub(super)")]
impl Server {
    /// The entries of the review queue, newest first.
    #[tool(
        name = "review_list",
        input_schema = super::input_schema::<Params>(),
        description = concat!("List the review entries (proposals): id, session, commit, summary, significance, state, the note of a rejected one and the records each changed. Filter by `session` (`self` or an id) and `state`. ", marks_note!(), " ", read_only_note!()),
        annotations(read_only_hint = true)
    )]
    fn review_list(
        &self,
        Parameters(params): Parameters<Params>,
    ) -> Result<Json<ReviewListView>, String> {
        let wanted = params.state.as_deref();
        if let Some(word) = wanted
            && !["pending", "approved", "rejected"].contains(&word)
        {
            return Err(format!(
                "invalid: `state` is `{word}`; use `pending`, `approved` or `rejected`"
            ));
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state
            .with_review(|workspace, git, own| {
                let session = match params.session.as_deref() {
                    Some("self") => Some(own.unwrap_or_default()),
                    other => other,
                };
                let mut payloads = review::list(workspace, git).map_err(|e| report(&e))?;
                payloads.retain(|payload| match payload {
                    ReviewPayload::Content(entry) => {
                        session.is_none_or(|id| entry.session == id)
                            && wanted.is_none_or(|word| entry.state.word() == word)
                    }
                    _ => true,
                });
                let marks = Marks::load(workspace.index()).map_err(|e| report(&e))?;
                Ok(ReviewListView::new(&payloads, &marks))
            })
            .map(Json)
    }
}
