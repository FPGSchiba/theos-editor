//! The generator protocol types of `docs/generators.md` §3: what `describe` answers, what a run
//! request holds, which events a run prints and what its manifest records.

mod event;
mod input;
mod manifest;
pub mod rules;
mod types;

pub use event::Event;
pub use input::InputDecl;
pub use manifest::{Frame, Level, Manifest};
pub use types::{Description, Note, Recipe, Request};

/// The generator protocol version the editor speaks.
pub const PROTOCOL: u32 = 1;
