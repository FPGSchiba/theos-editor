use std::cmp::Ordering;

use super::lattice::*;
use super::predicates::*;

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn q(x: i128, y: i128, den: i128) -> PointQ {
    PointQ { x, y, den }
}

#[test]
fn snap_rounds_half_away_from_zero() {
    assert_eq!(snap(0.03125), Ok(1));
    assert_eq!(snap(-0.03125), Ok(-1));
    assert_eq!(snap(0.09375), Ok(2));
    assert_eq!(snap(2400.0), Ok(38_400));
}

#[test]
fn a_134_km_window_fits_and_a_larger_one_is_refused() {
    assert_eq!(snap(134_000.0), Ok(2_144_000));
    assert!(matches!(
        snap(134_218_000.0),
        Err(LatticeError::OutOfRange { .. })
    ));
    assert!(matches!(
        snap(f64::NAN),
        Err(LatticeError::OutOfRange { .. })
    ));
    assert!(matches!(
        snap(f64::INFINITY),
        Err(LatticeError::OutOfRange { .. })
    ));
    // The cap itself is allowed, one unit beyond it is not.
    assert_eq!(snap(67_108_864.0), Ok(1 << 30));
    assert!(snap(67_108_864.062_5).is_err());
    assert_eq!(snap(-67_108_864.0), Ok(-(1 << 30)));
}

#[test]
fn to_m_is_exact() {
    assert_eq!(to_m(1).to_bits(), 0.0625_f64.to_bits());
    assert_eq!(to_m(38_400).to_bits(), 2400.0_f64.to_bits());
    assert_eq!(point_m(p(16, -8)), [1.0, -0.5]);
}

#[test]
fn orientation_and_crossings_use_integers() {
    let m = i32::MAX;
    assert_eq!(orient(p(0, 0), p(4, 0), p(0, 4)), Ordering::Greater);
    assert_eq!(orient(p(0, 0), p(4, 0), p(0, -4)), Ordering::Less);
    assert_eq!(orient(p(0, 0), p(4, 4), p(8, 8)), Ordering::Equal);
    // Differences reach 2^32: no overflow.
    assert_eq!(orient(p(-m, -m), p(m, -m), p(m, m)), Ordering::Greater);
    assert_eq!(orient(p(-m, -m), p(m, m), p(0, 0)), Ordering::Equal);

    // Proper.
    assert_eq!(
        segments(p(0, 0), p(4, 4), p(0, 4), p(4, 0)),
        Crossing::Proper(q(2, 2, 1))
    );
    assert_eq!(
        segments(p(0, 0), p(3, 0), p(1, -1), p(2, 1)),
        Crossing::Proper(q(3, 0, 2))
    );
    // Touching: endpoint on the interior of the other, and shared endpoint.
    assert_eq!(
        segments(p(0, 0), p(4, 0), p(2, 0), p(2, 5)),
        Crossing::Touch(q(2, 0, 1))
    );
    assert_eq!(
        segments(p(0, 0), p(4, 0), p(4, 0), p(8, 3)),
        Crossing::Touch(q(4, 0, 1))
    );
    // Collinear: overlap, end-to-end touch, gap.
    assert_eq!(
        segments(p(0, 0), p(4, 0), p(2, 0), p(8, 0)),
        Crossing::Overlap
    );
    assert_eq!(
        segments(p(0, 0), p(4, 0), p(4, 0), p(8, 0)),
        Crossing::Touch(q(4, 0, 1))
    );
    assert_eq!(segments(p(0, 0), p(4, 0), p(5, 0), p(8, 0)), Crossing::None);
    // Parallel and plain misses.
    assert_eq!(segments(p(0, 0), p(4, 0), p(0, 1), p(4, 1)), Crossing::None);
    assert_eq!(segments(p(0, 0), p(1, 1), p(3, 0), p(0, 3)), Crossing::None);
    // Degenerate segment: a point on, and off, a segment.
    assert_eq!(
        segments(p(2, 0), p(2, 0), p(0, 0), p(4, 0)),
        Crossing::Touch(q(2, 0, 1))
    );
    assert_eq!(segments(p(2, 1), p(2, 1), p(0, 0), p(4, 0)), Crossing::None);
    // Collinear on a vertical and a diagonal line, with reversed endpoints and arguments.
    assert_eq!(
        segments(p(0, 0), p(0, 4), p(0, 2), p(0, 8)),
        Crossing::Overlap
    );
    assert_eq!(
        segments(p(0, 4), p(0, 0), p(0, 8), p(0, 2)),
        Crossing::Overlap
    );
    assert_eq!(
        segments(p(0, 2), p(0, 8), p(0, 0), p(0, 4)),
        Crossing::Overlap
    );
    assert_eq!(
        segments(p(0, 0), p(4, 4), p(4, 4), p(8, 8)),
        Crossing::Touch(q(4, 4, 1))
    );
    assert_eq!(
        segments(p(8, 8), p(4, 4), p(4, 4), p(0, 0)),
        Crossing::Touch(q(4, 4, 1))
    );
    assert_eq!(
        segments(p(4, 4), p(0, 0), p(8, 8), p(4, 4)),
        Crossing::Touch(q(4, 4, 1))
    );
    assert_eq!(segments(p(0, 0), p(2, 2), p(3, 3), p(5, 5)), Crossing::None);
    assert_eq!(
        segments(p(0, 0), p(6, 6), p(2, 2), p(9, 9)),
        Crossing::Overlap
    );
    // An endpoint of either segment lying on the other.
    let touch = Crossing::Touch(q(2, 0, 1));
    assert_eq!(segments(p(0, 0), p(4, 0), p(2, 5), p(2, 0)), touch);
    assert_eq!(segments(p(2, 0), p(2, 5), p(0, 0), p(4, 0)), touch);
    assert_eq!(segments(p(2, 5), p(2, 0), p(0, 0), p(4, 0)), touch);
    assert_eq!(segments(p(0, 0), p(4, 0), p(2, 0), p(2, 5)), touch);
    // A large crossing whose coordinates do not cancel: x = m / (2m - 1).
    assert_eq!(
        segments(p(-m, -m), p(m, m), p(-m, 0), p(m, 1)),
        Crossing::Proper(q(i128::from(m), i128::from(m), 2 * i128::from(m) - 1))
    );
    // Near i32::MAX: proper crossing with huge numerators, and a touch.
    assert_eq!(
        segments(p(-m, -m), p(m, m), p(-m, m), p(m, -m)),
        Crossing::Proper(q(0, 0, 1))
    );
    assert_eq!(
        segments(p(m, m - 2), p(m, m), p(m - 1, m - 1), p(m, m - 1)),
        Crossing::Touch(q(i128::from(m), i128::from(m) - 1, 1))
    );
}

