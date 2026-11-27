use super::*;
use crate::kernels::geometry::lattice::Point;

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn q(x: i128, y: i128) -> PointQ {
    PointQ { x, y, den: 1 }
}

fn sorted(mut c: Vec<PointQ>) -> Vec<(i128, i128, i128)> {
    c.sort_by_key(|c| (c.y, c.x));
    c.iter().map(|c| (c.x, c.y, c.den)).collect()
}

#[test]
fn min_box_of_an_axis_rectangle_is_itself() {
    let b = min_area_box(&[p(0, 0), p(160, 0), p(160, 80), p(0, 80)]);
    assert_eq!(b.corners, [q(0, 0), q(160, 0), q(160, 80), q(0, 80)]);
    assert_eq!(b.long_axis, (160, 0));
    assert_eq!(b.twice_area, 2 * 160 * 80);
}

#[test]
fn min_box_of_a_rotated_rectangle_matches_its_corners() {
    // Sides (80, 60) (length 100) and (-30, 40) (length 50): a 3-4-5 rectangle.
    let corners = [p(100, 0), p(180, 60), p(150, 100), p(70, 40)];
    let b = min_area_box(&corners);
    let want: Vec<PointQ> = corners.iter().map(|c| q(c.x.into(), c.y.into())).collect();
    assert_eq!(sorted(b.corners.to_vec()), sorted(want));
    assert_eq!(b.twice_area, 2 * 100 * 50);
    let (ax, ay) = b.long_axis;
    assert_eq!(ax * 60 - ay * 80, 0, "long axis is parallel to (80, 60)");
    assert_ne!(ax, 0);
}

#[test]
fn min_box_matches_a_brute_force_search_over_random_hulls() {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move |m: i32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        i32::try_from(state % u64::try_from(m).unwrap_or(1)).unwrap_or(0) - m / 2
    };
    for _ in 0..60 {
        let pts: Vec<Point> = (0..14).map(|_| p(next(2000), next(2000))).collect();
        let hull = convex_hull(&pts);
        if hull.len() < 3 {
            continue;
        }
        let mut best = i128::MAX;
        for i in 0..hull.len() {
            let (from, to) = (hull[i], hull[(i + 1) % hull.len()]);
            let (dx, dy) = (i128::from(to.x - from.x), i128::from(to.y - from.y));
            let len_sq = dx * dx + dy * dy;
            let along = |c: &Point| dx * i128::from(c.x - from.x) + dy * i128::from(c.y - from.y);
            let across = |c: &Point| dx * i128::from(c.y - from.y) - dy * i128::from(c.x - from.x);
            let span = |f: &dyn Fn(&Point) -> i128| {
                hull.iter().map(f).max().unwrap_or(0) - hull.iter().map(f).min().unwrap_or(0)
            };
            best = best.min(2 * span(&along) * span(&across) / len_sq);
        }
        assert_eq!(min_area_box(&pts).twice_area, best);
    }
}

