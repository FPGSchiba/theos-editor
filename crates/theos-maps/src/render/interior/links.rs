//! Links of a per-level `blueprint`: a symbol on each patch of the level (steps for a stair, a
//! ladder, a crossed square for a lift, a ring for a drop's shaft above and its landing below)
//! and the id of the level it leads to.

use std::collections::BTreeSet;

use tiny_skia::Pixmap;

use super::geo::{self, Placement};
use super::skin::Ink;
use crate::kernels::num::{to_f32, to_f64};
use crate::render::canvas::{self, LineStyle};
use crate::render::fonts::Face;
use crate::render::{RenderError, RenderInput, text};
use crate::rooms::{LinkKind, Passage, RoomGraph};
use crate::stages::interior::playability_links::Crossing;

/// Half the size of a link symbol, pixels.
const HALF_PX: f64 = 5.0;
/// The size of the level id beside a symbol, pixels.
const NAME_PX: f32 = 8.0;
/// The width of a symbol's lines, pixels.
const LINE_PX: f64 = 1.5;

/// The legend word of a link kind.
pub(super) fn kind_name(kind: Passage) -> &'static str {
    match kind {
        Passage::Link(LinkKind::Stair) => "stair",
        Passage::Link(LinkKind::Ladder) => "ladder",
        Passage::Link(LinkKind::Lift) => "lift",
        Passage::Drop { .. } | Passage::Open | Passage::Locked(_) => "drop",
    }
}

/// Draws the symbol of every link of `crossings` on `level`; returns the kinds drawn.
///
/// # Errors
/// [`RenderError::Cancelled`] or a font error.
pub(super) fn draw(
    pixmap: &mut Pixmap,
    input: &RenderInput<'_>,
    parts: (&RoomGraph, &[Crossing], u8),
    place: Placement,
    face: &Face,
    ink: &Ink,
) -> Result<BTreeSet<&'static str>, RenderError> {
    let (graph, crossings, level) = parts;
    let mut present = BTreeSet::new();
    for x in crossings {
        input.check_cancel()?;
        let (Some(c), n) = (graph.connections.get(x.connection), to_f64(x.cells.len())) else {
            continue;
        };
        if n < 1.0 {
            continue;
        }
        let (row, col) = x.cells.iter().fold((0.0, 0.0), |(r, c), &(row, col)| {
            (r + f64::from(row) + 0.5, c + f64::from(col) + 0.5)
        });
        let at = place.px([row / n, col / n]);
        let name = kind_name(c.kind);
        present.insert(name);
        let (above, label) = caption(c.kind, x, level, input.world.levels());
        symbol(pixmap, c.kind, above, at, ink);
        let origin = [to_f32(at[0] + HALF_PX + 2.0), to_f32(at[1] + 3.0)];
        text::draw(pixmap, face, &label, NAME_PX, origin, ink.label)?;
    }
    Ok(present)
}

/// Whether `x` is seen from its upper end on `level`, and the words beside its symbol there:
/// the id of the level at its other end.
pub(super) fn caption(
    kind: Passage,
    x: &Crossing,
    level: u8,
    levels: &[theos_map_format::Level],
) -> (bool, String) {
    let (above, other) = if x.lower.0 == level {
        (false, x.upper.0)
    } else {
        (true, x.lower.0)
    };
    let target = levels.get(usize::from(other)).map_or("", |l| l.id.as_str());
    (above, label(kind, above, target))
}

/// The words beside a symbol: the level it leads to, or for a drop's landing the level it falls
/// from; `above` for the upper end.
pub(super) fn label(kind: Passage, above: bool, target: &str) -> String {
    match kind {
        Passage::Drop { .. } if above => format!("down to {target}"),
        Passage::Drop { .. } => format!("from {target}"),
        _ => format!("to {target}"),
    }
}

/// One symbol at `at`; `above` for the upper end of a link.
pub(super) fn symbol(pixmap: &mut Pixmap, kind: Passage, above: bool, at: [f64; 2], ink: &Ink) {
    let line = |colour| LineStyle {
        width_px: LINE_PX,
        colour,
        dash: None,
    };
    let [x, y] = at;
    let h = HALF_PX;
    match kind {
        Passage::Link(LinkKind::Stair) => {
            for dy in [-h + 1.0, 0.0, h - 1.0] {
                canvas::polyline(pixmap, &[[x - h, y + dy], [x + h, y + dy]], &line(ink.door));
            }
        }
        Passage::Link(LinkKind::Ladder) => {
            for dx in [-h / 2.0, h / 2.0] {
                canvas::polyline(pixmap, &[[x + dx, y - h], [x + dx, y + h]], &line(ink.door));
            }
            for dy in [-h / 2.0, h / 2.0] {
                canvas::polyline(
                    pixmap,
                    &[[x - h / 2.0, y + dy], [x + h / 2.0, y + dy]],
                    &line(ink.door),
                );
            }
        }
        Passage::Link(LinkKind::Lift) => {
            let corners = [
                [x - h, y - h],
                [x + h, y - h],
                [x + h, y + h],
                [x - h, y + h],
                [x - h, y - h],
            ];
            canvas::polyline(pixmap, &corners, &line(ink.door));
            canvas::polyline(pixmap, &[[x - h, y - h], [x + h, y + h]], &line(ink.door));
            canvas::polyline(pixmap, &[[x - h, y + h], [x + h, y - h]], &line(ink.door));
        }
        Passage::Drop { .. } | Passage::Open | Passage::Locked(_) => {
            canvas::ring(pixmap, at, h, LINE_PX, ink.drop);
            if above {
                geo::dot(pixmap, at, h / 2.0, ink.drop);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_names_the_other_level() {
        let stair = Passage::Link(LinkKind::Stair);
        assert_eq!(label(stair, true, "ground"), "to ground");
        assert_eq!(label(stair, false, "upper"), "to upper");
        let drop = Passage::Drop { from: 0 };
        assert_eq!(label(drop, true, "ground"), "down to ground");
        assert_eq!(label(drop, false, "upper"), "from upper");
    }
}
