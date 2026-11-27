use i_overlay::core::solver::{Precision, Strategy};
use sha2::{Digest, Sha256};

use super::*;
use crate::rng::StageRng;

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

/// An axis-aligned square with positive winding (x east, y south).
fn square(x: i32, y: i32, side: i32) -> Polygon {
    Polygon {
        outer: vec![
            p(x, y),
            p(x + side, y),
            p(x + side, y + side),
            p(x, y + side),
        ],
        holes: Vec::new(),
    }
}

#[test]
fn union_of_two_overlapping_squares_is_one_polygon() {
    let a = [square(0, 0, 32)];
    let b = [square(16, 16, 32)];
    let got = union(&a, &b);
    let want = Polygon {
        outer: vec![
            p(0, 0),
            p(32, 0),
            p(32, 16),
            p(48, 16),
            p(48, 48),
            p(16, 48),
            p(16, 32),
            p(0, 32),
        ],
        holes: Vec::new(),
    };
    assert_eq!(got, vec![want]);
    assert!(twice_area(&got[0].outer) > 0);
}

#[test]
fn difference_with_an_inner_square_gives_a_negative_hole() {
    let got = difference(&[square(0, 0, 48)], &[square(16, 16, 16)]);
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].holes,
        vec![vec![p(16, 16), p(16, 32), p(32, 32), p(32, 16)]]
    );
    assert!(twice_area(&got[0].holes[0]) < 0);
}

#[test]
fn intersection_of_two_squares_is_their_overlap() {
    let got = intersection(&[square(0, 0, 32)], &[square(16, 16, 32)]);
    assert_eq!(got, vec![square(16, 16, 16)]);
}

#[test]
fn an_inset_square_shrinks_by_the_offset() {
    let got = offset(&[square(0, 0, 32)], -4).expect("in range");
    assert_eq!(got, vec![square(4, 4, 24)]);
}

#[test]
fn an_outset_square_with_a_miter_join_grows_by_the_offset() {
    let got = offset(&[square(0, 0, 32)], 4).expect("in range");
    assert_eq!(got, vec![square(-4, -4, 40)]);
}

#[test]
fn slicing_a_square_by_a_cross_gives_four_faces() {
    let paths = vec![vec![p(-8, 16), p(40, 16)], vec![p(16, -8), p(16, 40)]];
    let got = slice(&[square(0, 0, 32)], &paths);
    assert_eq!(got.len(), 4);
    let mut areas: Vec<i128> = got.iter().map(|g| twice_area(&g.outer)).collect();
    areas.sort_unstable();
    assert_eq!(areas, vec![2 * 256; 4]);
    // Sorted by the first point of the outer ring.
    let firsts: Vec<Point> = got.iter().map(|g| g.outer[0]).collect();
    let mut sorted = firsts.clone();
    sorted.sort_unstable();
    assert_eq!(firsts, sorted);
}

/// Random lattice polygons from integer direction tables (no trigonometry), positive winding,
/// inside a 1 km square.
fn random_polygons(rng: &mut StageRng, n: usize) -> Vec<Polygon> {
    const D: [(i32, i32); 16] = [
        (1000, 0),
        (924, 383),
        (707, 707),
        (383, 924),
        (0, 1000),
        (-383, 924),
        (-707, 707),
        (-924, 383),
        (-1000, 0),
        (-924, -383),
        (-707, -707),
        (-383, -924),
        (0, -1000),
        (383, -924),
        (707, -707),
        (924, -383),
    ];
    let mut below = |lo: i32, hi: i32| -> i32 {
        lo + i32::try_from(rng.below(u64::try_from(hi - lo).unwrap_or(1))).unwrap_or(0)
    };
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let cx = below(800, 15_200);
        let cy = below(800, 15_200);
        let k = usize::try_from(below(3, 9)).unwrap_or(3);
        let start = usize::try_from(below(0, 16)).unwrap_or(0);
        let mut outer = Vec::with_capacity(k);
        for i in 0..k {
            let d = D[(start + i * 16 / k) % 16];
            let rad = below(80, 700);
            outer.push(p(cx + d.0 * rad / 1000, cy + d.1 * rad / 1000));
        }
        if twice_area(&outer) > 0 {
            out.push(Polygon {
                outer,
                holes: Vec::new(),
            });
        }
    }
    out
}

