//! Clipping a segment to the window, `[0, width] x [0, height]` in metres.

use crate::kernels::num::{max, min};

/// The part of the segment `a` to `b` inside the closed window of extent `size`, as the
/// parameters `(t0, t1)` of its ends along the segment (`0` at `a`, `1` at `b`) after Liang and
/// Barsky; `None` when the segment misses the window. `t0 > 0` means `a` lies outside and
/// `t1 < 1` means `b` does.
pub(super) fn clip(a: [f64; 2], b: [f64; 2], size: [f64; 2]) -> Option<(f64, f64)> {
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
pub(super) fn at(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
