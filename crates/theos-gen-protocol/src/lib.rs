//! The generator protocol types of `docs/generators.md` §3: what `describe` answers, what a run
//! request holds, which events a run prints and what its manifest records.

pub mod conformance;
mod event;
#[cfg(feature = "fake")]
mod fake;
mod input;
mod manifest;
pub mod process;
pub mod rules;
mod types;

pub use event::Event;
#[cfg(feature = "fake")]
pub use fake::{fake_generator, fake_generator_path};
pub use input::InputDecl;
pub use manifest::{Frame, Level, Manifest};
pub use types::{Description, Note, Recipe, Request};

/// The generator protocol version the editor speaks.
pub const PROTOCOL: u32 = 1;
