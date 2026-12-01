//! Polygon booleans, offsets and slices on the lattice, by `i_overlay`.
//!
//! This is the only module that names `i_overlay` types. One function fixes the solver of the
//! booleans (`solver`): precision high, no multithreading, so every platform and profile gives
//! the same bytes (the P29 probe found the same hash for every strategy). [`offset`] and
//! [`slice()`] take no solver in `i_overlay` 9.2.0; they run on the library default (precision
//! high, no threads while its `allow_multithreading` feature stays off). Booleans fill by
//! [`FillRule::NonZero`]; offsets use integer construction math and a miter join, and run per
//! polygon: results of overlapping polygons are not merged (call [`union`] on them).
//!
//! Inputs follow L17 (outer rings positive, holes negative, in (x east, y south)). Results are
//! normalised: every ring starts at its smallest point, outer rings are positive and holes
//! negative, holes are sorted, and polygons are sorted by the first point of their outer ring.
//! Coordinates must stay within the lattice cap (`|c| <= 2^30`, see [`snap`]); offsets must keep
//! results inside the engine's range, else [`offset`] fails with [`OverlayError`].
//!
//! [`snap`]: super::lattice::snap

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{IntOverlayOptions, Overlay};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::solver::{Precision, Solver, Strategy};
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::stroke::offset::IntStrokeOffset;
use i_overlay::mesh::int::style::{IntLineCap, IntLineJoin, IntOutlineStyle, IntStrokeStyle};
use i_overlay::mesh::math::MathMode;
use i_overlay::string::slice::IntSlice;

use super::lattice::{Point, Polygon, Ring, twice_area};

/// Errors of the overlay wrapper.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OverlayError {
    /// An offset would leave the engine's coordinate range.
    #[error("offsetting polygon {polygon} by {by} units leaves the coordinate range")]
    OffsetOutOfRange {
        /// Index of the polygon in the input.
        polygon: usize,
        /// The offset in lattice units.
        by: i32,
    },
    /// A stroke would leave the engine's coordinate range.
    #[error("stroking a path {width} units wide leaves the coordinate range")]
    StrokeOutOfRange {
        /// The stroke's width in lattice units.
        width: i32,
    },
}

type Contour = Vec<IntPoint<i32>>;
type Shape = Vec<Contour>;

/// The miter clip angle in `i_overlay` angle units (the probe's value).
const MITER_ANGLE_BITS: u32 = 1 << 28;

/// The one solver every boolean operation uses: automatic strategy, high precision, single-threaded.
fn solver() -> Solver {
    Solver {
        strategy: Strategy::Auto,
        precision: Precision::HIGH,
        multithreading: None,
    }
}

fn to_int(p: Point) -> IntPoint<i32> {
    IntPoint::new(p.x, p.y)
}

fn from_int(p: IntPoint<i32>) -> Point {
    Point::new(p.x, p.y)
}

fn to_shape(polygon: &Polygon) -> Shape {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .map(|ring| ring.iter().copied().map(to_int).collect())
        .collect()
}

fn to_shapes(polygons: &[Polygon]) -> Vec<Shape> {
    polygons.iter().map(to_shape).collect()
}

/// The ring rotated to start at its smallest point, wound as `positive` says.
fn normal_ring(contour: &Contour, positive: bool) -> Ring {
    let mut ring: Ring = contour.iter().copied().map(from_int).collect();
    if (twice_area(&ring) > 0) != positive {
        ring.reverse();
    }
    let start = ring
        .iter()
        .enumerate()
        .min_by_key(|&(i, &point)| (point, i))
        .map_or(0, |(i, _)| i);
    ring.rotate_left(start);
    ring
}

fn from_shapes(shapes: &[Shape]) -> Vec<Polygon> {
    let mut polygons: Vec<Polygon> = shapes
        .iter()
        .filter_map(|shape| {
            let (outer, holes) = shape.split_first()?;
            let mut holes: Vec<Ring> = holes.iter().map(|h| normal_ring(h, false)).collect();
            holes.sort();
            Some(Polygon {
                outer: normal_ring(outer, true),
                holes,
            })
        })
        .collect();
    polygons.sort_by(|a, b| a.outer.first().cmp(&b.outer.first()));
    polygons
}

