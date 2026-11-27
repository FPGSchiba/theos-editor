//! The entries of the window: where the parent's roads cross its edge (spec P29 §5.5).

use super::LocalTerrainError;
use super::clip::{at, clip};
use crate::child::ParentFeatureValue;
use crate::features::Geometry;
use crate::kernels::geometry::lattice::{Point, snap};
use crate::stages::settlement::values::Entry;

/// One entry for every crossing of the window's edge by a `road` feature of `features`, road
/// by road in the parent's order and along each road. A road that ends inside the window has
/// its one entry where it leaves, so it is followed to the edge from the other side; a road
/// that lies inside has none. `size` is the window's extent in metres.
///
/// # Errors
/// [`LocalTerrainError::Lattice`] for a crossing beyond the lattice.
pub(super) fn entries(
    features: &[ParentFeatureValue],
    size: [f64; 2],
) -> Result<Vec<Entry>, LocalTerrainError> {
    let mut out = Vec::new();
    for road in features.iter().filter(|f| f.kind == "road") {
        let Geometry::Line(line) = &road.geometry else {
            continue;
        };
        // Each crossing with whether the road enters the window there.
        let mut found: Vec<(Entry, bool)> = Vec::new();
        for ends in line.windows(2) {
            let a = [ends[0][0], ends[0][1]];
            let b = [ends[1][0], ends[1][1]];
            let Some((t0, t1)) = clip(a, b, size) else {
                continue;
            };
            let crossings = [
                (t0 > 0.0).then_some((t0, true)),
                (t1 < 1.0).then_some((t1, false)),
            ];
            for (t, enters) in crossings.into_iter().flatten() {
                let m = at(a, b, t);
                let entry = Entry {
                    at: Point::new(snap(m[0])?, snap(m[1])?),
                    class: road.ty.clone(),
                    road: Some(road.id.clone()),
                    inward: inward(m, size),
                };
                // A road that comes from outside to a vertex on the edge and goes back out
                // only touches the window: its entering and its leaving are one point.
                if !enters
                    && found
                        .last()
                        .is_some_and(|(e, was)| *was && e.at == entry.at)
                {
                    found.pop();
                } else {
                    found.push((entry, enters));
                }
            }
        }
        out.extend(found.into_iter().map(|(entry, _)| entry));
    }
    Ok(out)
}

/// The unit step into the window from the edge nearest to `m`; west and east win a tie with
/// north and south, west with east.
fn inward(m: [f64; 2], size: [f64; 2]) -> [i32; 2] {
    let gaps = [m[0], size[0] - m[0], m[1], size[1] - m[1]];
    let steps = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    let mut best = 0;
    for (i, gap) in gaps.iter().enumerate() {
        if *gap < gaps[best] {
            best = i;
        }
    }
    steps[best]
}
