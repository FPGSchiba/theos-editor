use super::*;
use crate::kernels::geometry::lattice::twice_area;

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

#[test]
fn hull_of_a_square_with_inner_points() {
    let pts = [
        p(40, 40),
        p(0, 0),
        p(160, 160),
        p(80, 80),
        p(160, 0),
        p(0, 160),
        p(0, 0),
    ];
    let hull = convex_hull(&pts);
    assert_eq!(hull, vec![p(0, 0), p(160, 0), p(160, 160), p(0, 160)]);
    assert_eq!(twice_area(&hull), 2 * 160 * 160);
}

#[test]
fn hull_drops_collinear_points() {
    let pts = [
        p(0, 0),
        p(80, 0),
        p(160, 0),
        p(160, 80),
        p(160, 160),
        p(0, 160),
        p(0, 80),
    ];
    assert_eq!(
        convex_hull(&pts),
        vec![p(0, 0), p(160, 0), p(160, 160), p(0, 160)]
    );
}

#[test]
fn hull_of_degenerate_inputs() {
    assert_eq!(convex_hull(&[]).len(), 0);
    assert_eq!(convex_hull(&[p(3, 4), p(3, 4)]), vec![p(3, 4)]);
    assert_eq!(
        convex_hull(&[p(0, 0), p(2, 2), p(1, 1), p(2, 2)]),
        vec![p(0, 0), p(2, 2)]
    );
}
