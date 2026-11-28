//! The tensor field (spec P29 §5.7): `(a, b)` of the symmetric traceless tensor at every cell
//! centre, bilinear in between, and its eigenvectors.
//!
//! Every value that can steer a decision is canonical: `-0.0` becomes `+0.0` before `atan2`
//! sees it (`atan2(-0, -1) = -π` but `atan2(+0, -1) = π`, which would flip the eigenvector,
//! Review Focus 7).

use crate::grid::Grid;
use crate::kernels::num;
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::Wall;
use crate::world::MapFrame;

use super::basis::{Anchors, Basis};

/// Errors of the tensor field.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FieldError {
    /// A grid whose shape is not the frame's.
    #[error("a {rows} x {cols} grid does not fit the frame")]
    Shape {
        /// The grid's rows.
        rows: usize,
        /// The grid's columns.
        cols: usize,
    },
}

/// The tensor field of a settlement window.
#[derive(Debug, Clone, PartialEq)]
pub struct TensorField {
    frame: MapFrame,
    a: Grid<f64>,
    b: Grid<f64>,
    eps: f64,
}

impl TensorField {
    /// The field of `bases` (each with its weight and `decay_m`) on `frame`, read from the
    /// terrain, the main streets of `graph` and the wall. A tensor whose norm is below `eps`
    /// is degenerate.
    #[must_use]
    pub fn build(
        bases: &[(Basis, f64, f64)],
        height: &Grid<f64>,
        water: &Grid<u8>,
        graph: &StreetGraph,
        wall: Option<&Wall>,
        frame: &MapFrame,
        eps: f64,
    ) -> Self {
        let anchors = Anchors::new(height, water, graph, wall, frame);
        let mut a = Grid::filled(frame.rows, frame.cols, 0.0);
        let mut b = Grid::filled(frame.rows, frame.cols, 0.0);
        for i in 0..frame.cells() {
            let (ta, tb) = anchors.sum(bases, i);
            a.as_mut_slice()[i] = ta;
            b.as_mut_slice()[i] = tb;
        }
        Self {
            frame: *frame,
            a,
            b,
            eps,
        }
    }

    /// The field with the given `(a, b)` at the cell centres.
    ///
    /// # Errors
    /// [`FieldError::Shape`] when `a` or `b` is not of the frame's shape.
    pub fn from_parts(
        frame: &MapFrame,
        a: Grid<f64>,
        b: Grid<f64>,
        eps: f64,
    ) -> Result<Self, FieldError> {
        for g in [&a, &b] {
            if (g.rows(), g.cols()) != (frame.rows, frame.cols) {
                return Err(FieldError::Shape {
                    rows: g.rows(),
                    cols: g.cols(),
                });
            }
        }
        let canon = |g: Grid<f64>| g.map(num::canonical);
        Ok(Self {
            frame: *frame,
            a: canon(a),
            b: canon(b),
            eps,
        })
    }

    /// The frame of the field.
    #[must_use]
    pub fn frame(&self) -> &MapFrame {
        &self.frame
    }

    /// Whether `(x, y)` m lies in the frame (edges included).
    #[must_use]
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let [w, h] = self.frame.size_m();
        (0.0..=w).contains(&x) && (0.0..=h).contains(&y)
    }

    /// `(a, b)` at `(x, y)` m: bilinear between the cell centres, constant beyond the outer
    /// centres, never `-0.0`.
    #[must_use]
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) {
        let (rows, cols) = (self.frame.rows, self.frame.cols);
        if rows == 0 || cols == 0 {
            return (0.0, 0.0);
        }
        let axis = |m: f64, len: usize| {
            let u = num::min(
                num::max(self.frame.centre_coord(m), 0.0),
                num::to_f64(len - 1),
            );
            let i0 = num::to_index(u, len);
            let i1 = (i0 + 1).min(len - 1);
            (i0, i1, u - num::to_f64(i0))
        };
        let (c0, c1, tx) = axis(x, cols);
        let (r0, r1, ty) = axis(y, rows);
        let bilinear = |g: &Grid<f64>| {
            let top = g.get(r0, c0) * (1.0 - tx) + g.get(r0, c1) * tx;
            let bottom = g.get(r1, c0) * (1.0 - tx) + g.get(r1, c1) * tx;
            num::canonical(top * (1.0 - ty) + bottom * ty)
        };
        (bilinear(&self.a), bilinear(&self.b))
    }

    /// The unit major eigenvector at `(x, y)` m, its sign chosen so that it does not point
    /// against `prev` (kept as it comes when square to `prev`). `None` outside the frame or
    /// where the field is degenerate (norm below `eps`).
    #[must_use]
    pub fn major(&self, x: f64, y: f64, prev: [f64; 2]) -> Option<[f64; 2]> {
        self.eigen(x, y, prev, false)
    }

    /// The unit minor eigenvector, square to the major one; otherwise as [`Self::major`].
    #[must_use]
    pub fn minor(&self, x: f64, y: f64, prev: [f64; 2]) -> Option<[f64; 2]> {
        self.eigen(x, y, prev, true)
    }

    fn eigen(&self, x: f64, y: f64, prev: [f64; 2], minor: bool) -> Option<[f64; 2]> {
        if !self.contains(x, y) {
            return None;
        }
        let (ta, tb) = self.at(x, y);
        let norm = libm::hypot(ta, tb);
        if norm.is_nan() || norm < self.eps {
            return None;
        }
        let theta = 0.5 * libm::atan2(tb, ta);
        let (cos, sin) = (libm::cos(theta), libm::sin(theta));
        let dir = if minor { [-sin, cos] } else { [cos, sin] };
        Some(align(dir, prev))
    }
}

/// `d` or `-d`, whichever does not point against `prev`; `d` when square to it. Never `-0.0`.
pub(super) fn align(d: [f64; 2], prev: [f64; 2]) -> [f64; 2] {
    let d = if d[0] * prev[0] + d[1] * prev[1] < 0.0 {
        [-d[0], -d[1]]
    } else {
        d
    };
    [num::canonical(d[0]), num::canonical(d[1])]
}
