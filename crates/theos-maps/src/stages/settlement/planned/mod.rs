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
//!
//! The stage (`stage`) builds the field from the recipe's bases (`params`), prepares the ground
//! (`ground`: zone, water, wall, discs around degenerate points), and lays the lines
//! (`planner`): seeds from a priority queue (`seeds`), the stop rules of each line (`line`,
//! with the separation of `separation`), the lookahead joins (`join`), the Douglas–Peucker
//! simplification (`simplify`), and the stub removal after noding (`stubs`).

mod basis;
mod field;
mod ground;
mod join;
mod line;
mod params;
mod planner;
mod reach;
#[cfg(test)]
mod rule_tests;
mod seeds;
mod separation;
mod simplify;
mod stage;
#[cfg(test)]
mod stage_tests;
pub(in crate::stages::settlement) mod stubs;
#[cfg(test)]
mod test_world;
#[cfg(test)]
mod tests;
mod trace;

pub use basis::Basis;
pub use field::{FieldError, TensorField};
pub use params::{Align, BasisSpec, BasisType, PlannedStreetsParams};
pub use simplify::douglas_peucker;
pub use stage::PlannedStreets;
pub use trace::{Stop, Way, initial_direction, trace, trace_both_ways};
