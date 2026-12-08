//! `gen_catalogue`: the generators of the project and what each offers.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use theos_studio::generate::{Registry, catalogue};
use theos_studio::views::generate::CatalogueView;

use super::run;
use crate::server::Server;

/// The parameters of `gen_catalogue`: none, and an argument is an error.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Params {}

#[tool_router(router = gen_catalogue_router, vis = "pub(super)")]
impl Server {
    /// The generators in effect, each with its recipes or the reason it cannot be used.
    #[tool(
        name = "gen_catalogue",
        input_schema = super::input_schema::<Params>(),
        description = concat!("List the generators of the project: id, adapter, what each produces, and what it reports about itself (recipes with their inputs) or why it cannot be built or described. ", read_only_note!()),
        annotations(read_only_hint = true)
    )]
    fn gen_catalogue(
        &self,
        Parameters(Params {}): Parameters<Params>,
    ) -> Result<Json<CatalogueView>, String> {
        run(self, |workspace| {
            let registry = Registry::for_workspace(workspace)?;
            Ok(CatalogueView::new(&catalogue(&registry)))
        })
    }
}
