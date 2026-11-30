//! The `void` mask of a floor frame: the cells outside the outline or inside the hole.

use theos_map_format::Circle;

use crate::grid::Grid;
use crate::kernels::num;
use crate::world::MapFrame;

/// The constant test code and test recipes use for P08's `edges = ["south"]`.
#[cfg(test)]
pub(crate) const SOUTH_OPEN: &str =
    "sides = { north = \"wall\", east = \"wall\", south = \"open\", west = \"wall\" }";

/// The `sides` text of a test recipe for P08's `edges` list, given as TOML text: a side named in
/// the list is `open`, the others are `wall` (`[]` is four walls).
#[cfg(test)]
pub(crate) fn sides_for_edges(list: &str) -> String {
    let kind = |name: &str| if list.contains(name) { "open" } else { "wall" };
    format!(
        "sides = {{ north = \"{}\", east = \"{}\", south = \"{}\", west = \"{}\" }}",
        kind("north"),
        kind("east"),
        kind("south"),
        kind("west"),
    )
}

/// The squared distance of the point `(x, y)` from the centre of `circle`, and the squared radius.
fn squared(circle: Circle, x: f64, y: f64) -> (f64, f64) {
    let (dx, dy) = (x - circle.centre_m[0], y - circle.centre_m[1]);
    (dx * dx + dy * dy, circle.radius_m * circle.radius_m)
}

/// The void cells: those whose centre lies outside `outline` or inside `hole`. A centre exactly
/// on a circle is floor (spec ruling 1). Without circles nothing is void.
pub(crate) fn void_mask(
    frame: &MapFrame,
    outline: Option<Circle>,
    hole: Option<Circle>,
) -> Grid<bool> {
    let mut void = Grid::filled(frame.rows, frame.cols, false);
    for r in 0..frame.rows {
        let y = (num::to_f64(r) + 0.5) * frame.cell_m;
        for c in 0..frame.cols {
            let x = (num::to_f64(c) + 0.5) * frame.cell_m;
            let off = outline.is_some_and(|o| {
                let (d2, r2) = squared(o, x, y);
                d2 > r2
            });
            let in_hole = hole.is_some_and(|h| {
                let (d2, r2) = squared(h, x, y);
                d2 < r2
            });
            void.set(r, c, off || in_hole);
        }
    }
    void
}
