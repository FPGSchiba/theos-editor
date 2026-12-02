//! The separation rule of `planned_streets` (spec P29 §5.7): a line stops closer than `d_sep`
//! to another street of its family, and no seed lies that close. The streets of one family are
//! filed in buckets of `d_sep` so a query reads only the nine buckets around a point; distances
//! are compared exactly on the lattice ([`cmp_dist`]), so lines exactly `d_sep` apart are not
//! "closer" and the order of the seeds alone decides between them.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::kernels::geometry::lattice::{Point, snap};

use super::reach::cmp_dist;

/// The two families of streamlines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Family {
    /// Along the major eigenvector (class `street`).
    Major,
    /// Along the minor eigenvector (class `lane`).
    Minor,
}

/// The segments of one family, filed by bucket.
#[derive(Debug, Clone)]
pub(super) struct FamilyIndex {
    /// The separation, units.
    d_sep: i128,
    /// The bucket edge, units (at least the separation and one unit).
    bucket: i64,
    segments: Vec<(Point, Point)>,
    buckets: BTreeMap<(i64, i64), Vec<usize>>,
}

impl FamilyIndex {
    /// An empty index for the separation `d_sep_m`.
    pub(super) fn new(d_sep_m: f64) -> Self {
        // `validate` keeps d_sep finite and positive; a value that snaps to 0 units (below
        // 1/32 m) would make the rule never bite, and the bucket stays at least one unit.
        debug_assert!(d_sep_m > 0.0, "a separation of {d_sep_m} m");
        let d_sep = i64::from(snap(d_sep_m).unwrap_or(i32::MAX).max(0));
        Self {
            d_sep: i128::from(d_sep),
            bucket: d_sep.max(1),
            segments: Vec::new(),
            buckets: BTreeMap::new(),
        }
    }

    fn key(&self, p: Point) -> (i64, i64) {
        (
            i64::from(p.y).div_euclid(self.bucket),
            i64::from(p.x).div_euclid(self.bucket),
        )
    }

    /// Files the segments of the polyline `line`.
    pub(super) fn add_line(&mut self, line: &[Point]) {
        for pair in line.windows(2) {
            self.add_segment(pair[0], pair[1]);
        }
    }

    /// Files the segment `a`-`b` under every bucket its bounding box touches.
    pub(super) fn add_segment(&mut self, a: Point, b: Point) {
        let i = self.segments.len();
        self.segments.push((a, b));
        let (ka, kb) = (self.key(a), self.key(b));
        for row in ka.0.min(kb.0)..=ka.0.max(kb.0) {
            for col in ka.1.min(kb.1)..=ka.1.max(kb.1) {
                self.buckets.entry((row, col)).or_default().push(i);
            }
        }
    }

    /// Whether `p` lies closer than the separation to a filed segment (exactly; at the
    /// separation is not closer).
    pub(super) fn too_close(&self, p: Point) -> bool {
        let (row, col) = self.key(p);
        for r in row - 1..=row + 1 {
            for c in col - 1..=col + 1 {
                let Some(ids) = self.buckets.get(&(r, c)) else {
                    continue;
                };
                if ids.iter().any(|&i| {
                    let (a, b) = self.segments[i];
                    cmp_dist(p, a, b, self.d_sep) == Ordering::Less
                }) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_the_separation_is_not_too_close() {
        let mut index = FamilyIndex::new(40.0);
        index.add_segment(Point::new(0, 0), Point::new(16 * 100, 0));
        assert!(!index.too_close(Point::new(800, 640)));
        assert!(index.too_close(Point::new(800, 639)));
        assert!(!index.too_close(Point::new(800, -640)));
        // Beyond the end the distance is to the end point.
        assert!(!index.too_close(Point::new(1600 + 384, 512))); // 3-4-5 times 128: 640
        assert!(index.too_close(Point::new(1600 + 384, 511)));
    }
}
