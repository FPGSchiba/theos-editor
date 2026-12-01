//! The street-orientation order of the research (`05-probes.md`): the mean resultant length of
//! 4θ over 40 m chords, 0 for organic streets and 1 for a grid (plan ruling L19).
//!
//! No trigonometry: for a chord `(dx, dy)` of length `L`, `c2 = (dx² − dy²)/L²` and
//! `s2 = 2·dx·dy/L²` are cos 2θ and sin 2θ, and `c4 = c2² − s2²`, `s4 = 2·s2·c2` are cos 4θ and
//! sin 4θ. The index is `sqrt(mean(c4)² + mean(s4)²)` over all chords.

use crate::kernels::geometry::lattice::point_m;
use crate::kernels::num;
use crate::stages::settlement::graph::StreetGraph;

/// The chord length, m.
pub(super) const CHORD_M: f64 = 40.0;

/// The vectors `(dx, dy)` of the chords of the polyline `line` (metres): its points at every
/// [`CHORD_M`] of arc length, joined in turn. The remainder shorter than a chord is dropped.
fn chords(line: &[[f64; 2]], out: &mut Vec<[f64; 2]>) {
    let Some(&first) = line.first() else {
        return;
    };
    let mut start = first;
    // The arc length walked since `start`.
    let mut walked = 0.0;
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = libm::hypot(b[0] - a[0], b[1] - a[1]);
        if len == 0.0 {
            continue;
        }
        let mut used = 0.0;
        loop {
            let need = CHORD_M - walked;
            if len - used < need {
                walked += len - used;
                break;
            }
            used += need;
            let t = used / len;
            let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            out.push([at[0] - start[0], at[1] - start[1]]);
            start = at;
            walked = 0.0;
        }
    }
}

/// The index of the streets of `graph`; 0 when no street is long enough for a chord.
pub(super) fn grid_index(graph: &StreetGraph) -> f64 {
    let mut found = Vec::new();
    for edge in &graph.edges {
        let line: Vec<[f64; 2]> = edge.line.iter().map(|&p| point_m(p)).collect();
        chords(&line, &mut found);
    }
    let (mut cos_sum, mut sin_sum, mut n) = (0.0, 0.0, 0_usize);
    for [dx, dy] in found {
        let l2 = dx * dx + dy * dy;
        if l2 == 0.0 {
            continue;
        }
        let c2 = (dx * dx - dy * dy) / l2;
        let s2 = 2.0 * dx * dy / l2;
        cos_sum += c2 * c2 - s2 * s2;
        sin_sum += 2.0 * s2 * c2;
        n += 1;
    }
    if n == 0 {
        return 0.0;
    }
    let n = num::to_f64(n);
    let (cos_mean, sin_mean) = (cos_sum / n, sin_sum / n);
    libm::sqrt(cos_mean * cos_mean + sin_mean * sin_mean)
}
