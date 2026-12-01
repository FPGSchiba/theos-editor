//! Feature kinds and types of terrain maps (`docs/map-package.md` §5), the feature list the
//! stages build, and the helpers they share to site and name features.

pub(crate) mod floor;
pub(crate) mod interior;
mod model;
mod names;
pub(crate) mod output;
mod pick;
pub(crate) mod settlement;
mod types;

pub use model::{Feature, FeatureHandle, FeatureSet, Geometry, Prop};
pub use names::generated_name;
pub(crate) use pick::clear_near;
pub use pick::{pick, placeable};
pub use types::{TYPES, types_of};
