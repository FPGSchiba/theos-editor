//! The window, `[0, width] x [0, height]` in metres: clipping a segment to it and the step
//! inwards from its edge.

use crate::kernels::geometry::lattice::Point;
use crate::kernels::num::{max, min};

/// The part of the segment `a` to `b` inside the closed window of extent `size`, as the
/// parameters `(t0, t1)` of its ends along the segment (`0` at `a`, `1` at `b`) after Liang and
/// Barsky; `None` when the segment misses the window. `t0 > 0` means `a` lies outside and
/// `t1 < 1` means `b` does.
pub(in crate::stages::settlement) fn clip(
    a: [f64; 2],
    b: [f64; 2],
    size: [f64; 2],
) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for axis in 0..2 {
        let d = b[axis] - a[axis];
        // The window's two sides on this axis as (p, q): the point is inside when `p t <= q`.
        for (p, q) in [(-d, a[axis]), (d, size[axis] - a[axis])] {
            if p < 0.0 {
                let t = q / p;
                if t > t1 {
                    return None;
                }
                t0 = max(t0, t);
            } else if p > 0.0 {
                let t = q / p;
                if t < t0 {
                    return None;
                }
                t1 = min(t1, t);
            } else if q < 0.0 {
                return None;
            }
        }
    }
    Some((t0, t1))
}

/// The point at `t` along the segment `a` to `b`.
pub(in crate::stages::settlement) fn at(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The unit step into the window from the edge `p` lies on, `None` when `p` is not on an edge;
/// at a corner west and east win over north and south. `far` is the lattice point of the
/// window's far corner.
pub(in crate::stages::settlement) fn inward(p: Point, far: Point) -> Option<[i32; 2]> {
    if p.x == 0 {
        Some([1, 0])
    } else if p.x == far.x {
        Some([-1, 0])
    } else if p.y == 0 {
        Some([0, 1])
    } else if p.y == far.y {
        Some([0, -1])
    } else {
        None
    }
}
