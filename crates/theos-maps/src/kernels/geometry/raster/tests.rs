//! Tests of `cells_of` on hand-made polygons. Everything here is synthetic.

use super::*;
use crate::kernels::geometry::lattice::Polygon;

/// A 10 x 10 frame of 4 m cells: centres at 2, 6, 10, … m (32, 96, 160, … units).
const FRAME: MapFrame = MapFrame {
    rows: 10,
    cols: 10,
    cell_m: 4.0,
};

fn poly(points: &[(i32, i32)]) -> Polygon {
    Polygon {
        outer: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        holes: Vec::new(),
    }
}

#[test]
fn a_cell_counts_when_its_centre_is_inside_or_on_the_boundary() {
    // From x 32 (the centre of column 0) to x 100, y 0 to 40: the centres of columns 0 and 1
    // (32 on the boundary, 96 inside) in row 0 (centre 32).
    let square = poly(&[(32, 0), (100, 0), (100, 40), (32, 40)]);
    assert_eq!(cells_of(&square, &FRAME), vec![0, 1]);
    // Just past the centre of column 0: it no longer counts.
    let past = poly(&[(33, 0), (100, 0), (100, 40), (33, 40)]);
    assert_eq!(cells_of(&past, &FRAME), vec![1]);
}

#[test]
fn a_polygon_between_centres_covers_nothing() {
    let thin = poly(&[(40, 40), (90, 40), (90, 90), (40, 90)]);
    assert_eq!(cells_of(&thin, &FRAME), Vec::<usize>::new());
}

#[test]
fn a_hole_takes_its_inner_centres_but_not_those_on_its_edge() {
    // Rows and columns 0..=4 (centres 32..=288); the hole's edge runs through the centres of
    // row 2 and column 2 and 3; only the centres strictly inside the hole drop out (none here:
    // the hole spans 160..224, whose inner centres are none, its edge centres stay).
    let mut ring = poly(&[(0, 0), (320, 0), (320, 320), (0, 320)]);
    ring.holes.push(vec![
        Point::new(160, 160),
        Point::new(160, 288),
        Point::new(288, 288),
        Point::new(288, 160),
    ]);
    let cells = cells_of(&ring, &FRAME);
    // Centre (224, 224) = row 3, column 3, lies strictly inside the hole.
    assert!(!cells.contains(&33));
    // Centre (160, 160) = row 2, column 2, lies on the hole's edge.
    assert!(cells.contains(&22));
    assert_eq!(cells.len(), 25 - 1);
}

#[test]
fn cells_past_the_frame_are_left_out() {
    let big = poly(&[(-1000, -1000), (100_000, -1000), (100_000, 40), (-1000, 40)]);
    assert_eq!(cells_of(&big, &FRAME), (0..10).collect::<Vec<_>>());
}

#[test]
fn a_point_lies_in_the_cell_that_holds_it() {
    assert_eq!(cell_of(Point::new(0, 0), &FRAME), Some(0));
    assert_eq!(cell_of(Point::new(64, 63), &FRAME), Some(1));
    assert_eq!(cell_of(Point::new(63, 64), &FRAME), Some(10));
    assert_eq!(cell_of(Point::new(639, 639), &FRAME), Some(99));
    assert_eq!(cell_of(Point::new(640, 0), &FRAME), None);
    assert_eq!(cell_of(Point::new(-1, 0), &FRAME), None);
}
