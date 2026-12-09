//! The generator layer's agent route (P09 §5.10): a run started in the session's name, and the
//! pick and note proposals. The proposals build ordinary steps (`create`, `edit`) inside
//! [`propose`](super::propose)'s run after the session is brought current, as `script_propose`
//! does (plan ruling P2).
//!
//! - `run`: [`run_propose`], the run of `gen_run`.
//! - `pick`: [`pick_propose`], a seed kept as a new version.
//! - `note`: [`note_add_propose`] and [`note_resolve_propose`].
//! - `text_change`: a new record text as one `edit` text change.

mod note;
mod pick;
mod run;
mod text_change;

pub use note::{NoteAddRequest, NoteResolveRequest, note_add_propose, note_resolve_propose};
pub use pick::{PickRequest, pick_propose};
pub use run::{GenRunRequest, run_propose};
