//! The tensor field and the streamline tracer of `planned_streets` (spec P29 §5.7, after Chen
//! et al. 2008, "Interactive Procedural Street Modeling").
//!
//! - **Basis fields** (`basis`): `grid` (an angle, or the direction of the nearest main street),
//!   `radial` (circles around a centre), `height` (along the contours) and `boundary` (along
//!   water shores and the wall), each weighted by a Gaussian of its distance to what it hangs
//!   off.
//! - **The field** (`field`): the weighted sum of the basis tensors at the cell centres, as the
//!   `(a, b)` of the symmetric traceless tensor `[[a, b], [b, -a]]`, bilinear in between. Its
//!   major eigenvector points at the angle `atan2(b, a) / 2`, the minor one across it.
//! - **The tracer** (`trace`): fixed-step fourth-order Runge–Kutta along the major or minor
//!   eigenvector, its sign kept continuous with the previous step, every vertex snapped to the
//!   lattice as it is made. It stops at a degenerate point, at the frame's edge, at its maximum
//!   length, or where the caller's stop rule says so.
//!
//! The module is pure: `planned_streets` (Task 20) builds the field, chooses seeds, supplies the
//! stop rules (zone, water, bridges, separation) and lays the lines.

mod basis;
mod field;
#[cfg(test)]
mod tests;
mod trace;

pub use basis::Basis;
pub use field::{FieldError, TensorField};
pub use trace::{Stop, initial_direction, trace, trace_both_ways};