#[test]
fn min_box_of_collinear_points_is_flat() {
    let b = min_area_box(&[p(0, 0), p(10, 10), p(5, 5)]);
    assert_eq!(b.twice_area, 0);
    assert_eq!(b.long_axis, (10, 10));
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Whether every point lies inside or on the box, exactly. Corners are reduced separately, so
/// they are brought to their least common denominator first.
fn encloses(b: &OrientedBox, pts: &[Point]) -> bool {
    let den = b.corners.iter().fold(1, |l, c| l / gcd(l, c.den) * c.den);
    let scaled: Vec<(i128, i128)> = b
        .corners
        .iter()
        .map(|c| (c.x * (den / c.den), c.y * (den / c.den)))
        .collect();
    (0..4).all(|i| {
        let (c0, c1) = (scaled[i], scaled[(i + 1) % 4]);
        pts.iter().all(|p| {
            let (px, py) = (i128::from(p.x) * den, i128::from(p.y) * den);
            (c1.0 - c0.0) * (py - c0.1) - (c1.1 - c0.1) * (px - c0.0) >= 0
        })
    })
}

fn brute_twice_area(pts: &[Point]) -> i128 {
    let hull = convex_hull(pts);
    let mut best = i128::MAX;
    for i in 0..hull.len() {
        let (from, to) = (hull[i], hull[(i + 1) % hull.len()]);
        let (dx, dy) = (i128::from(to.x - from.x), i128::from(to.y - from.y));
        let len_sq = dx * dx + dy * dy;
        let span = |f: &dyn Fn(&Point) -> i128| {
            hull.iter().map(f).max().unwrap_or(0) - hull.iter().map(f).min().unwrap_or(0)
        };
        let along = |c: &Point| dx * i128::from(c.x - from.x) + dy * i128::from(c.y - from.y);
        let across = |c: &Point| dx * i128::from(c.y - from.y) - dy * i128::from(c.x - from.x);
        best = best.min(2 * span(&along) * span(&across) / len_sq);
    }
    best
}

#[test]
fn a_large_rotated_rectangle_near_the_lattice_cap_is_exact() {
    // 3-4-5 rectangle: sides (400M, 300M) (length 500M) and (-150M, 200M) (length 250M), with
    // corners within 2^30. The area comparison needs the 256-bit path.
    let m = 1_000_000;
    let corners = [
        p(-200 * m, -400 * m),
        p(200 * m, -100 * m),
        p(50 * m, 100 * m),
        p(-350 * m, -200 * m),
    ];
    let b = min_area_box(&corners);
    let want: Vec<PointQ> = corners.iter().map(|c| q(c.x.into(), c.y.into())).collect();
    assert_eq!(sorted(b.corners.to_vec()), sorted(want));
    assert_eq!(b.twice_area, 2 * 500 * 250 * i128::from(m) * i128::from(m));
    let (ax, ay) = b.long_axis;
    assert_eq!(ax * 3 - ay * 4, 0, "long axis is parallel to (4, 3)");
    assert_ne!(ax, 0);
    assert!(encloses(&b, &corners));
}

#[test]
fn a_trapezoid_and_a_hexagon_with_parallel_edges_are_boxed_minimally() {
    let trapezoid = [p(0, 0), p(400, 0), p(300, 100), p(100, 100)];
    let b = min_area_box(&trapezoid);
    assert_eq!(b.corners, [q(0, 0), q(400, 0), q(400, 100), q(0, 100)]);
    assert_eq!(b.twice_area, 2 * 400 * 100);

    let hexagon = [
        p(100, 0),
        p(300, 0),
        p(400, 150),
        p(300, 300),
        p(100, 300),
        p(0, 150),
    ];
    let b = min_area_box(&hexagon);
    assert_eq!(b.twice_area, brute_twice_area(&hexagon));
    assert!(encloses(&b, &hexagon));
}

#[test]
fn a_many_vertex_hull_is_boxed_minimally_and_enclosed() {
    // Points on a parabola are all hull vertices.
    let pts: Vec<Point> = (-20..=20).map(|i| p(i * 10, i * i)).collect();
    assert_eq!(convex_hull(&pts).len(), pts.len());
    let b = min_area_box(&pts);
    assert_eq!(b.twice_area, brute_twice_area(&pts));
    assert!(encloses(&b, &pts));
}

#[test]
fn the_first_hull_edge_wins_a_tie() {
    // All four edges of a square give the same area; the box starts at the first edge.
    let b = min_area_box(&[p(160, 160), p(0, 160), p(160, 0), p(0, 0)]);
    assert_eq!(b.corners, [q(0, 0), q(160, 0), q(160, 160), q(0, 160)]);
    assert_eq!(b.long_axis, (160, 0));
}

#[test]
fn random_boxes_enclose_their_points() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |m: i32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        i32::try_from(state % u64::try_from(m).unwrap_or(1)).unwrap_or(0) - m / 2
    };
    for _ in 0..40 {
        let pts: Vec<Point> = (0..20).map(|_| p(next(3000), next(3000))).collect();
        assert!(encloses(&min_area_box(&pts), &pts));
    }
}
