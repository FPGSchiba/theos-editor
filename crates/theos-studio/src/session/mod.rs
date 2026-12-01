//! Agent sessions (P07): the registry of `.theos/sessions` and session liveness through an OS
//! file lock.

mod alive;
mod error;
pub mod ids;
mod lifecycle;
mod registry;
mod time;

pub use alive::{Alive, hold, is_alive};
pub use error::SessionError;
pub use lifecycle::{
    Closed, Session, cleanup_dead, close_from_outside, pause, remove, remove_if_reviewed,
};
pub use registry::{LogLine, Registry, Rejection, SessionFile};
pub use time::{now as now_rfc3339, rfc3339};
