//! Tests of the tensor field and the tracer. Every field here is synthetic.

use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use super::*;
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, point_m, snap};
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::world::MapFrame;

const EPS: f64 = 1e-3;

fn frame(n: usize, cell_m: f64) -> MapFrame {
    MapFrame {
        rows: n,
        cols: n,
        cell_m,
    }
}

/// A field of `bases` on a flat, dry `n` x `n` window of 4 m cells without streets.
fn flat_field(n: usize, bases: &[(Basis, f64, f64)]) -> TensorField {
    let f = frame(n, 4.0);
    TensorField::build(
        bases,
        &Grid::filled(n, n, 100.0),
        &Grid::filled(n, n, 0),
        &StreetGraph::new(),
        None,
        &f,
        EPS,
    )
    .unwrap()
}

/// A trace that never stops by the caller's rule.
fn go(_: Point, _: Point) -> Stop {
    Stop::Go
}

/// A two-way trace that never stops by the caller's rule.
fn go2(_: Way, _: Point, _: Point) -> Stop {
    Stop::Go
}

fn lattice(m: [f64; 2]) -> Point {
    Point::new(snap(m[0]).unwrap(), snap(m[1]).unwrap())
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

#[test]
fn a_grid_basis_traces_straight_lines_at_its_angle() {
    let angle = 0.3;
    let field = flat_field(100, &[(Basis::Grid { angle }, 1.0, f64::INFINITY)]);
    let seed = [150.0, 180.0];
    let dir = initial_direction(&field, seed, [0.0, 0.0], true).unwrap();
    let line = trace(&field, seed, dir, true, 2.0, 150.0, &mut go);
    assert!(line.len() > 70, "{} vertices", line.len());
    let (u, n) = (
        [libm::cos(angle), libm::sin(angle)],
        [-libm::sin(angle), libm::cos(angle)],
    );
    let s = point_m(line[0]);
    for p in line.iter().map(|&p| point_m(p)) {
        let off = (p[0] - s[0]) * n[0] + (p[1] - s[1]) * n[1];
        assert!(off.abs() < 0.1, "{p:?} is {off} m off the line");
    }
    let e = point_m(*line.last().unwrap());
    let along = (e[0] - s[0]) * u[0] + (e[1] - s[1]) * u[1];
    assert!(along > 148.0, "ran {along} m along the angle");
    // The minor eigenvector runs across it.
    let minor = field.minor(200.0, 200.0, [0.0, 1.0]).unwrap();
    assert!((minor[0] * n[0] + minor[1] * n[1] - 1.0).abs() < 1e-9);
}

#[test]
fn a_radial_basis_traces_circles_around_its_centre() {
    let centre = [200.0, 200.0];
    let field = flat_field(100, &[(Basis::Radial { at: centre }, 1.0, f64::INFINITY)]);
    let radius = 60.0;
    let seed = [centre[0] + radius, centre[1]];
    let turn = 2.0 * std::f64::consts::PI * radius;
    let line = trace(&field, seed, [0.0, 1.0], true, 2.0, turn, &mut go);
    let mut swept = 0.0;
    for pair in line.windows(2) {
        let (a, b) = (point_m(pair[0]), point_m(pair[1]));
        let err = (dist(b, centre) - radius).abs();
        assert!(err < 0.5, "radius off by {err} m at {b:?}");
        let ta = libm::atan2(a[1] - centre[1], a[0] - centre[0]);
        let tb = libm::atan2(b[1] - centre[1], b[0] - centre[0]);
        let mut d = tb - ta;
        if d > std::f64::consts::PI {
            d -= 2.0 * std::f64::consts::PI;
        } else if d < -std::f64::consts::PI {
            d += 2.0 * std::f64::consts::PI;
        }
        swept += d;
    }
    assert!(
        swept.abs() > 2.0 * std::f64::consts::PI - 0.05,
        "swept {swept} rad"
    );
}

#[test]
fn the_sign_stays_continuous() {
    // A grid blended with rings turns the streets; no step may turn back.
    let field = flat_field(
        100,
        &[
            (Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY),
            (Basis::Radial { at: [250.0, 150.0] }, 1.5, 80.0),
        ],
    );
    for major in [true, false] {
        let line = trace_both_ways(
            &field,
            [120.0, 140.0],
            [200.0, 200.0],
            major,
            2.0,
            600.0,
            &mut go2,
        );
        assert!(line.len() > 50, "{} vertices", line.len());
        let pts: Vec<[f64; 2]> = line.iter().map(|&p| point_m(p)).collect();
        for w in pts.windows(3) {
            let d1 = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let d2 = [w[2][0] - w[1][0], w[2][1] - w[1][1]];
            assert!(
                d1[0] * d2[0] + d1[1] * d2[1] > 0.0,
                "turned back at {:?}",
                w[1]
            );
        }
    }
    // The eigenvector follows the previous direction's sign.
    let d = field.major(100.0, 100.0, [1.0, 0.0]).unwrap();
    let back = field.major(100.0, 100.0, [-d[0], -d[1]]).unwrap();
    assert_eq!(back, [-d[0], -d[1]]);
}

#[test]
fn degenerate_points_stop_the_line() {
    // East of x = 200 m the tensor vanishes.
    let f = frame(100, 4.0);
    let mut a = Grid::filled(100, 100, 1.0);
    for r in 0..100 {
        for c in 0..100 {
            if f.centre_m(r, c)[0] > 200.0 {
                a.set(r, c, 0.0);
            }
        }
    }
    let field = TensorField::from_parts(&f, a, Grid::filled(100, 100, 0.0), EPS).unwrap();
    assert!(field.major(300.0, 200.0, [1.0, 0.0]).is_none());
    let line = trace(
        &field,
        [100.0, 200.0],
        [1.0, 0.0],
        true,
        2.0,
        1000.0,
        &mut go,
    );
    let end = point_m(*line.last().unwrap());
    assert!(end[0] > 190.0 && end[0] < 204.0, "stopped at {end:?}");
    // A radial centre is degenerate too.
    let rings = flat_field(
        100,
        &[(Basis::Radial { at: [202.0, 202.0] }, 1.0, f64::INFINITY)],
    );
    assert!(rings.major(202.0, 202.0, [1.0, 0.0]).is_none());
}

#[test]
fn negative_zero_in_the_field_traces_like_positive_zero() {
    // Review Focus 7: a = −1, b = ±0 asks for vertical streets; atan2(−0, −1) = −π would flip
    // the eigenvector and, at a tie, the first step.
    let f = frame(50, 4.0);
    let a = Grid::filled(50, 50, -1.0);
    let pos = TensorField::from_parts(&f, a.clone(), Grid::filled(50, 50, 0.0), EPS).unwrap();
    let neg = TensorField::from_parts(&f, a, Grid::filled(50, 50, -0.0), EPS).unwrap();
    let seed = [100.0, 100.0];
    for major in [true, false] {
        let p = trace_both_ways(&pos, seed, seed, major, 2.0, 80.0, &mut go2);
        let n = trace_both_ways(&neg, seed, seed, major, 2.0, 80.0, &mut go2);
        assert!(p.len() > 30);
        assert_eq!(p, n, "major {major}");
        assert_eq!(
            initial_direction(&pos, seed, seed, major),
            initial_direction(&neg, seed, seed, major)
        );
    }
    assert_eq!(neg.at(37.0, 41.0).1.to_bits(), 0.0_f64.to_bits());
}

#[test]
fn the_first_step_points_away_from_the_centre_and_ties_go_east() {
    let field = flat_field(50, &[(Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY)]);
    assert_eq!(
        initial_direction(&field, [60.0, 100.0], [100.0, 100.0], true),
        Some([-1.0, 0.0])
    );
    assert_eq!(
        initial_direction(&field, [140.0, 100.0], [100.0, 100.0], true),
        Some([1.0, 0.0])
    );
    // A seed due south of the centre: the major line is square to "away", so it goes east.
    assert_eq!(
        initial_direction(&field, [100.0, 150.0], [100.0, 100.0], true),
        Some([1.0, 0.0])
    );
    // The minor line there points away (south).
    assert_eq!(
        initial_direction(&field, [100.0, 150.0], [100.0, 100.0], false),
        Some([0.0, 1.0])
    );
}

#[test]
fn a_line_is_traced_both_ways_from_its_seed() {
    let field = flat_field(50, &[(Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY)]);
    let line = trace_both_ways(
        &field,
        [100.0, 100.0],
        [0.0, 100.0],
        true,
        2.0,
        60.0,
        &mut go2,
    );
    let (first, last) = (point_m(line[0]), point_m(*line.last().unwrap()));
    assert!(line.contains(&lattice([100.0, 100.0])));
    assert!(first[0] < 100.0 && last[0] > 100.0, "{first:?} .. {last:?}");
    assert!(dist(first, last) <= 60.0 + 1e-9, "longer than max_len_m");
    assert!(dist(first, last) > 56.0);
    // The far way first in the line: from the west end towards the east (away from the centre).
    assert!(last[0] - 100.0 >= 100.0 - first[0] - 2.0);
}

#[test]
fn halt_drops_the_new_vertex_and_halt_and_join_keeps_it() {
    let field = flat_field(50, &[(Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY)]);
    let wall = lattice([120.0, 0.0]).x;
    let mut halt = |_: Point, q: Point| if q.x > wall { Stop::Halt } else { Stop::Go };
    let line = trace(
        &field,
        [100.0, 100.0],
        [1.0, 0.0],
        true,
        2.0,
        100.0,
        &mut halt,
    );
    assert_eq!(line.last().unwrap().x, wall);
    let mut join = |_: Point, q: Point| {
        if q.x > wall {
            Stop::HaltAndJoin
        } else {
            Stop::Go
        }
    };
    let line = trace(
        &field,
        [100.0, 100.0],
        [1.0, 0.0],
        true,
        2.0,
        100.0,
        &mut join,
    );
    assert_eq!(line.last().unwrap().x, wall + 32);
    // The rule sees each new segment from its previous vertex.
    let mut seen = Vec::new();
    let mut log = |p: Point, q: Point| {
        seen.push((p, q));
        Stop::Go
    };
    let line = trace(
        &field,
        [100.0, 100.0],
        [1.0, 0.0],
        true,
        2.0,
        10.0,
        &mut log,
    );
    let pairs: Vec<(Point, Point)> = line.windows(2).map(|w| (w[0], w[1])).collect();
    assert_eq!(seen, pairs);
}

#[test]
fn the_line_stops_at_the_frame_edge() {
    let field = flat_field(50, &[(Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY)]);
    let line = trace(
        &field,
        [150.0, 100.0],
        [1.0, 0.0],
        true,
        2.0,
        1000.0,
        &mut go,
    );
    let end = point_m(*line.last().unwrap());
    assert!(end[0] <= 200.0 && end[0] > 197.0, "{end:?}");
}

#[test]
fn the_grid_follows_the_nearest_main_street() {
    let fr = frame(100, 4.0);
    let mut graph = StreetGraph::new();
    let (from, to) = ([20.0, 300.0], [380.0, 60.0]);
    graph
        .add_line(
            &[lattice(from), lattice(to)],
            StreetClass::MainStreet,
            8.0,
            false,
            "test",
            None,
        )
        .unwrap();
    let field = TensorField::build(
        &[(Basis::GridAlongMain, 1.0, 100.0)],
        &Grid::filled(100, 100, 100.0),
        &Grid::filled(100, 100, 0),
        &graph,
        None,
        &fr,
        EPS,
    )
    .unwrap();
    let len = dist(from, to);
    let u = [(to[0] - from[0]) / len, (to[1] - from[1]) / len];
    let d = field.major(150.0, 150.0, u).unwrap();
    assert!(d[0] * u[0] + d[1] * u[1] > 0.995, "{d:?} vs {u:?}");
}

#[test]
fn the_boundary_runs_along_the_shore() {
    // A river along x = 200 m: streets beside it run north–south.
    let f = frame(100, 4.0);
    let mut water = Grid::filled(100, 100, 0_u8);
    for r in 0..100 {
        water.set(r, 50, 2);
    }
    let field = TensorField::build(
        &[
            (Basis::Boundary, 1.0, 50.0),
            (Basis::Grid { angle: 0.0 }, 0.1, f64::INFINITY),
        ],
        &Grid::filled(100, 100, 100.0),
        &water,
        &StreetGraph::new(),
        None,
        &f,
        EPS,
    )
    .unwrap();
    let d = field.major(180.0, 200.0, [0.0, 1.0]).unwrap();
    assert!(d[1] > 0.99, "{d:?}");
}

#[test]
fn the_height_basis_follows_the_contours() {
    // A slope rising to the east: contours run north–south.
    let f = frame(50, 4.0);
    let mut height = Grid::filled(50, 50, 0.0);
    for r in 0..50 {
        for c in 0..50 {
            height.set(r, c, 0.2 * f.centre_m(r, c)[0]);
        }
    }
    let field = TensorField::build(
        &[(Basis::Height, 1.0, f64::INFINITY)],
        &height,
        &Grid::filled(50, 50, 0),
        &StreetGraph::new(),
        None,
        &f,
        EPS,
    )
    .unwrap();
    let d = field.major(100.0, 100.0, [0.0, 1.0]).unwrap();
    assert!(d[1] > 0.999, "{d:?}");
}

/// A hilly town with a river, a main street and all five bases; one line of each family.
fn town_trace() -> Vec<Point> {
    let n = 120;
    let f = frame(n, 4.0);
    let mut height = Grid::filled(n, n, 0.0);
    let mut water = Grid::filled(n, n, 0_u8);
    for r in 0..n {
        for c in 0..n {
            let [x, y] = f.centre_m(r, c);
            let hill = 40.0
                * libm::exp(-((x - 330.0) * (x - 330.0) + (y - 140.0) * (y - 140.0)) / 20000.0);
            height.set(r, c, hill + 2.0 * libm::sin(x / 37.0) * libm::cos(y / 53.0));
            if (y - (380.0 + 30.0 * libm::sin(x / 70.0))).abs() < 6.0 {
                water.set(r, c, 2);
            }
        }
    }
    let mut graph = StreetGraph::new();
    graph
        .add_line(
            &[
                lattice([10.0, 200.0]),
                lattice([240.0, 230.0]),
                lattice([470.0, 150.0]),
            ],
            StreetClass::MainStreet,
            8.0,
            false,
            "test",
            None,
        )
        .unwrap();
    let field = TensorField::build(
        &[
            (Basis::GridAlongMain, 1.0, 150.0),
            (Basis::Grid { angle: 0.4 }, 0.3, f64::INFINITY),
            (Basis::Radial { at: [240.0, 230.0] }, 1.2, 90.0),
            (Basis::Height, 0.8, f64::INFINITY),
            (Basis::Boundary, 1.5, 40.0),
        ],
        &height,
        &water,
        &graph,
        None,
        &f,
        EPS,
    )
    .unwrap();
    let centre = [240.0, 230.0];
    let mut line = trace_both_ways(&field, [180.0, 120.0], centre, true, 2.0, 900.0, &mut go2);
    line.extend(trace_both_ways(
        &field,
        [300.0, 300.0],
        centre,
        false,
        2.0,
        900.0,
        &mut go2,
    ));
    line
}

#[test]
fn a_trace_hashes_the_same_in_debug_and_release() {
    let line = town_trace();
    assert!(line.len() > 300, "{} vertices", line.len());
    let mut h = Sha256::new();
    for p in &line {
        h.update(p.x.to_le_bytes());
        h.update(p.y.to_le_bytes());
    }
    let hex = h.finalize().iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    });
    assert_eq!(
        hex,
        "cdfd110e0c05e50b141694dd398ddc6ce23b9cca267ba41db6fcf2d20491abf2"
    );
}

