//! The streamline tracer (spec P29 §5.7): fixed-step fourth-order Runge–Kutta along an
//! eigenvector of the tensor field.
//!
//! The integration runs in metres; each vertex is snapped to the lattice the moment it is made
//! and handed to the caller's stop rule as a lattice segment. The step is fixed (`step_m`):
//! Chen's adaptive Cash–Karp step is not used, as its step choice amplifies float differences.
//! Each stage of a step takes the eigenvector whose sign agrees with the stage before it, and
//! a step's direction becomes the `prev` of the next step, so the sign stays continuous.

use crate::kernels::geometry::lattice::{Point, point_m, snap};
use crate::kernels::num;

use super::field::{TensorField, align};

/// What the caller's stop rule says about a new segment of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// Keep the new vertex and go on.
    Go,
    /// Refuse the new vertex: the line ends at the previous one (it would enter a lake, leave
    /// the zone, or cross a river where no bridge may be).
    Halt,
    /// Keep the new vertex and end the line there, for the caller to join it to a street
    /// (separation reached, a street ahead).
    HaltAndJoin,
}

/// The direction a line starts in from `seed` (P13): the major or minor eigenvector, its sign
/// chosen so that the first step points away from `centre`; where it runs square to that, the
/// one pointing east (then south). `None` where the field gives no direction.
#[must_use]
pub fn initial_direction(
    field: &TensorField,
    seed: [f64; 2],
    centre: [f64; 2],
    major: bool,
) -> Option<[f64; 2]> {
    let d = eigen(field, seed, major, [0.0, 0.0])?;
    let away = [seed[0] - centre[0], seed[1] - centre[1]];
    let dot = num::canonical(d[0] * away[0] + d[1] * away[1]);
    let flip = if dot == 0.0 {
        d[0] < 0.0 || (d[0] == 0.0 && d[1] < 0.0)
    } else {
        dot < 0.0
    };
    Some(if flip { align(d, [-d[0], -d[1]]) } else { d })
}

/// One fixed-step RK4 streamline from `seed` (step `step_m`), the eigenvector's sign kept
/// continuous with `dir` and then with each step; stops by `stop`. Every vertex is snapped to
/// the lattice as made.
///
/// The line starts at `seed` snapped to the lattice. Before each new vertex is kept, `stop` is
/// asked with the segment from the previous vertex to it. The line also ends, keeping what it
/// has, at a degenerate point or the frame's edge (the next step has no direction there), and
/// before a step would make it longer than `max_len_m`. A seed off the lattice or a step that
/// is not finite and positive gives no line.
#[must_use]
pub fn trace(
    field: &TensorField,
    seed: [f64; 2],
    dir: [f64; 2],
    major: bool,
    step_m: f64,
    max_len_m: f64,
    stop: &mut dyn FnMut(Point, Point) -> Stop,
) -> Vec<Point> {
    let Some(start) = to_lattice(seed) else {
        return Vec::new();
    };
    let mut line = vec![start];
    if !(step_m.is_finite() && step_m > 0.0) {
        return line;
    }
    let mut p = point_m(start);
    let mut prev = dir;
    let mut len = 0.0;
    // Each step is at most `step_m` long; the bound only guards a field that stalls the line.
    let most = num::to_index(max_len_m / step_m, usize::MAX).saturating_add(1);
    for _ in 0..most {
        if len + step_m > max_len_m {
            break;
        }
        let Some(next) = rk4(field, p, prev, major, step_m) else {
            break;
        };
        let d = [next[0] - p[0], next[1] - p[1]];
        let l = libm::hypot(d[0], d[1]);
        if !(l > 0.0 && field.contains(next[0], next[1])) {
            break;
        }
        prev = [d[0] / l, d[1] / l];
        let Some(q) = to_lattice(next) else {
            break;
        };
        p = next;
        len += l;
        let last = line.last().copied().unwrap_or(start);
        if q == last {
            continue;
        }
        match stop(last, q) {
            Stop::Go => line.push(q),
            Stop::Halt => break,
            Stop::HaltAndJoin => {
                line.push(q);
                break;
            }
        }
    }
    line
}

