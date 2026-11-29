//! Where the plan puts a landmark's name: at the first of four places around its mark (up
//! right, down right, up left, down left) whose box overlaps no name placed before; a name with
//! no free place is left out, so names never cover each other.

use super::super::truth::NAME_PAD_PX;
use crate::kernels::num::to_f32;

/// The share of the mark's size between the mark's centre and its name, both ways.
const OFFSET_SHARE: f64 = 0.9;
/// The share of the name's size above the baseline.
const ASCENT: f32 = 0.8;
/// The share of the name's size below the baseline.
const DESCENT: f32 = 0.2;

/// The boxes `[x0, y0, x1, y1]` (pixels) of the names placed so far.
#[derive(Debug, Default)]
pub(super) struct Labels {
    /// The boxes, in the order placed.
    boxes: Vec<[f32; 4]>,
}

impl Labels {
    /// The baseline origin of a name `width` pixels wide and `size` pixels high beside a mark of
    /// `mark_px` at `at`, and keeps its box; `None` when every place overlaps an earlier name.
    pub(super) fn place(
        &mut self,
        at: [f64; 2],
        mark_px: f64,
        width: f32,
        size: f32,
    ) -> Option<[f32; 2]> {
        let off = mark_px * OFFSET_SHARE;
        let right = to_f32(at[0] + off);
        let left = to_f32(at[0] - off) - width;
        let up = to_f32(at[1] - off);
        let down = to_f32(at[1] + off) + size * ASCENT;
        [[right, up], [right, down], [left, up], [left, down]]
            .into_iter()
            .find_map(|origin| {
                let rect = bounds(origin, width, size);
                let free = self.boxes.iter().all(|b| !overlaps(b, &rect));
                free.then(|| {
                    self.boxes.push(rect);
                    origin
                })
            })
    }
}

/// The box of a name with its baseline at `origin`, padding included.
fn bounds(origin: [f32; 2], width: f32, size: f32) -> [f32; 4] {
    [
        origin[0] - NAME_PAD_PX,
        origin[1] - size * ASCENT - NAME_PAD_PX,
        origin[0] + width + NAME_PAD_PX,
        origin[1] + size * DESCENT + NAME_PAD_PX,
    ]
}

/// Whether two boxes share an area (touching edges do not count).
fn overlaps(a: &[f32; 4], b: &[f32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_name_goes_up_and_to_the_right_of_its_mark() {
        let mut labels = Labels::default();
        let origin = labels.place([100.0, 100.0], 10.0, 40.0, 11.0).unwrap();
        assert_eq!(origin, [109.0, 91.0]);
    }

    #[test]
    fn names_at_one_point_take_the_four_places_then_are_left_out() {
        let mut labels = Labels::default();
        let placed: Vec<Option<[f32; 2]>> = (0..5)
            .map(|_| labels.place([100.0, 100.0], 10.0, 40.0, 11.0))
            .collect();
        let origins: Vec<[f32; 2]> = placed.iter().take(4).map(|o| o.unwrap()).collect();
        assert_eq!(
            origins,
            [
                [109.0, 91.0],
                [109.0, 109.0 + 11.0 * 0.8],
                [91.0 - 40.0, 91.0],
                [91.0 - 40.0, 109.0 + 11.0 * 0.8]
            ]
        );
        assert_eq!(placed[4], None, "no free place is left");
        for (i, a) in labels.boxes.iter().enumerate() {
            for b in &labels.boxes[i + 1..] {
                assert!(!overlaps(a, b), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn names_far_apart_both_keep_their_first_place() {
        let mut labels = Labels::default();
        assert_eq!(
            labels.place([100.0, 100.0], 10.0, 40.0, 11.0),
            Some([109.0, 91.0])
        );
        assert_eq!(
            labels.place([300.0, 100.0], 10.0, 40.0, 11.0),
            Some([309.0, 91.0])
        );
    }
}