#[test]
fn a_line_stopped_one_way_runs_its_full_length_the_other() {
    // The way back is refused at once; the way ahead goes on past its half to `max_len_m`.
    let field = flat_field(100, &[(Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY)]);
    let mut back_refused = |way: Way, _: Point, _: Point| match way {
        Way::Ahead => Stop::Go,
        Way::Back => Stop::Halt,
    };
    let line = trace_both_ways(
        &field,
        [100.0, 100.0],
        [0.0, 100.0],
        true,
        2.0,
        120.0,
        &mut back_refused,
    );
    let (first, last) = (point_m(line[0]), point_m(*line.last().unwrap()));
    assert_eq!(first, [100.0, 100.0]);
    assert!(last[0] > 100.0 + 116.0, "{last:?}");
    assert!(dist(first, last) <= 120.0 + 1e-9);
    // A way ahead that the rule stopped is not extended.
    let mut ahead_stops = |way: Way, _: Point, q: Point| match way {
        Way::Ahead if point_m(q)[0] > 158.0 => Stop::Halt,
        Way::Ahead => Stop::Go,
        Way::Back => Stop::Halt,
    };
    let line = trace_both_ways(
        &field,
        [100.0, 100.0],
        [0.0, 100.0],
        true,
        2.0,
        120.0,
        &mut ahead_stops,
    );
    assert!(point_m(*line.last().unwrap())[0] <= 158.0);
}
