//! The ground the blocks are cut from: the zones of the town and the water, as lattice polygons.

use crate::grid::Grid;
use crate::kernels::geometry::lattice::{LatticeError, Point, Polygon, Ring, point_m, snap};
use crate::kernels::geometry::overlay;
use crate::kernels::num;
use crate::stages::settlement::values::Zone;
use crate::world::MapFrame;

/// The most corners of a circle.
const MAX_CORNERS: usize = 4096;
/// The fewest corners of a circle.
const MIN_CORNERS: usize = 16;
/// The longest side of a circle's polygon, m.
const CORNER_STEP_M: f64 = 2.0;

fn point(x_m: f64, y_m: f64) -> Result<Point, LatticeError> {
    Ok(Point::new(snap(x_m)?, snap(y_m)?))
}

/// The window's rectangle.
pub(super) fn frame_polygon(frame: &MapFrame) -> Result<Polygon, LatticeError> {
    let size = frame.size_m();
    Ok(Polygon {
        outer: vec![
            point(0.0, 0.0)?,
            point(size[0], 0.0)?,
            point(size[0], size[1])?,
            point(0.0, size[1])?,
        ],
        holes: Vec::new(),
    })
}

/// A circle as a ring wound with positive area.
fn disc(centre: Point, radius_m: f64) -> Result<Ring, LatticeError> {
    let [cx, cy] = point_m(centre);
    let corners = num::to_index(
        libm::ceil(std::f64::consts::TAU * radius_m / CORNER_STEP_M),
        MAX_CORNERS,
    )
    .max(MIN_CORNERS);
    (0..corners)
        .map(|k| {
            let angle = std::f64::consts::TAU * num::to_f64(k) / num::to_f64(corners);
            point(
                cx + radius_m * libm::cos(angle),
                cy + radius_m * libm::sin(angle),
            )
        })
        .collect()
}

/// The ring of `zone` around `centre`, as polygons.
fn zone_polygons(
    frame: &MapFrame,
    zone: &Zone,
    centre: Point,
) -> Result<Vec<Polygon>, LatticeError> {
    let outer = match zone.outer_m {
        Some(r) => Polygon {
            outer: disc(centre, r)?,
            holes: Vec::new(),
        },
        None => frame_polygon(frame)?,
    };
    if zone.inner_m <= 0.0 {
        return Ok(vec![outer]);
    }
    let inner = Polygon {
        outer: disc(centre, zone.inner_m)?,
        holes: Vec::new(),
    };
    Ok(overlay::difference(&[outer], &[inner]))
}

/// The union of `zones` around `centre`, inside the window.
///
/// # Errors
/// [`LatticeError`] for a radius beyond the lattice.
pub(super) fn zones_polygons(
    frame: &MapFrame,
    zones: &[&Zone],
    centre: Point,
) -> Result<Vec<Polygon>, LatticeError> {
    let mut union = Vec::new();
    for zone in zones {
        union = overlay::union(&union, &zone_polygons(frame, zone, centre)?);
    }
    Ok(overlay::intersection(&union, &[frame_polygon(frame)?]))
}

/// The water cells as polygons: every run of water cells in a row is one rectangle, and the
/// rectangles are merged.
///
/// # Errors
/// [`LatticeError`] for a window beyond the lattice.
pub(super) fn water_polygons(
    frame: &MapFrame,
    water: &Grid<u8>,
) -> Result<Vec<Polygon>, LatticeError> {
    let cell = frame.cell_m;
    let mut runs = Vec::new();
    for r in 0..water.rows() {
        let mut c = 0;
        while c < water.cols() {
            if water.get(r, c) == 0 {
                c += 1;
                continue;
            }
            let start = c;
            while c < water.cols() && water.get(r, c) != 0 {
                c += 1;
            }
            let (x0, x1) = (num::to_f64(start) * cell, num::to_f64(c) * cell);
            let (y0, y1) = (num::to_f64(r) * cell, num::to_f64(r + 1) * cell);
            runs.push(Polygon {
                outer: vec![
                    point(x0, y0)?,
                    point(x1, y0)?,
                    point(x1, y1)?,
                    point(x0, y1)?,
                ],
                holes: Vec::new(),
            });
        }
    }
    Ok(overlay::union(&runs, &[]))
}
