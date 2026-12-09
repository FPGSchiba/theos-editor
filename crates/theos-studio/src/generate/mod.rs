//! The generator layer (P09 §5.4): the [`Generator`] trait every generator is used through, one
//! seed's request ([`SeedJob`]), what a run reports ([`RunEvent`]), how it can fail
//! ([`GenError`]) and the [`adapters`] that turn a `[generators.<id>]` table into a generator.
//!
//! - `trait_`: the [`Generator`] trait.
//! - `job`: [`SeedJob`] and [`RunEvent`].
//! - `error`: [`GenError`] and its [`ErrorClass`].
//! - `registry`: [`Registry`] and the [`catalogue`].
//! - [`adapters`]: the adapter table [`ADAPTERS`] and one module per adapter.
//! - [`keep`]: keeping a run's seed as a version record.
//! - [`notes`]: adding and resolving notes.
//! - [`request`]: run requests and their checks.
//! - [`run`]: runs over many seeds, their `run.json`, the memory budget and cancel.

pub mod adapters;
mod error;
mod job;
pub mod keep;
pub mod notes;
mod registry;
pub mod request;
pub mod run;
mod trait_;

pub use adapters::{ADAPTERS, AdapterContext, AdapterFn};
pub use error::{ErrorClass, GenError};
pub use job::{RunEvent, SeedJob};
pub use registry::{CatalogueEntry, Registry, catalogue};
pub use theos_gen_protocol::process::Cancel;
pub use trait_::Generator;