fn boolean(a: &[Polygon], b: &[Polygon], rule: OverlayRule) -> Vec<Polygon> {
    let (subject, clip) = (to_shapes(a), to_shapes(b));
    let mut overlay =
        Overlay::from_subj_and_clip_custom(&subject, &clip, IntOverlayOptions::default(), solver());
    from_shapes(&overlay.overlay(rule, FillRule::NonZero))
}

/// The union of `a` and `b`.
#[must_use]
pub fn union(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    boolean(a, b, OverlayRule::Union)
}

/// What is in `a` and not in `b`.
#[must_use]
pub fn difference(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    boolean(a, b, OverlayRule::Difference)
}

/// What is in both `a` and `b`.
#[must_use]
pub fn intersection(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    boolean(a, b, OverlayRule::Intersect)
}

/// The polygons moved outwards by `by` lattice units (inset when negative); outer rings
/// and holes move alike, so holes shrink for a positive `by`. Corners are mitered. Each polygon
/// is offset on its own; a polygon eaten by an inset gives nothing.
///
/// The range check of `i_overlay` (`validate_outline`) is conservative: it pads by the miter
/// reach, so it can refuse geometry whose actual points would fit.
///
/// # Errors
/// [`OverlayError::OffsetOutOfRange`] when the offset would leave the engine's coordinate range.
pub fn offset(polygons: &[Polygon], by: i32) -> Result<Vec<Polygon>, OverlayError> {
    let style = IntOutlineStyle::new(by)
        .line_join(IntLineJoin::Miter(Angle::from_bits(MITER_ANGLE_BITS)))
        .math(MathMode::Integer);
    let mut out = Vec::new();
    for (polygon, shape) in to_shapes(polygons).iter().enumerate() {
        shape
            .validate_outline(&style)
            .map_err(|_| OverlayError::OffsetOutOfRange { polygon, by })?;
        // `outline` is infallible once `validate_outline` passed (it returns `Ok` in 9.2.0), but
        // its signature is a `Result`; an error would be the same range failure.
        out.extend(
            shape
                .outline(&style)
                .map_err(|_| OverlayError::OffsetOutOfRange { polygon, by })?,
        );
    }
    Ok(from_shapes(&out))
}

/// The band of `width` lattice units around the path `path` (closed when `closed`): square caps
/// on an open path, mitred joins, integer construction math. The radius is half the width
/// rounded up. Results of one path are merged; call [`union`] on the bands of several.
///
/// # Errors
/// [`OverlayError::StrokeOutOfRange`] when the band would leave the engine's coordinate range.
pub fn stroke(path: &[Point], width: i32, closed: bool) -> Result<Vec<Polygon>, OverlayError> {
    let style = IntStrokeStyle::new(width)
        .start_cap(IntLineCap::Square)
        .end_cap(IntLineCap::Square)
        .line_join(IntLineJoin::Miter(Angle::from_bits(MITER_ANGLE_BITS)))
        .math(MathMode::Integer);
    let path: Contour = path.iter().copied().map(to_int).collect();
    let out_of_range = |_| OverlayError::StrokeOutOfRange { width };
    path.validate_stroke(&style).map_err(out_of_range)?;
    let shapes = path.stroke(&style, closed).map_err(out_of_range)?;
    Ok(from_shapes(&shapes))
}

/// The faces into which the open `paths` cut each of the `polygons`.
#[must_use]
pub fn slice(polygons: &[Polygon], paths: &[Vec<Point>]) -> Vec<Polygon> {
    let paths: Vec<Contour> = paths
        .iter()
        .map(|path| path.iter().copied().map(to_int).collect())
        .collect();
    let mut out = Vec::new();
    for shape in to_shapes(polygons) {
        out.extend(shape.slice_by_paths(&paths, FillRule::NonZero));
    }
    from_shapes(&out)
}

#[cfg(test)]
mod tests;