fn hash_into(hasher: &mut Sha256, polygons: &[Polygon]) {
    let json = serde_json::to_vec(polygons).expect("polygons serialise");
    hasher.update((json.len() as u64).to_le_bytes());
    hasher.update(json);
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[test]
fn the_probe_polygons_hash_the_same() {
    let mut rng = StageRng::for_key(0x00C0_FFEE, "overlay-probe");
    let polys = random_polygons(&mut rng, 400);
    let (a, b) = polys.split_at(polys.len() / 2);
    let mut hasher = Sha256::new();

    let all = union(&polys, &[]);
    assert!(all.len() > 10);
    hash_into(&mut hasher, &all);
    let diff = difference(a, b);
    hash_into(&mut hasher, &diff);
    let block = Polygon {
        outer: vec![
            p(3000, 2000),
            p(12000, 4000),
            p(11000, 13000),
            p(2500, 11000),
        ],
        holes: Vec::new(),
    };
    hash_into(&mut hasher, &intersection(&polys, &[block]));
    let inset = offset(&all, -48).expect("in range");
    let outset = offset(&diff, 16).expect("in range");
    assert!(!inset.is_empty() && !outset.is_empty());
    hash_into(&mut hasher, &inset);
    hash_into(&mut hasher, &outset);
    let streets = vec![
        vec![p(-10, 5000), p(16010, 5300)],
        vec![p(-10, 11000), p(16010, 10500)],
        vec![p(6000, -10), p(6500, 16010)],
        vec![p(11000, -10), p(10000, 16010)],
        vec![p(0, 0), p(16000, 16000)],
        vec![p(8000, 11000), p(8000, 14000)],
    ];
    hash_into(&mut hasher, &slice(&[square(0, 0, 16000)], &streets));

    assert_eq!(
        hex(&hasher.finalize()),
        "aae13fcbc41ac641c414a14295a7b33a045b3f91f487402434845d90dd0622c2"
    );
}

#[test]
fn the_solver_is_high_precision_and_single_threaded() {
    let s = solver();
    assert!(matches!(s.strategy, Strategy::Auto));
    assert_eq!(s.precision, Precision::HIGH);
    assert!(s.multithreading.is_none());
}

#[test]
fn an_inset_larger_than_the_polygon_gives_nothing() {
    assert_eq!(offset(&[square(0, 0, 32)], -40), Ok(Vec::new()));
}

#[test]
fn an_offset_beyond_the_engine_range_is_an_error() {
    let big = square(-(1 << 29), -(1 << 29), 1 << 30);
    let got = offset(&[square(0, 0, 32), big], 1 << 27);
    assert_eq!(
        got,
        Err(OverlayError::OffsetOutOfRange {
            polygon: 1,
            by: 1 << 27
        })
    );
}

fn framed() -> Polygon {
    // 64 square with a 16 square hole in the middle, hole wound negative.
    Polygon {
        outer: square(0, 0, 64).outer,
        holes: vec![vec![p(24, 24), p(24, 40), p(40, 40), p(40, 24)]],
    }
}

#[test]
fn offset_moves_a_hole_inwards_when_growing() {
    let got = offset(&[framed()], 4).expect("in range");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].outer, square(-4, -4, 72).outer);
    assert_eq!(
        got[0].holes,
        vec![vec![p(28, 28), p(28, 36), p(36, 36), p(36, 28)]]
    );
    assert!(twice_area(&got[0].holes[0]) < 0);
}

#[test]
fn slicing_a_polygon_with_a_hole_keeps_the_hole_in_its_face() {
    // A line through the left part only: the face on the right keeps the hole.
    let got = slice(&[framed()], &[vec![p(8, -8), p(8, 72)]]);
    assert_eq!(got.len(), 2);
    let with_hole: Vec<_> = got.iter().filter(|g| !g.holes.is_empty()).collect();
    assert_eq!(with_hole.len(), 1);
    assert_eq!(with_hole[0].holes.len(), 1);
}
