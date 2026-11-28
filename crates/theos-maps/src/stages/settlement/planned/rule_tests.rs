//! Tests of the stop rules of `planned_streets` one by one (spec P29 §5.7) on synthetic 400 m
//! windows of 4 m cells: the wall and its gates, lakes, the zone's edge, the lookahead join,
//! the spiral stop, the straight bridge chord, and seeds rounded off their street. Everything
//! here is synthetic.

use std::collections::BTreeSet;

use super::basis::Basis;
use super::field::TensorField;
use super::ground::Ground;
use super::line::{Limits, LineRules};
use super::params::PlannedStreetsParams;
use super::planner::Planner;
use super::seeds::{SeedQueue, Tier};
use super::separation::{Family, FamilyIndex};
use super::test_world::{self, components};
use super::trace::{Stop, Way};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, Polygon, point_m};
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph};
use crate::stages::settlement::test_support::lattice;
use crate::stages::settlement::values::{Gate, GateKind, Wall, Zone};
use crate::stages::settlement::zone::ZoneArea;
use crate::world::MapFrame;

const N: usize = 100;
const FRAME: MapFrame = MapFrame {
    rows: N,
    cols: N,
    cell_m: 4.0,
};

fn dry() -> Grid<u8> {
    Grid::filled(N, N, 0)
}

/// Horizontal major lines everywhere.
fn east_west(graph: &StreetGraph, water: &Grid<u8>) -> TensorField {
    test_world::field(
        &FRAME,
        water,
        graph,
        &[(Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY)],
    )
}

/// The major lines laid from `seeds` (and the seeds they give), with the centre at `centre`.
fn lay(
    ground: &Ground,
    field: &TensorField,
    graph: StreetGraph,
    centre: Point,
    seeds: &[Point],
) -> (Vec<Line>, StreetGraph) {
    let params = PlannedStreetsParams::default();
    let mut planner = Planner::new(ground, field, &params, centre, graph);
    let mut queue = SeedQueue::default();
    for &s in seeds {
        planner.push(&mut queue, s, Tier::Other);
    }
    assert!(planner.run(Family::Major, queue, &|| false).unwrap());
    (planner.lines, planner.graph)
}

