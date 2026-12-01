//! The integer lattice of map geometry: points in 1/16 m units, rings and polygons on it.
//!
//! Coordinates are `i32` units of 1/16 m, x east and y south. Values entering through [`snap`]
//! are capped at `|c| <= 2^30` units (about 67,108 km). Differences of two lattice values fit
//! `i64` and `i128`, not `i32`: never add or subtract lattice values in `i32`.

use serde::{Deserialize, Serialize};

use crate::kernels::num;

/// Lattice units per metre.
pub const UNITS_PER_M: i32 = 16;

/// The largest lattice coordinate [`snap`] accepts, in units.
pub const COORD_LIMIT: i32 = 1 << 30;

/// A lattice point. The field order is the lattice order: by `y`, then by `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Point {
    /// Southward coordinate in units.
    pub y: i32,
    /// Eastward coordinate in units.
    pub x: i32,
}

impl Point {
    /// A point from its `x` (east) and `y` (south) coordinates in units.
    #[must_use]
    pub fn new(x: i32, y: i32) -> Self {
        Self { y, x }
    }
}

/// A ring, closed implicitly: the first point is not repeated at the end.
pub type Ring = Vec<Point>;

/// A polygon with holes. The outer ring has positive [`twice_area`] and every hole negative
/// (L17: wound in (x east, y south)).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Polygon {
    /// The outer ring.
    pub outer: Ring,
    /// The holes.
    pub holes: Vec<Ring>,
}

/// Errors of the lattice.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LatticeError {
    /// A length that is not finite or lies beyond the lattice cap.
    #[error("{metres} m is not finite or lies beyond the lattice")]
    OutOfRange {
        /// The metres given.
        metres: f64,
    },
}

/// Metres snapped to the lattice, halves away from zero.
///
/// # Errors
/// [`LatticeError::OutOfRange`] for NaN, an infinity, or `|units| > 2^30`.
pub fn snap(m: f64) -> Result<i32, LatticeError> {
    // Multiplying by 16 is exact in binary floating point.
    let units = m * f64::from(UNITS_PER_M);
    if !units.is_finite() || units.abs() > f64::from(COORD_LIMIT) {
        return Err(LatticeError::OutOfRange { metres: m });
    }
    Ok(num::to_i32(num::round_half_away(units)))
}

/// Lattice units as metres; exact, as `n / 16` is representable.
#[must_use]
pub fn to_m(n: i32) -> f64 {
    f64::from(n) / f64::from(UNITS_PER_M)
}

/// A lattice point as `[x, y]` in metres.
#[must_use]
pub fn point_m(p: Point) -> [f64; 2] {
    [to_m(p.x), to_m(p.y)]
}

/// Metres `[x, y]` snapped to the lattice, both coordinates as [`snap`] does.
///
/// # Errors
/// [`LatticeError::OutOfRange`] when either coordinate is not finite or out of range.
pub fn from_m(m: [f64; 2]) -> Result<Point, LatticeError> {
    Ok(Point::new(snap(m[0])?, snap(m[1])?))
}

/// The squared distance between two lattice points in square units; exact in `i128`.
#[must_use]
pub fn dist2(a: Point, b: Point) -> i128 {
    let dx = i128::from(a.x) - i128::from(b.x);
    let dy = i128::from(a.y) - i128::from(b.y);
    dx * dx + dy * dy
}

/// The distance between two lattice points in metres: `hypot` of the metre differences.
#[must_use]
pub fn dist_m(a: Point, b: Point) -> f64 {
    let (a, b) = (point_m(a), point_m(b));
    libm::hypot(b[0] - a[0], b[1] - a[1])
}

/// The length of a lattice polyline in metres: the [`dist_m`] of its segments summed in order.
#[must_use]
pub fn length_m(points: &[Point]) -> f64 {
    points.windows(2).map(|w| dist_m(w[0], w[1])).sum()
}

/// Twice the signed area of a ring (shoelace) in square units, positive when wound with
/// positive area in (x east, y south). Exact in `i128` for any `i32` coordinates.
#[must_use]
pub fn twice_area(ring: &[Point]) -> i128 {
    let mut sum = 0_i128;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        sum += i128::from(a.x) * i128::from(b.y) - i128::from(b.x) * i128::from(a.y);
    }
    sum
}

/// Twice the area of `polygon` in square units, holes taken out.
#[must_use]
pub fn twice_area_of(polygon: &Polygon) -> i128 {
    twice_area(&polygon.outer) + polygon.holes.iter().map(|h| twice_area(h)).sum::<i128>()
}

/// Twice `m2` square metres in square lattice units, rounded up; saturates at `i32::MAX`
/// (about 4 km²), far beyond any plot.
#[must_use]
pub fn twice_area_units(m2: f64) -> i128 {
    let units2 = f64::from(UNITS_PER_M * UNITS_PER_M);
    let twice = num::min(libm::ceil(2.0 * m2 * units2), f64::from(i32::MAX));
    i128::from(num::to_i32(twice))
}

/// Twice an area in square lattice units as square metres: `twice / (2 * 16^2)`. A value
/// beyond `i64` saturates at `i64::MIN` or `i64::MAX` (far beyond any map); the division by 512 is exact.
#[must_use]
pub fn area_m2(twice: i128) -> f64 {
    let units2 = f64::from(UNITS_PER_M * UNITS_PER_M);
    let clamped = i64::try_from(twice).unwrap_or(if twice < 0 { i64::MIN } else { i64::MAX });
    num::to_f64_i64(clamped) / (2.0 * units2)
}

/// The edges of every ring of `polygon` (outer first, then the holes), each from a point to the
/// next, closing each ring; repeated points give no edge.
pub fn edges(polygon: &Polygon) -> impl Iterator<Item = (Point, Point)> + '_ {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .flat_map(|ring| (0..ring.len()).map(move |k| (ring[k], ring[(k + 1) % ring.len()])))
        .filter(|(p, q)| p != q)
}
