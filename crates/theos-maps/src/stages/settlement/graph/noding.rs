//! Snap rounding after Hobby 1999 (spec P29 §5.7 "Noding") of the lines laid so far, on the
//! lattice, kept up to date line by line.
//!
//! The result is the snap rounding of the set of all lines as laid (never of rounded edges), so
//! the graph depends on the set of lines, not on their order:
//!
//! 1. The hot pixels ([`super::pixel`]) are the pixels of every segment end point, of every pin
//!    ([`super::StreetGraph::split_at`]) and of every proper crossing of two segments, computed
//!    exactly ([`segments`]) and rounded to the pixel that holds it. Touches and overlaps meet
//!    at end points, which are hot already.
//! 2. Every segment is routed through the centre of every hot pixel it passes through, in the
//!    order it enters them. The pieces between consecutive centres are the fragments.
//!
//! [`Noder`] keeps the segments, their index, the hot pixels and every segment's route between
//! calls. A new line adds its end points and its crossings with the indexed segments; only the
//! segments that pass through a new hot pixel are routed again. A segment's route depends only on
//! the hot pixels it passes through, so this equals rounding everything from scratch (the test
//! oracle [`snap_round`]).
//!
//! **Termination.** There is no iteration: the hot pixels are a finite set, and each segment
//! visits each pixel at most once (its points in a pixel form one interval of its parameter, as
//! the half-open pixel is convex), so a call does a bounded amount of work.
//!
//! **No new crossing.** This is the snap rounding theorem (Hobby 1999; Guibas & Marimont 1998):
//! collapsing every hot pixel to its centre deforms the arrangement continuously, so two
//! fragments meet only at a shared centre or coincide; no fragment crosses another. A centre
//! never lies inside a fragment: if `c` lay on the fragment from `c1` to `c2` of segment `s`,
//! then `c = (1 - u) c1 + u c2`, and the point of `s` at the same share between points of `s` in
//! the pixels of `c1` and `c2` differs from `c` by a convex mix of two offsets in
//! `[-1/2, 1/2)^2`, so `s` passed through the pixel of `c` between them and was routed through
//! it. Hence collinear fragments either coincide or share at most an end; [`super::assembly`]
//! merges the coinciding ones. Every decision is exact integer arithmetic, so the theorem's
//! assumptions hold literally; no float is involved.

use std::collections::BTreeSet;

use super::Laid;
use super::pixel::{self, Index};
use crate::kernels::geometry::lattice::Point;
use crate::kernels::geometry::predicates::{Crossing, segments};

/// A segment of a laid line.
#[derive(Debug, Clone, Copy)]
struct Seg {
    a: Point,
    b: Point,
    line: u32,
    /// The segment's index along its line.
    index: u32,
}

/// A piece of a segment between two consecutive hot pixel centres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Frag {
    pub(super) a: Point,
    pub(super) b: Point,
    pub(super) line: u32,
    /// (segment index, piece index within the segment): increasing along the line, unique
    /// within the line.
    pub(super) order: (u32, u32),
}

/// The fragments that one update removed and added.
#[derive(Debug, Default)]
pub(super) struct Change {
    pub(super) removed: Vec<Frag>,
    pub(super) added: Vec<Frag>,
}

/// The snap rounding of the lines taken in so far, kept between calls.
#[derive(Debug, Clone, Default)]
pub(super) struct Noder {
    /// How many lines were taken in.
    taken: usize,
    segs: Vec<Seg>,
    /// Segment indices by the buckets they touch.
    seg_index: Index,
    hot: BTreeSet<Point>,
    hot_points: Vec<Point>,
    /// Indices into `hot_points` by bucket.
    hot_index: Index,
    /// Each segment's hot pixel centres in order, its end points included.
    routes: Vec<Vec<Point>>,
}

