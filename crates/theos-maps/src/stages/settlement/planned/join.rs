//! The lookahead of `planned_streets` (spec P29 §5.7, as Chen 2008 does): from each end of a
//! finished line, the first street the straight ray of `lookahead_m` ahead meets; else the
//! nearest street point within `lookahead_m` that lies ahead (less than a right angle off). An
//! end that already lies on a street joins nothing more.
//!
//! The crossing of the ray and a street is exact ([`segments`]) and rounded to the nearest
//! lattice point; noding then joins the end to the street.

use crate::kernels::geometry::lattice::{Point, point_m, snap};
use crate::kernels::geometry::predicates::{Crossing, PointQ, segments};
use crate::stages::settlement::graph::StreetGraph;

use super::seeds::points_dist2;

/// A rational point rounded to the nearest lattice point (halves up); `None` off `i32`.
fn round(q: PointQ) -> Option<Point> {
    let r = |n: i128| i32::try_from((2 * n + q.den).div_euclid(2 * q.den)).ok();
    Some(Point::new(r(q.x)?, r(q.y)?))
}

/// Where the end `end` of a line, heading `dir` (`[x, y]`, not zero), joins a street of
/// `graph` within `reach_m`; `None` when no street is that close ahead or `end` lies on one.
///
/// An end whose own hot pixel a street passes through lies on it: noding routes the street
/// through the end ([`StreetGraph::nearest`]). An end within one unit of a street but outside
/// that pixel (a seed rounded off its street) joins the street's nearest point, whatever its
/// heading.
pub(super) fn ahead(graph: &StreetGraph, end: Point, dir: [f64; 2], reach_m: f64) -> Option<Point> {
    let len = libm::hypot(dir[0], dir[1]);
    if !(len > 0.0 && reach_m > 0.0) {
        return None;
    }
    if let Some((_, q)) = graph.nearest(end) {
        if q == end {
            return None;
        }
        if points_dist2(end, q) <= 2 {
            return Some(q);
        }
    }
    let e = point_m(end);
    let tip = Point::new(
        snap(e[0] + reach_m * dir[0] / len).ok()?,
        snap(e[1] + reach_m * dir[1] / len).ok()?,
    );
    let mut best: Option<(i128, Point)> = None;
    for edge in &graph.edges {
        for pair in edge.line.windows(2) {
            let q = match segments(end, tip, pair[0], pair[1]) {
                Crossing::Proper(q) | Crossing::Touch(q) => q,
                Crossing::Overlap | Crossing::None => continue,
            };
            let p = round(q)?;
            if p == end {
                return None;
            }
            let key = (points_dist2(end, p), p);
            if best.is_none_or(|b| key < b) {
                best = Some(key);
            }
        }
    }
    if let Some((_, p)) = best {
        return Some(p);
    }
    let (_, q) = graph.nearest(end)?;
    let (qx, qy) = (point_m(q)[0] - e[0], point_m(q)[1] - e[1]);
    let near = libm::hypot(qx, qy) <= reach_m;
    (q != end && near && qx * dir[0] + qy * dir[1] > 0.0).then_some(q)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::settlement::graph::StreetClass;
    use crate::stages::settlement::test_support::lattice;

    /// A street along y = 100 m from x = 0 to 200 m.
    fn street() -> StreetGraph {
        let mut g = StreetGraph::new();
        g.add_line(
            &[lattice(0.0, 100.0), lattice(200.0, 100.0)],
            StreetClass::Street,
            6.0,
            false,
            "test",
            None,
        )
        .unwrap();
        g
    }

    #[test]
    fn the_ray_ahead_joins_the_street_it_crosses() {
        let g = street();
        assert_eq!(
            ahead(&g, lattice(50.0, 80.0), [0.0, 1.0], 30.0),
            Some(lattice(50.0, 100.0))
        );
        // Too far, or heading away: nothing.
        assert_eq!(ahead(&g, lattice(50.0, 60.0), [0.0, 1.0], 30.0), None);
        assert_eq!(ahead(&g, lattice(50.0, 80.0), [0.0, -1.0], 30.0), None);
    }

    #[test]
    fn without_a_crossing_the_nearest_street_point_ahead_joins() {
        let g = street();
        // West along y = 90 m from x = 210 m: no crossing; the street's end lies ahead.
        assert_eq!(
            ahead(&g, lattice(210.0, 90.0), [-1.0, 0.0], 30.0),
            Some(lattice(200.0, 100.0))
        );
        // Heading east, the same point lies behind.
        assert_eq!(ahead(&g, lattice(210.0, 90.0), [1.0, 0.0], 30.0), None);
    }

    #[test]
    fn an_end_on_a_street_joins_nothing_more_and_one_a_unit_off_joins_it() {
        let g = street();
        assert_eq!(ahead(&g, lattice(50.0, 100.0), [0.0, 1.0], 30.0), None);
        // One unit (1/16 m) off the street, heading away from it.
        let off = Point::new(lattice(50.0, 0.0).x, lattice(0.0, 100.0).y + 1);
        assert_eq!(ahead(&g, off, [0.0, 1.0], 30.0), Some(lattice(50.0, 100.0)));
    }
}
