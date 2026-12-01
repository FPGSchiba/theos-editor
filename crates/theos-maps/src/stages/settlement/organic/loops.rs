//! Step 3 of spec P29 §5.7: closing loops. From a new street's free end, look in a cone ahead
//! (`loop_angle`, `loop_reach_m`) for the nearest street node that is not on the street's own
//! access path.

use std::collections::BTreeSet;

use crate::kernels::geometry::lattice::{Point, point_m};
use crate::stages::settlement::graph::StreetGraph;

/// The nodes on the lines `ids` (their edges' ends): a new street's own access path.
pub(super) fn own_nodes(graph: &StreetGraph, ids: &[u32]) -> BTreeSet<u32> {
    graph
        .edges
        .iter()
        .filter(|e| ids.contains(&e.id))
        .flat_map(|e| [e.a, e.b])
        .collect()
}

/// The cone a loop looks into: from `end` along `ahead`, `angle_deg` wide, `reach_m` long.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cone {
    /// The free end, m.
    pub end: Point,
    /// The direction ahead `[x, y]`; need not be a unit vector, must not be zero.
    pub ahead: [f64; 2],
    /// The full opening angle, degrees.
    pub angle_deg: f64,
    /// The reach, m.
    pub reach_m: f64,
}

impl Cone {
    /// Whether `p` lies in the cone (its apex excluded).
    fn holds(&self, p: Point) -> bool {
        let ([ex, ey], [px, py]) = (point_m(self.end), point_m(p));
        let (dx, dy) = (px - ex, py - ey);
        let d = libm::hypot(dx, dy);
        let a = libm::hypot(self.ahead[0], self.ahead[1]);
        if d <= 0.0 || d > self.reach_m || a <= 0.0 {
            return false;
        }
        let cos = (dx * self.ahead[0] + dy * self.ahead[1]) / (d * a);
        cos >= libm::cos(self.angle_deg / 2.0 * std::f64::consts::PI / 180.0)
    }
}

/// The node of `graph` nearest to the cone's end among those in the cone and not in `own`,
/// ties to the smaller point.
pub(super) fn target(graph: &StreetGraph, cone: &Cone, own: &BTreeSet<u32>) -> Option<Point> {
    let end = cone.end;
    graph
        .nodes
        .iter()
        .filter(|n| !own.contains(&n.id) && cone.holds(n.at))
        .map(|n| {
            let dx = i128::from(n.at.x) - i128::from(end.x);
            let dy = i128::from(n.at.y) - i128::from(end.y);
            (dx * dx + dy * dy, n.at)
        })
        .min()
        .map(|(_, p)| p)
}
