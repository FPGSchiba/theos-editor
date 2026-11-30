//! The void of a floor frame on the renders: every pixel whose cell is void is painted in
//! [`palette::VOID`], over everything else drawn so far (spec §5.8).

use tiny_skia::Pixmap;

use super::RenderError;
use super::RenderInput;
use super::canvas;
use super::palette;
use super::view::View;
use crate::grid::Grid;
use crate::kernels::num::to_f64;
use crate::world::MapFrame;

/// Paints every pixel of the map area whose cell is void in [`palette::VOID`]. The map lies on
/// the canvas as `view` says; pixels outside it (margins) stay as they are, and so does a map
/// without void cells.
pub(crate) fn paint(pixmap: &mut Pixmap, view: &View, frame: &MapFrame, void: &Grid<bool>) {
    if !any(void) {
        return;
    }
    let width_m = to_f64(frame.cols) * frame.cell_m;
    let height_m = to_f64(frame.rows) * frame.cell_m;
    for (y, row) in canvas::rows_mut(pixmap).enumerate() {
        let my = (to_f64(y) + 0.5 - view.offset[1]) * view.metres_per_px;
        if my < 0.0 || my >= height_m {
            continue;
        }
        for (x, px) in row.iter_mut().enumerate() {
            let mx = (to_f64(x) + 0.5 - view.offset[0]) * view.metres_per_px;
            if mx < 0.0 || mx >= width_m {
                continue;
            }
            let (r, c) = frame.cell_at_m(mx, my);
            if void.get(r, c) {
                canvas::put(px, palette::VOID);
            }
        }
    }
}

/// [`paint`] with the frame and the mask `void` of `input`'s world: the one call every terrain
/// render makes.
///
/// # Errors
/// [`RenderError::MissingLayer`] when the world has no mask `void`.
pub(crate) fn paint_input(
    pixmap: &mut Pixmap,
    input: &RenderInput<'_>,
    view: &View,
) -> Result<(), RenderError> {
    paint(pixmap, view, input.world.frame(), input.mask("void")?);
    Ok(())
}

/// Whether any cell of `void` is void.
pub(crate) fn any(void: &Grid<bool>) -> bool {
    void.as_slice().iter().any(|&v| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> MapFrame {
        MapFrame {
            rows: 4,
            cols: 4,
            cell_m: 50.0,
        }
    }

    fn filled() -> Pixmap {
        let mut pixmap = Pixmap::new(8, 8).unwrap();
        for row in canvas::rows_mut(&mut pixmap) {
            for px in row.iter_mut() {
                canvas::put(px, [10, 20, 30]);
            }
        }
        pixmap
    }

    #[test]
    fn without_void_the_canvas_is_unchanged() {
        let mut pixmap = filled();
        let before = pixmap.data().to_vec();
        let view = View::new(&frame(), [0.0, 0.0]);
        let void = Grid::filled(4, 4, false);
        assert!(!any(&void));
        paint(&mut pixmap, &view, &frame(), &void);
        assert_eq!(pixmap.data(), before.as_slice());
    }

    #[test]
    fn void_cells_paint_exactly_their_pixels() {
        let mut pixmap = filled();
        let view = View::new(&frame(), [0.0, 0.0]);
        let mut void = Grid::filled(4, 4, false);
        void.set(1, 2, true);
        assert!(any(&void));
        paint(&mut pixmap, &view, &frame(), &void);
        let (pixels, _) = pixmap.data().as_chunks::<4>();
        for y in 0..8 {
            for x in 0..8 {
                let expected = if (y / 2, x / 2) == (1, 2) {
                    palette::VOID
                } else {
                    [10, 20, 30]
                };
                assert_eq!(pixels[y * 8 + x][..3], expected, "({x}, {y})");
            }
        }
    }

    #[test]
    fn an_offset_view_leaves_the_margin_alone() {
        let mut pixmap = Pixmap::new(8, 11).unwrap();
        let view = View::new(&frame(), [0.0, 3.0]);
        paint(&mut pixmap, &view, &frame(), &Grid::filled(4, 4, true));
        let (pixels, _) = pixmap.data().as_chunks::<4>();
        assert_eq!(pixels[2 * 8], [0; 4], "the top margin");
        assert_eq!(pixels[3 * 8][..3], palette::VOID);
        assert_eq!(pixels[10 * 8][..3], palette::VOID);
    }
}
