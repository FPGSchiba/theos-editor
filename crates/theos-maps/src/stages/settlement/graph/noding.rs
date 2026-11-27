//! Snap rounding after Hobby 1999 (spec P29 §5.7 "Noding") of the lines laid so far, on the
//! lattice.
//!
//! Every call rounds the segments of all lines as laid (not the rounded edges of an earlier
//! call), so the graph depends on the set of lines, not on the order they were laid in:
//!
//! 1. The hot pixels ([`super::pixel`]) are the pixels of every segment end point and of every
//!    proper crossing of two segments, computed exactly ([`segments`]) and rounded to the pixel
//!    that holds it. Touches and overlaps meet at end points, which are hot already.
//! 2. Every segment is routed through the centre of every hot pixel it passes through, in the
//!    order it enters them. The pieces between consecutive centres are the fragments.
//!
//! **Termination.** There is no iteration: the hot pixels are a finite set computed once, and
//! each segment visits each pixel at most once (its points in a pixel form one interval of its
//! parameter, as the half-open pixel is convex), so a call does a bounded amount of work.
//!
//! **No new crossing.** This is the snap rounding theorem (Hobby 1999; Guibas & Marimont 1998):
//! collapsing every hot pixel to its centre deforms the arrangement continuously, so two
//! fragments meet only at a shared centre or coincide; no fragment crosses another. A centre
//! never lies inside a fragment: if `c` lay on the fragment from `c1` to `c2` of segment `s`,
//! then `c = (1 - u) c1 + u c2`, and the point of `s` at the same share between points of `s` in
//! the pixels of `c1` and `c2` differs from `c` by a convex mix of two offsets in
//! `[-1/2, 1/2)^2`, so `s` passed through the pixel of `c` between them and was routed through
//! it. Hence collinear fragments either coincide or share at most an end; [`super::build`]
//! merges the coinciding ones. Every decision is exact integer arithmetic, so the theorem's
//! assumptions hold literally; no float is involved.
//!
//! **Adding lines keeps vertices.** A superset of lines has a superset of hot pixels (crossings
//! of two segments do not move), so every segment keeps its earlier centres: a street only
//! gains vertices when a line is added.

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
#[derive(Debug, Clone, Copy)]
pub(super) struct Frag {
    pub(super) a: Point,
    pub(super) b: Point,
    pub(super) line: u32,
    /// (segment index, piece index within the segment): increasing along the line.
    pub(super) order: (u32, u32),
}

/// The fragments of every laid line, snap rounded together.
pub(super) fn snap_round(lines: &[Laid]) -> Vec<Frag> {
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
    let hot = hot_pixels(&segs);
    let mut hot_index = Index::default();
    for (i, h) in hot.iter().enumerate() {
        hot_index.add_point(i, *h);
    }
    segs.iter()
        .flat_map(|seg| route(seg, &hot, &hot_index))
        .collect()
}

/// Every end point and the pixel of every proper crossing, in lattice order.
fn hot_pixels(segs: &[Seg]) -> Vec<Point> {
    let mut hot: BTreeSet<Point> = segs.iter().flat_map(|s| [s.a, s.b]).collect();
    let mut index = Index::default();
    for (i, s) in segs.iter().enumerate() {
        index.add_segment(i, s.a, s.b);
    }
    for (i, s) in segs.iter().enumerate() {
        for j in index.near(s.a, s.b).into_iter().filter(|&j| j > i) {
            let t = segs[j];
            if let Crossing::Proper(q) = segments(s.a, s.b, t.a, t.b) {
                hot.insert(pixel::pixel_of(q));
            }
        }
    }
    hot.into_iter().collect()
}

/// The fragments of `seg` routed through the centres of the hot pixels it passes through, in
/// the order it enters them. Its own end points are the centres of the first and last pixel.
fn route(seg: &Seg, hot: &[Point], index: &Index) -> Vec<Frag> {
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