/// Which way from the seed [`trace_both_ways`] is tracing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Along [`initial_direction`], away from the centre.
    Ahead,
    /// The other way.
    Back,
}

/// A line traced both ways from `seed` (P13): first along [`initial_direction`] (away from
/// `centre`) for at most half of `max_len_m`, then the other way with what is left of
/// `max_len_m` (more than half where the first way stopped early). Where the first way used its
/// half without being stopped by `stop`, and the second stopped early, the first way goes on
/// from its end with what is still left, so a line ends short of `max_len_m` only where both
/// ways stopped. The result is one polyline from the second way's end through `seed` to the
/// first way's end. Both ways ask `stop`, told which way asks. Just the seed where the field gives no direction there; empty
/// for a seed off the lattice.
#[must_use]
pub fn trace_both_ways(
    field: &TensorField,
    seed: [f64; 2],
    centre: [f64; 2],
    major: bool,
    step_m: f64,
    max_len_m: f64,
    stop: &mut dyn FnMut(Way, Point, Point) -> Stop,
) -> Vec<Point> {
    let Some(dir) = initial_direction(field, seed, centre, major) else {
        return to_lattice(seed).into_iter().collect();
    };
    let half = 0.5 * max_len_m;
    let mut ruled_out = false;
    let mut ahead = trace(field, seed, dir, major, step_m, half, &mut |a, b| {
        let verdict = stop(Way::Ahead, a, b);
        ruled_out |= verdict != Stop::Go;
        verdict
    });
    let ahead_len = length_m(&ahead);
    let back_dir = align(dir, [-dir[0], -dir[1]]);
    let mut line = trace(
        field,
        seed,
        back_dir,
        major,
        step_m,
        max_len_m - ahead_len,
        &mut |a, b| stop(Way::Back, a, b),
    );
    let left = max_len_m - ahead_len - length_m(&line);
    let used_half = ahead_len + step_m > half;
    if used_half
        && !ruled_out
        && left >= step_m
        && let [.., before, end] = ahead[..]
    {
        let (e, p) = (point_m(end), point_m(before));
        let more = trace(
            field,
            e,
            [e[0] - p[0], e[1] - p[1]],
            major,
            step_m,
            left,
            &mut |a, b| stop(Way::Ahead, a, b),
        );
        ahead.extend(more.into_iter().skip(1));
    }
    line.reverse();
    line.extend(ahead.into_iter().skip(1));
    line
}

/// The eigenvector at `p` aligned with `prev`.
fn eigen(field: &TensorField, p: [f64; 2], major: bool, prev: [f64; 2]) -> Option<[f64; 2]> {
    if major {
        field.major(p[0], p[1], prev)
    } else {
        field.minor(p[0], p[1], prev)
    }
}

/// One classical RK4 step of length `h` from `p`; each stage's direction is aligned with the
/// stage before it. `None` where a stage has no direction.
fn rk4(field: &TensorField, p: [f64; 2], prev: [f64; 2], major: bool, h: f64) -> Option<[f64; 2]> {
    let at = |k: [f64; 2], t: f64| [p[0] + t * k[0], p[1] + t * k[1]];
    let k1 = eigen(field, p, major, prev)?;
    let k2 = eigen(field, at(k1, 0.5 * h), major, k1)?;
    let k3 = eigen(field, at(k2, 0.5 * h), major, k2)?;
    let k4 = eigen(field, at(k3, h), major, k3)?;
    let sum = |i: usize| k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i];
    Some([p[0] + h / 6.0 * sum(0), p[1] + h / 6.0 * sum(1)])
}

/// `[x, y]` m on the lattice; `None` off it.
fn to_lattice(m: [f64; 2]) -> Option<Point> {
    Some(Point::new(snap(m[0]).ok()?, snap(m[1]).ok()?))
}

/// The length of a lattice polyline, m.
fn length_m(line: &[Point]) -> f64 {
    line.windows(2)
        .map(|w| {
            let (a, b) = (point_m(w[0]), point_m(w[1]));
            libm::hypot(b[0] - a[0], b[1] - a[1])
        })
        .sum()
}