fn xs(line: &Line) -> (f64, f64) {
    line.points
        .iter()
        .map(|p| point_m(*p)[0])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

/// A square wall from (240, 40) to (360, 360) m, with street gates at `gates`.
fn wall(gates: &[[f64; 2]]) -> Wall {
    let ring = vec![
        lattice(240.0, 40.0),
        lattice(360.0, 40.0),
        lattice(360.0, 360.0),
        lattice(240.0, 360.0),
    ];
    Wall {
        band: Polygon {
            outer: ring.clone(),
            holes: Vec::new(),
        },
        ring,
        thickness_m: 2.0,
        height_m: 6.0,
        gates: gates
            .iter()
            .map(|g| Gate {
                at: lattice(g[0], g[1]),
                kind: GateKind::Gate,
                edge: None,
            })
            .collect(),
        towers: Vec::new(),
    }
}

#[test]
fn the_wall_stops_a_line_and_a_gate_lets_it_through() {
    let graph = StreetGraph::new();
    let field = east_west(&graph, &dry());
    let centre = lattice(0.0, 202.0);
    let seed = lattice(100.0, 202.0);
    let closed = wall(&[]);
    let ground = test_world::ground(
        &FRAME,
        ZoneArea::everywhere(),
        &dry(),
        Some(&closed),
        &field,
        0.0,
    );
    let (lines, _) = lay(&ground, &field, graph.clone(), centre, &[seed]);
    let (_, east) = xs(&lines[0]);
    assert!(east < 240.0, "the line ran to {east} m through the wall");
    // A gate where the line meets the wall, and one where it leaves.
    let gated = wall(&[[240.0, 202.0], [360.0, 202.0]]);
    let ground = test_world::ground(
        &FRAME,
        ZoneArea::everywhere(),
        &dry(),
        Some(&gated),
        &field,
        0.0,
    );
    let (lines, _) = lay(&ground, &field, graph, centre, &[seed]);
    let (_, east) = xs(&lines[0]);
    assert!(
        east > 380.0,
        "the line stopped at {east} m despite the gates"
    );
}

#[test]
fn a_lake_stops_a_line() {
    // A lake 12 m wide (narrower than a bridge) is never crossed.
    let mut water = dry();
    for r in 0..N {
        for c in 60..63 {
            water.set(r, c, 3);
        }
    }
    let graph = StreetGraph::new();
    let field = east_west(&graph, &water);
    let ground = test_world::ground(&FRAME, ZoneArea::everywhere(), &water, None, &field, 0.0);
    let (lines, _) = lay(
        &ground,
        &field,
        graph,
        lattice(0.0, 202.0),
        &[lattice(100.0, 202.0)],
    );
    let (_, east) = xs(&lines[0]);
    assert!(east < 240.0, "the line ran to {east} m into the lake");
    for l in &lines {
        assert!(!l.bridge);
        for p in &l.points {
            let [x, y] = point_m(*p);
            let (r, c) = FRAME.cell_at_m(x, y);
            assert_eq!(water.get(r, c), 0, "{p:?} lies in the lake");
        }
    }
}

#[test]
fn the_zone_edge_stops_every_line() {
    let zone = Zone {
        name: "ring".to_owned(),
        inner_m: 40.0,
        outer_m: Some(120.0),
    };
    let centre = lattice(200.0, 200.0);
    let graph = StreetGraph::new();
    let field = east_west(&graph, &dry());
    let ground = test_world::ground(
        &FRAME,
        ZoneArea::ring(&zone, centre),
        &dry(),
        None,
        &field,
        0.0,
    );
    let (lines, _) = lay(&ground, &field, graph, centre, &[lattice(200.0, 100.0)]);
    assert!(lines.len() >= 3, "{} lines", lines.len());
    for l in &lines {
        for p in &l.points {
            let [x, y] = point_m(*p);
            let d = libm::hypot(x - 200.0, y - 200.0);
            assert!((40.0..120.0).contains(&d), "{p:?} is {d} m from the centre");
        }
    }
    // The first line, 100 m north of the centre, reached the outer edge on both sides
    // (sqrt(120² − 100²) = 66.3 m).
    let (west, east) = xs(&lines[0]);
    assert!(west < 200.0 - 64.0 && east > 200.0 + 64.0, "{west}..{east}");
}

#[test]
fn a_line_end_looks_ahead_to_join_a_street() {
    // A street of another stage runs north–south at x = 300 m; the zone ends 20 m before it,
    // within the default lookahead of 30 m.
    let mut graph = StreetGraph::new();
    graph
        .add_line(
            &[lattice(300.0, 0.0), lattice(300.0, 400.0)],
            StreetClass::Street,
            6.0,
            false,
            "organic_streets",
            None,
        )
        .unwrap();
    let centre = lattice(100.0, 202.0);
    let zone = Zone {
        name: "disc".to_owned(),
        inner_m: 0.0,
        outer_m: Some(180.0),
    };
    let field = east_west(&graph, &dry());
    let ground = test_world::ground(
        &FRAME,
        ZoneArea::ring(&zone, centre),
        &dry(),
        None,
        &field,
        0.0,
    );
    let (lines, _) = lay(&ground, &field, graph, centre, &[centre]);
    assert_eq!(lines[0].points.last(), Some(&lattice(300.0, 202.0)));
    // The other end has no street ahead and runs to the frame's west edge (the zone reaches
    // past it).
    let west = point_m(lines[0].points[0])[0];
    assert!(west <= 2.0, "{west}");
}

#[test]
fn a_spiral_stops_where_it_meets_itself_and_joins_there() {
    // Around a radial centre the line is a circle of 30 m: it closes on itself (more than
    // twice d_sep back along it) and ends on a vertex of its own.
    let graph = StreetGraph::new();
    let field = test_world::field(
        &FRAME,
        &dry(),
        &graph,
        &[(Basis::Radial { at: [200.0, 200.0] }, 1.0, f64::INFINITY)],
    );
    let ground = test_world::ground(&FRAME, ZoneArea::everywhere(), &dry(), None, &field, 0.0);
    let params = PlannedStreetsParams {
        d_sep_major: 20.0,
        ..PlannedStreetsParams::default()
    };
    let mut planner = Planner::new(&ground, &field, &params, lattice(200.0, 200.0), graph);
    let mut queue = SeedQueue::default();
    planner.push(&mut queue, lattice(230.0, 200.0), Tier::Other);
    assert!(planner.run(Family::Major, queue, &|| false).unwrap());
    let ring = &planner.lines[0].points;
    let length: f64 = ring
        .windows(2)
        .map(|w| crate::stages::settlement::test_support::metres(w[0], w[1]))
        .sum();
    assert!(
        length < 2.0 * std::f64::consts::PI * 30.0 + 2.0,
        "{length} m: it ran on"
    );
    let (first, last) = (ring[0], ring[ring.len() - 1]);
    let inner = &ring[1..ring.len() - 1];
    assert!(
        inner.contains(&first) || inner.contains(&last) || first == last,
        "the ring does not close: {ring:?}"
    );
    // The graph has a cycle there.
    let g = &planner.graph;
    assert!(g.edges.len() + components(g).values().collect::<BTreeSet<_>>().len() > g.nodes.len());
}

/// The rules of a line from (90, 200) m that crosses a river (x 96..112 m) by a path that
/// bends south around a cell whose straight chord it does not pass.
fn chord_rules_verdict(ground: &Ground) -> (Stop, Vec<Point>) {
    let family = FamilyIndex::new(40.0);
    let limits = Limits {
        d_sep: 40.0,
        bridge_max: 60.0,
        bridge_spacing: 120.0,
    };
    let seed = lattice(90.0, 200.0);
    let mut rules = LineRules::new(ground, &family, &[], limits, seed);
    let wet = lattice(100.0, 216.0);
    assert_eq!(rules.stop(Way::Ahead, seed, wet), Stop::Go);
    let verdict = rules.stop(Way::Ahead, wet, lattice(118.0, 200.0));
    (verdict, rules.finish().points)
}

fn river() -> Grid<u8> {
    let mut water = dry();
    for r in 0..N {
        for c in 24..28 {
            water.set(r, c, 2);
        }
    }
    water
}

#[test]
fn a_bridge_chord_through_the_wall_or_a_disc_stops_at_the_bank() {
    let graph = StreetGraph::new();
    let water = river();
    let field = east_west(&graph, &water);
    // Without anything on the chord the crossing lands as a bridge.
    let open = test_world::ground(&FRAME, ZoneArea::everywhere(), &water, None, &field, 0.0);
    let (verdict, kept) = chord_rules_verdict(&open);
    assert_eq!(verdict, Stop::Go);
    assert_eq!(kept.len(), 3);
    // A wall around the cell (100..104, 200..204) m: the stepped path misses it, the chord not.
    let tiny = Wall {
        ring: vec![
            lattice(100.5, 200.5),
            lattice(101.5, 200.5),
            lattice(101.5, 201.5),
            lattice(100.5, 201.5),
        ],
        band: Polygon {
            outer: Vec::new(),
            holes: Vec::new(),
        },
        thickness_m: 1.0,
        height_m: 1.0,
        gates: Vec::new(),
        towers: Vec::new(),
    };
    let walled = test_world::ground(
        &FRAME,
        ZoneArea::everywhere(),
        &water,
        Some(&tiny),
        &field,
        0.0,
    );
    let (verdict, kept) = chord_rules_verdict(&walled);
    assert_eq!(verdict, Stop::Halt);
    assert_eq!(kept, [lattice(90.0, 200.0)], "not cut back to the bank");
    // A degenerate point at the centre of cell (100..104, 200..204) m: its square of cells
    // lies on the chord, not on the path.
    let radial = test_world::field(
        &FRAME,
        &water,
        &graph,
        &[(Basis::Radial { at: [102.0, 202.0] }, 1.0, f64::INFINITY)],
    );
    let disc = test_world::ground(&FRAME, ZoneArea::everywhere(), &water, None, &radial, 1.0);
    let (verdict, kept) = chord_rules_verdict(&disc);
    assert_eq!(verdict, Stop::Halt);
    assert_eq!(kept, [lattice(90.0, 200.0)]);
}

#[test]
fn a_seed_rounded_off_its_street_still_joins_it() {
    // A diagonal main street whose points between lattice points round off it; lines across
    // it start on it, and a lake along its south-west side stops their back way at once.
    let mut graph = StreetGraph::new();
    let (from, to) = (lattice(20.0, 30.0), lattice(380.0, 351.0));
    graph
        .add_line(
            &[from, to],
            StreetClass::MainStreet,
            8.0,
            false,
            "main_streets",
            None,
        )
        .unwrap();
    let mut water = dry();
    let (pa, pb) = (point_m(from), point_m(to));
    let len = libm::hypot(pb[0] - pa[0], pb[1] - pa[1]);
    for r in 0..N {
        for c in 0..N {
            let [x, y] = FRAME.centre_m(r, c);
            // South-west of the street by more than half a metre.
            let cross = (pb[0] - pa[0]) * (y - pa[1]) - (pb[1] - pa[1]) * (x - pa[0]);
            if cross / len > 0.5 {
                water.set(r, c, 3);
            }
        }
    }
    let angle = libm::atan2(pb[1] - pa[1], pb[0] - pa[0]) + std::f64::consts::FRAC_PI_2;
    let field = test_world::field(
        &FRAME,
        &water,
        &graph,
        &[(Basis::Grid { angle }, 1.0, f64::INFINITY)],
    );
    let ground = test_world::ground(&FRAME, ZoneArea::everywhere(), &water, None, &field, 0.0);
    let params = PlannedStreetsParams {
        d_sep_major: 23.0,
        ..PlannedStreetsParams::default()
    };
    let mut planner = Planner::new(&ground, &field, &params, lattice(380.0, 0.0), graph);
    let queue = planner.first_seeds(Family::Major);
    assert!(planner.run(Family::Major, queue, &|| false).unwrap());
    let graph = &planner.graph;
    let ours: Vec<_> = graph
        .edges
        .iter()
        .filter(|e| e.stage == "planned_streets")
        .collect();
    assert!(ours.len() >= 5, "{} planned edges", ours.len());
    let comp = components(graph);
    let main: BTreeSet<u32> = graph
        .edges
        .iter()
        .filter(|e| e.class == StreetClass::MainStreet)
        .flat_map(|e| [comp[&e.a], comp[&e.b]])
        .collect();
    // Every planned edge that comes within half a metre of the street is joined to it.
    let near = |p: Point| {
        let [x, y] = point_m(p);
        let cross = (pb[0] - pa[0]) * (y - pa[1]) - (pb[1] - pa[1]) * (x - pa[0]);
        let t = ((x - pa[0]) * (pb[0] - pa[0]) + (y - pa[1]) * (pb[1] - pa[1])) / (len * len);
        (cross / len).abs() <= 0.5 && (0.0..=1.0).contains(&t)
    };
    let mut checked = 0;
    for e in ours.iter().filter(|e| e.line.iter().any(|&p| near(p))) {
        checked += 1;
        assert!(
            main.contains(&comp[&e.a]),
            "{:?} hangs free of the main street",
            e.line
        );
    }
    assert!(checked >= 5, "{checked} edges start at the street");
}