impl Noder {
    /// Takes in the lines of `lines` after those taken already and returns the fragments that
    /// changed.
    pub(super) fn take(&mut self, lines: &[Laid]) -> Change {
        let first_new = self.segs.len();
        let mut found = BTreeSet::new();
        for line in lines.iter().skip(self.taken) {
            found.extend(line.pin_point());
            for (pair, index) in line.points.windows(2).zip(0_u32..) {
                let seg = Seg {
                    a: pair[0],
                    b: pair[1],
                    line: line.id,
                    index,
                };
                found.extend([seg.a, seg.b]);
                for j in self.seg_index.near(seg.a, seg.b) {
                    let t = self.segs[j];
                    if let Crossing::Proper(q) = segments(seg.a, seg.b, t.a, t.b) {
                        found.insert(pixel::pixel_of(q));
                    }
                }
                self.seg_index.add_segment(self.segs.len(), seg.a, seg.b);
                self.segs.push(seg);
                self.routes.push(Vec::new());
            }
        }
        self.taken = lines.len();
        let mut stale = BTreeSet::new();
        for h in found {
            if !self.hot.insert(h) {
                continue;
            }
            self.hot_index.add_point(self.hot_points.len(), h);
            self.hot_points.push(h);
            stale.extend(
                self.seg_index
                    .near(h, h)
                    .into_iter()
                    .filter(|&j| j < first_new),
            );
        }
        let mut change = Change::default();
        for j in stale.into_iter().chain(first_new..self.segs.len()) {
            let route = route(&self.segs[j], &self.hot_points, &self.hot_index);
            if route != self.routes[j] {
                change
                    .removed
                    .extend(fragments(&self.segs[j], &self.routes[j]));
                change.added.extend(fragments(&self.segs[j], &route));
                self.routes[j] = route;
            }
        }
        change
    }
}

/// The fragments of every laid line, snap rounded together from scratch: the oracle the tests
/// hold [`Noder`] to.
#[cfg(test)]
pub(super) fn snap_round(lines: &[Laid]) -> Vec<Frag> {
    let mut noder = Noder::default();
    let segs: Vec<Seg> = lines
        .iter()
        .flat_map(|l| {
            l.points.windows(2).zip(0_u32..).map(|(pair, index)| Seg {
                a: pair[0],
                b: pair[1],
                line: l.id,
                index,
            })
        })
        .collect();
    let mut hot: BTreeSet<Point> = segs.iter().flat_map(|s| [s.a, s.b]).collect();
    hot.extend(lines.iter().filter_map(Laid::pin_point));
    for (i, s) in segs.iter().enumerate() {
        for t in &segs[i + 1..] {
            if let Crossing::Proper(q) = segments(s.a, s.b, t.a, t.b) {
                hot.insert(pixel::pixel_of(q));
            }
        }
    }
    for h in hot {
        noder.hot_index.add_point(noder.hot_points.len(), h);
        noder.hot_points.push(h);
    }
    segs.iter()
        .flat_map(|s| fragments(s, &route(s, &noder.hot_points, &noder.hot_index)))
        .collect()
}

/// The centres of the hot pixels `seg` passes through, in the order it enters them. Its own
/// end points are the centres of the first and last pixel.
fn route(seg: &Seg, hot: &[Point], index: &Index) -> Vec<Point> {
    let mut passed: Vec<(pixel::Bound, Point)> = index
        .near(seg.a, seg.b)
        .into_iter()
        .filter_map(|i| pixel::entry(seg.a, seg.b, hot[i]).map(|e| (e, hot[i])))
        .collect();
    passed.sort_by(|(e, p), (f, q)| e.entry_cmp(f).then_with(|| p.cmp(q)));
    let centres: Vec<Point> = passed.into_iter().map(|(_, c)| c).collect();
    debug_assert_eq!(centres.first(), Some(&seg.a));
    debug_assert_eq!(centres.last(), Some(&seg.b));
    centres
}

/// The fragments of `seg` along `route`.
fn fragments(seg: &Seg, route: &[Point]) -> Vec<Frag> {
    route
        .windows(2)
        .zip(0_u32..)
        .map(|(pair, k)| Frag {
            a: pair[0],
            b: pair[1],
            line: seg.line,
            order: (seg.index, k),
        })
        .collect()
}
