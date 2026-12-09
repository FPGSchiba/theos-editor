//! Proposals of agents (P07 §5.5–§5.7): what a proposal may touch, its steps, the agent route
//! and [`propose`], which runs the steps in the session's worktree and commits them as one
//! commit on `agent/<session>`.

mod apply;
mod blocks;
mod catch_up;
mod commit;
mod edit_text;
mod error;
pub mod generate;
mod guard;
mod ledger;
pub mod locks;
mod route;
mod run;
pub mod script;
mod step_command;
mod steps;
pub(crate) mod touch;

pub use error::ProposeError;
pub use locks::{LockedRecord, locked_touches};
pub use route::AgentRoute;
pub use run::{Proposed, ensure_active, propose};
pub use steps::{ProposalRequest, Step, TextChange};
pub use touch::Touch;
