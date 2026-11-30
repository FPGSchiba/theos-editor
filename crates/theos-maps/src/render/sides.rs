//! The sides of the floor frame on `truth`: each side of kind `rim` or `wall` is a line along
//! the frame border in its own style; an `open` side is not drawn (spec §5.8).

use theos_map_format::SideKind;
use tiny_skia::Pixmap;

use super::canvas::{self, LineStyle};
use super::styles::{RIM, WALL};
use super::view::View;
use crate::kernels::num::to_f64;
use crate::stages::terrain::grid::FrameValue;
use crate::world::MapFrame;

/// The line style of a side of `kind`; `None` for an open side.
fn style(kind: SideKind) -> Option<LineStyle> {
    match kind {
        SideKind::Rim => Some(RIM),
        SideKind::Wall => Some(WALL),
        SideKind::Open => None,
    }
}

/// Draws the sides of `frame_value` along the border of the map on `pixmap`.
pub(crate) fn draw(pixmap: &mut Pixmap, view: &View, frame: &MapFrame, value: &FrameValue) {
    let (w, h) = (
        to_f64(frame.cols) * frame.cell_m,
        to_f64(frame.rows) * frame.cell_m,
    );
    let sides = value.sides;
    let lines = [
        (sides.north, [[0.0, 0.0], [w, 0.0]]),
        (sides.east, [[w, 0.0], [w, h]]),
        (sides.south, [[0.0, h], [w, h]]),
        (sides.west, [[0.0, 0.0], [0.0, h]]),
    ];
    for (kind, ends) in lines {
        if let Some(style) = style(kind) {
            canvas::polyline(pixmap, &ends.map(|p| view.px(p)), &style);
        }
    }
}
