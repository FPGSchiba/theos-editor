//! Integer geometry for settlement maps: the lattice (1/16 m units) and exact predicates on it.

pub mod bisector;
pub mod hull;
pub mod lattice;
pub mod min_box;
pub mod overlay;
pub mod predicates;
pub mod raster;
pub(crate) mod wide;

#[cfg(test)]
mod tests;
