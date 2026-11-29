//! The settlement stages and their values. The class table of the frame rule lives here.

mod barrier;
pub mod blocks;
pub mod buildings;
pub mod class;
mod clip;
pub mod fields;
pub mod graph;
pub mod local_terrain;
pub mod main_streets;
pub mod metrics;
pub mod organic;
pub mod parcels;
pub mod planned;
mod relief;
mod river_draw;
pub(crate) mod route;
pub mod site_plan;
pub mod site_terrain;
#[cfg(test)]
pub(crate) mod test_support;
pub mod values;
pub mod wall;
mod zone;
