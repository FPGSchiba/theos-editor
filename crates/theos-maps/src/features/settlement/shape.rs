//! Lattice shapes as feature geometry: exact conversions to metres.

use crate::features::Geometry;
use crate::kernels::geometry::lattice::{Point, Polygon, point_m};

/// A ring in metres, closed (the first point repeated at the end, as `GeoJSON` writes it).
fn ring_m(ring: &[Point]) -> Vec<[f64; 2]> {
    ring.iter()
        .chain(ring.first())
        .map(|&p| point_m(p))
        .collect()
}

/// The polygon geometry of `polygon`: the outline, then the holes.
pub(crate) fn polygon_m(polygon: &Polygon) -> Geometry {
    Geometry::Polygon(
        std::iter::once(&polygon.outer)
            .chain(&polygon.holes)
            .map(|r| ring_m(r))
            .collect(),
    )
}
