use super::*;

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn square() -> Vec<Point> {
    vec![p(0, 0), p(160, 0), p(160, 160), p(0, 160)]
}

#[test]
fn bisector_of_a_right_corner_runs_at_45_degrees() {
    // Corner (160, 0): inner direction (-1, 1) / sqrt 2; 100 units reach (89.29, 70.71).
    assert_eq!(
        bisector_cut(&square(), 1, 100),
        Some((p(160, 0), p(89, 71)))
    );
    assert_eq!(bisector_cut(&square(), 0, 100), Some((p(0, 0), p(71, 71))));
}

#[test]
fn a_straight_corner_gets_no_cut() {
    let ring = [p(0, 0), p(80, 0), p(160, 0), p(160, 160), p(0, 160)];
    assert_eq!(bisector_cut(&ring, 1, 100), None);
    // 1 unit of bulge over 3200 (0.036 degrees) is within the tolerance ...
    let near = [p(0, 0), p(3200, -1), p(6400, 0), p(6400, 6400), p(0, 6400)];
    assert_eq!(bisector_cut(&near, 1, 100), None);
    // ... 2 units (0.072 degrees) is not.
    let bent = [p(0, 0), p(3200, -2), p(6400, 0), p(6400, 6400), p(0, 6400)];
    assert!(bisector_cut(&bent, 1, 100).is_some());
}

#[test]
fn a_reflex_corner_gets_no_cut() {
    let l_shape = [
        p(0, 0),
        p(160, 0),
        p(160, 80),
        p(80, 80),
        p(80, 160),
        p(0, 160),
    ];
    assert_eq!(bisector_cut(&l_shape, 3, 50), None);
    assert!(bisector_cut(&l_shape, 2, 50).is_some());
}

#[test]
fn out_of_range_inputs_give_none() {
    assert_eq!(bisector_cut(&square(), 4, 10), None);
    assert_eq!(bisector_cut(&square(), 1, 0), None);
    assert_eq!(bisector_cut(&square()[..2], 0, 10), None);
}

#[test]
fn straightness_near_the_lattice_cap_is_exact() {
    let cap = 1 << 30;
    // 1 unit of bulge over 2^30 is straight.
    let flat = [p(-cap, 0), p(0, -1), p(cap, 0), p(cap, cap), p(-cap, cap)];
    assert_eq!(bisector_cut(&flat, 1, 1000), None);
    // 10^7 units of bulge: (|cross| * 1000)^2 exceeds u128, so this takes the 256-bit path.
    let bent = [
        p(-cap, 0),
        p(0, -10_000_000),
        p(cap, 0),
        p(cap, cap),
        p(-cap, cap),
    ];
    let (start, end) = bisector_cut(&bent, 1, 1000).expect("a clear bend gets a cut");
    assert_eq!(start, p(0, -10_000_000));
    assert!(end.y > start.y, "the cut runs into the polygon");
}