#[test]
fn area_sign_follows_the_winding() {
    let sq = [p(0, 0), p(16, 0), p(16, 16), p(0, 16)];
    assert_eq!(twice_area(&sq), 512);
    let rev: Vec<Point> = sq.iter().rev().copied().collect();
    assert_eq!(twice_area(&rev), -512);
}

#[test]
fn contains_tells_inside_outside_boundary_and_holes() {
    let poly = Polygon {
        outer: vec![p(0, 0), p(16, 0), p(16, 16), p(0, 16)],
        holes: vec![vec![p(4, 4), p(4, 8), p(8, 8), p(8, 4)]],
    };
    assert!(twice_area(&poly.holes[0]) < 0);
    assert_eq!(contains(&poly, p(2, 2)), Containment::Inside);
    assert_eq!(contains(&poly, p(6, 6)), Containment::Outside);
    assert_eq!(contains(&poly, p(4, 6)), Containment::Boundary);
    assert_eq!(contains(&poly, p(0, 0)), Containment::Boundary);
    assert_eq!(contains(&poly, p(16, 8)), Containment::Boundary);
    assert_eq!(contains(&poly, p(20, 8)), Containment::Outside);
    assert_eq!(contains(&poly, p(-1, 8)), Containment::Outside);
    assert_eq!(contains(&poly, p(10, 8)), Containment::Inside);
}

#[test]
fn contains_handles_vertices_and_rays_through_vertices() {
    let poly = Polygon {
        outer: vec![p(0, 0), p(16, 0), p(16, 16), p(0, 16)],
        holes: vec![vec![p(4, 4), p(4, 8), p(8, 8), p(8, 4)]],
    };
    assert_eq!(contains(&poly, p(4, 4)), Containment::Boundary);
    assert_eq!(contains(&poly, p(8, 8)), Containment::Boundary);
    assert_eq!(contains(&poly, p(16, 16)), Containment::Boundary);
    // A diamond: rays at y = 8 pass exactly through the vertices (0, 8) and (16, 8).
    let diamond = Polygon {
        outer: vec![p(8, 0), p(16, 8), p(8, 16), p(0, 8)],
        holes: vec![],
    };
    assert!(twice_area(&diamond.outer) > 0);
    assert_eq!(contains(&diamond, p(4, 8)), Containment::Inside);
    assert_eq!(contains(&diamond, p(-4, 8)), Containment::Outside);
    assert_eq!(contains(&diamond, p(20, 8)), Containment::Outside);
    assert_eq!(contains(&diamond, p(8, 8)), Containment::Inside);
    assert_eq!(contains(&diamond, p(0, 8)), Containment::Boundary);
}

#[test]
fn from_m_snaps_both_coordinates_and_rejects_out_of_range() {
    assert_eq!(from_m([1.0, -0.5]), Ok(Point::new(16, -8)));
    assert!(from_m([0.0, f64::NAN]).is_err());
    assert!(from_m([1.0e12, 0.0]).is_err());
}

#[test]
fn dist2_is_exact_and_symmetric() {
    let (a, b) = (Point::new(i32::MIN, 3), Point::new(i32::MAX, -4));
    let dx = i128::from(i32::MAX) - i128::from(i32::MIN);
    assert_eq!(dist2(a, b), dx * dx + 49);
    assert_eq!(dist2(a, b), dist2(b, a));
    assert_eq!(dist2(a, a), 0);
}

#[test]
fn length_m_sums_segments_in_order() {
    let line = [Point::new(0, 0), Point::new(48, 0), Point::new(48, 64)];
    assert!((length_m(&line) - 7.0).abs() < 1e-12);
    assert!(length_m(&line[..1]).abs() < 1e-12);
    assert!(length_m(&[]).abs() < 1e-12);
}

#[test]
fn dist_m_is_the_hypot_of_the_metre_differences() {
    assert!((dist_m(Point::new(0, 0), Point::new(48, 64)) - 5.0).abs() < 1e-12);
    assert_eq!(
        dist_m(Point::new(3, 4), Point::new(-9, 7)),
        dist_m(Point::new(-9, 7), Point::new(3, 4))
    );
}

#[test]
fn area_m2_is_twice_area_over_512_and_saturates() {
    // A 4 m x 8 m rectangle: twice its area is 2 * 32 m2 * 256 units2 per m2.
    assert_eq!(area_m2(2 * 32 * 256), 32.0);
    assert_eq!(area_m2(0), 0.0);
    assert_eq!(area_m2(-2 * 256), -1.0);
    assert_eq!(area_m2(i128::MAX), area_m2(i128::from(i64::MAX)));
    assert_eq!(area_m2(i128::MIN), area_m2(i128::from(i64::MIN)));
}
