//! The settlement the map is about, from the parent feature (spec P29 §5.5, ruling 19).

use serde_json::Value;

use super::LocalTerrainError;
use crate::child::ParentFeatureValue;
use crate::features::Geometry;
use crate::kernels::geometry::lattice::{Point, snap};
use crate::kernels::num::{max, min};
use crate::stages::settlement::values::{SettlementClass, Site};

/// The classes by name.
const CLASSES: [SettlementClass; 4] = [
    SettlementClass::Hamlet,
    SettlementClass::Village,
    SettlementClass::Town,
    SettlementClass::City,
];

/// The site of `feature`: its anchor in the child frame (a point, or the centre of the bounding
/// box of a polygon's outline), its class from its type, its `name` (the feature id when it
/// has none) and its `population` (none when it has none) from its properties, and
/// `r_built_m` from the class table.
///
/// # Errors
/// [`LocalTerrainError::Site`] for a feature without an anchor or of a type that is no class,
/// [`LocalTerrainError::Lattice`] for an anchor beyond the lattice.
pub(super) fn site(
    feature: &ParentFeatureValue,
    r_built_m: f64,
) -> Result<Site, LocalTerrainError> {
    let refuse = |what: &str| LocalTerrainError::Site {
        id: feature.id.clone(),
        what: what.to_owned(),
    };
    let anchor = anchor(&feature.geometry).ok_or_else(|| refuse("has no point or area"))?;
    let class = CLASSES
        .into_iter()
        .find(|c| c.as_str() == feature.ty)
        .ok_or_else(|| refuse(&format!("is a `{}`, not a settlement class", feature.ty)))?;
    let name = feature
        .properties
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&feature.id);
    Ok(Site {
        at: Point::new(snap(anchor[0])?, snap(anchor[1])?),
        class,
        name: name.to_owned(),
        population: feature.properties.get("population").and_then(Value::as_i64),
        r_built_m,
        feature: Some(feature.id.clone()),
    })
}

/// A point, or the centre of the bounding box of the outline of a polygon.
fn anchor(geometry: &Geometry) -> Option<[f64; 2]> {
    match geometry {
        Geometry::Point(p) => Some(*p),
        Geometry::Polygon(rings) => {
            let ring = rings.first()?;
            let first = ring.first()?;
            let (mut lo, mut hi) = (*first, *first);
            for p in ring {
                for axis in 0..2 {
                    lo[axis] = min(lo[axis], p[axis]);
                    hi[axis] = max(hi[axis], p[axis]);
                }
            }
            Some([f64::midpoint(lo[0], hi[0]), f64::midpoint(lo[1], hi[1])])
        }
        Geometry::Line(_) | Geometry::None => None,
    }
}
