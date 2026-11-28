//! Tests of `wall` on synthetic windows of 4 m cells (`test_support::Town`), planned by
//! `site_plan` and `main_streets` first, and of its checks on hand-made walls. Everything here is
//! synthetic.

use super::Wall as WallStage;
use crate::grid::Grid;
use crate::kernels::geometry::lattice::Polygon;
use crate::kernels::geometry::lattice::{Point, point_m, twice_area};
use crate::kernels::geometry::predicates::{Containment, contains};
use crate::stage::{Finding, Severity, Stage, StageError, StageReport};
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph};
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, metres, run};
use crate::stages::settlement::values::{Centre, Gate, GateKind, Wall, Zone, Zones};
use crate::world::{Layer, MapFrame, World};

const N: usize = 100;
const CELL: f64 = 4.0;
const R_BUILT: f64 = 180.0;

/// `site_plan`'s zones with a wall zone from `inner` to `outer` m.
fn plan(inner: f64, outer: f64) -> String {
    format!(
        "zones = [{{ name = \"core\", outer = {{ metres = {inner} }} }}, \
         {{ name = \"wall\", outer = {{ metres = {outer} }} }}, {{ name = \"outer\" }}]"
    )
}

/// Plans `town` with a wall zone from 100 to 124 m, lays its main streets and builds the wall.
fn walled(town: &Town, wall: &str) -> Result<World, StageError> {
    walled_in(town, 100.0, 124.0, wall)
}

fn walled_in(town: &Town, inner: f64, outer: f64, wall: &str) -> Result<World, StageError> {
    let mut world = town.world();
    run(&SitePlan, &mut world, &plan(inner, outer)).unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    run(&WallStage, &mut world, wall)?;
    Ok(world)
}

/// The stage's checks on `world` with the parameters `params` (TOML).
fn checks(world: &World, params: &str) -> Vec<Finding> {
    let table: toml::Table = toml::from_str(params).unwrap();
    let params = WallStage.params(&table).unwrap();
    WallStage.checks(world, params.as_ref(), &StageReport::default())
}

fn errors(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .map(|f| f.message.clone())
        .collect()
}

fn wall_of(world: &World) -> &Wall {
    world.value::<Wall>("wall").unwrap()
}

fn centre(world: &World) -> Point {
    world.value::<Centre>("centre").unwrap().at
}

fn four_roads() -> Town {
    Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 190.0], "road", "road-w")
        .entry([400.0, 214.0], "road", "road-e")
        .entry([206.0, 0.0], "track", "road-n")
}

/// The length of the closed ring, m, and the arc position of the ring point nearest to `p`.
fn arc_of(ring: &[Point], p: Point) -> (f64, f64) {
    let mut total = 0.0;
    let mut best = (f64::INFINITY, 0.0);
    for (k, &a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        let (pa, pb, pp) = (point_m(a), point_m(b), point_m(p));
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let len = libm::hypot(dx, dy);
        let t = (((pp[0] - pa[0]) * dx + (pp[1] - pa[1]) * dy) / (len * len)).clamp(0.0, 1.0);
        let d = libm::hypot(pa[0] + t * dx - pp[0], pa[1] + t * dy - pp[1]);
        if d < best.0 {
            best = (d, total + t * len);
        }
        total += len;
    }
    assert!(best.0 < 1.0, "{p:?} lies {} m off the ring", best.0);
    (total, best.1)
}

#[test]
fn the_ring_encloses_the_centre_and_is_simple() {
    let world = walled(&four_roads(), "").unwrap();
    let wall = wall_of(&world);
    let centre_at = centre(&world);
    assert!(twice_area(&wall.ring) > 0, "wound with positive area");
    let ring = Polygon {
        outer: wall.ring.clone(),
        holes: Vec::new(),
    };
    assert_eq!(contains(&ring, centre_at), Containment::Inside);
    for &p in &wall.ring {
        let d = metres(p, centre_at);
        assert!(
            (100.0 - CELL..124.0 + CELL).contains(&d),
            "ring vertex {d} m from the centre"
        );
    }
    // The band is one polygon with one hole, the ring between its rings.
    assert_eq!(wall.band.holes.len(), 1);
    for &p in &wall.ring {
        assert_eq!(contains(&wall.band, p), Containment::Inside);
    }
    assert_eq!(errors(&checks(&world, "")), Vec::<String>::new());
    // Every main street got a gate where it crosses, and is split there.
    let gates: Vec<&Gate> = wall
        .gates
        .iter()
        .filter(|g| g.kind == GateKind::Gate)
        .collect();
    assert_eq!(gates.len(), 3, "{:?}", wall.gates);
    let graph = world.value::<StreetGraph>("street_graph").unwrap();
    for gate in gates {
        let node = graph.node_at(gate.at).expect("a node at the gate");
        let id = gate.edge.expect("the street through the gate");
        let parts = graph
            .edges
            .iter()
            .filter(|e| e.id == id && (e.a == node || e.b == node))
            .count();
        assert_eq!(parts, 2, "the main street is split at {:?}", gate.at);
    }
}

// Review Focus 4: "a wall zone crossed by a lake (no closed ring without crossing it)".
#[test]
fn a_lake_across_the_ring_zone_fails_naming_the_zone() {
    // A lake 24 m wide from 80 to 150 m north of the site cuts the zone.
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 190.0], "road", "road-w")
        .water_where(3, |r, c| (44..=56).contains(&c) && (12..=30).contains(&r));
    let err = walled(&town, "").unwrap_err().to_string();
    assert!(err.contains("`wall`"), "{err}");
    assert!(err.contains("no closed ring"), "{err}");

    // A lake inside the zone that leaves a way round is walled round.
    let pond = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 190.0], "road", "road-w")
        .water_where(3, |r, c| (48..=52).contains(&c) && (21..=24).contains(&r));
    let world = walled(&pond, "").unwrap();
    assert_eq!(errors(&checks(&world, "")), Vec::<String>::new());
}

// Review Focus 4: "a river crossing the ring twice".
#[test]
fn each_river_crossing_gets_a_water_gate() {
    // A river two cells wide runs north to south 60 m east of the site: it crosses the zone
    // twice. The entry is on the west, so no street crosses it.
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 190.0], "road", "road-w")
        .water_where(2, |_, c| (65..=66).contains(&c));
    let world = walled(&town, "").unwrap();
    let wall = wall_of(&world);
    let water: Vec<&Gate> = wall
        .gates
        .iter()
        .filter(|g| g.kind == GateKind::WaterGate)
        .collect();
    assert_eq!(water.len(), 2, "{:?}", wall.gates);
    let frame = world.frame();
    let river = world.u8("water").unwrap();
    for gate in &water {
        let [x, y] = point_m(gate.at);
        let (r, c) = frame.cell_at_m(x, y);
        assert_eq!(river.get(r, c), 2, "a water-gate on the river");
        assert_eq!(gate.edge, None);
    }
    assert_ne!(water[0].at, water[1].at);
    assert_eq!(errors(&checks(&world, "")), Vec::<String>::new());

    // Without its water-gates the ring fails the check.
    let mut wall = wall.clone();
    wall.gates.retain(|g| g.kind != GateKind::WaterGate);
    let mut bare = world;
    bare.remove("wall");
    bare.insert("wall", Layer::Value(Box::new(wall))).unwrap();
    let found = errors(&checks(&bare, ""));
    assert!(
        found
            .iter()
            .any(|m| m.contains("river") && m.contains("water-gate")),
        "{found:?}"
    );
}

/// A hand-made walled window: 100 x 100 cells of 4 m, centre at (200, 200) m, a square ring of
/// half side 112 m, dry, and the main street `points` (m) with a gate wherever `gates` says.
fn hand_made(points: &[[f64; 2]], gates: &[[f64; 2]]) -> World {
    let frame = MapFrame {
        rows: N,
        cols: N,
        cell_m: CELL,
    };
    let mut world = World::new(frame);
    world
        .insert("water", Layer::U8(Grid::filled(N, N, 0)))
        .unwrap();
    let centre_at = lattice(202.0, 202.0);
    world
        .insert(
            "centre",
            Layer::Value(Box::new(Centre {
                at: centre_at,
                square: Polygon {
                    outer: Vec::new(),
                    holes: Vec::new(),
                },
            })),
        )
        .unwrap();
    world
        .insert(
            "zones",
            Layer::Value(Box::new(Zones {
                zones: vec![Zone {
                    name: "wall".to_owned(),
                    inner_m: 100.0,
                    outer_m: Some(124.0),
                }],
            })),
        )
        .unwrap();
    let ring = vec![
        lattice(90.0, 90.0),
        lattice(90.0, 314.0),
        lattice(314.0, 314.0),
        lattice(314.0, 90.0),
    ];
    let ring = if twice_area(&ring) > 0 {
        ring
    } else {
        ring.into_iter().rev().collect()
    };
    let mut graph = StreetGraph::new();
    let line: Vec<Point> = points.iter().map(|p| lattice(p[0], p[1])).collect();
    let ids = graph
        .add_lines(&[Line {
            points: line,
            class: StreetClass::MainStreet,
            width_m: 6.0,
            bridge: false,
            stage: "main_streets".to_owned(),
            entry: Some("road-1".to_owned()),
        }])
        .unwrap();
    let gates = gates
        .iter()
        .map(|g| Gate {
            at: lattice(g[0], g[1]),
            kind: GateKind::Gate,
            edge: ids.first().copied(),
        })
        .collect();
    let wall = Wall {
        ring: ring.clone(),
        band: Polygon {
            outer: ring,
            holes: Vec::new(),
        },
        thickness_m: 2.0,
        height_m: 8.0,
        gates,
        towers: Vec::new(),
    };
    world
        .insert("street_graph", Layer::Value(Box::new(graph)))
        .unwrap();
    world.insert("wall", Layer::Value(Box::new(wall))).unwrap();
    world
}

// Review Focus 4: "a main street crossing the ring twice".
#[test]
fn a_main_street_crossing_twice_fails_the_check() {
    // Once, at a gate: clean.
    let once = hand_made(&[[2.0, 202.0], [202.0, 202.0]], &[[90.0, 202.0]]);
    assert_eq!(errors(&checks(&once, "")), Vec::<String>::new());

    // In through the west side and out again through the north side, a gate at each.
    let twice = hand_made(
        &[[2.0, 202.0], [150.0, 202.0], [150.0, 30.0]],
        &[[90.0, 202.0], [150.0, 90.0]],
    );
    let found = errors(&checks(&twice, ""));
    assert!(
        found
            .iter()
            .any(|m| m.contains("`road-1`") && m.contains("2 times")),
        "{found:?}"
    );

    // Once, but without a gate there.
    let gateless = hand_made(&[[2.0, 202.0], [202.0, 202.0]], &[]);
    let found = errors(&checks(&gateless, ""));
    assert!(
        found.iter().any(|m| m.contains("without a gate")),
        "{found:?}"
    );
}

// Review Focus 4: "a ring zone narrower than one cell".
#[test]
fn a_ring_zone_narrower_than_a_cell_fails_naming_it() {
    let err = walled_in(&four_roads(), 100.0, 103.0, "")
        .unwrap_err()
        .to_string();
    assert!(err.contains("`wall`"), "{err}");
    assert!(err.contains("narrower than one cell"), "{err}");
    // One cell wide is enough to try.
    assert!(walled_in(&four_roads(), 100.0, 104.0, "").is_ok());
}

#[test]
fn towers_stand_at_gates_and_at_the_spacing() {
    let spacing = 40.0;
    let world = walled(&four_roads(), &format!("tower_spacing_m = {spacing}")).unwrap();
    let wall = wall_of(&world);
    assert_ne!(wall.gates.len(), 0);
    for gate in &wall.gates {
        assert!(wall.towers.contains(&gate.at), "a tower at {:?}", gate.at);
    }
    let mut arcs: Vec<f64> = wall
        .towers
        .iter()
        .map(|&t| arc_of(&wall.ring, t).1)
        .collect();
    let length = arc_of(&wall.ring, wall.ring[0]).0;
    arcs.sort_by(f64::total_cmp);
    let gaps: Vec<f64> = arcs
        .windows(2)
        .map(|w| w[1] - w[0])
        .chain([length - arcs[arcs.len() - 1] + arcs[0]])
        .collect();
    for gap in &gaps {
        assert!(*gap <= spacing + 1.0, "a gap of {gap} m: {gaps:?}");
    }
    let least = libm::ceil(length / spacing);
    assert!(
        (least..=least + 3.0).contains(&crate::kernels::num::to_f64(wall.towers.len())),
        "{} towers on {length} m",
        wall.towers.len()
    );
}

#[test]
fn the_wall_is_the_same_on_every_run() {
    let a = walled(&four_roads(), "").unwrap();
    let b = walled(&four_roads(), "").unwrap();
    assert_eq!(wall_of(&a), wall_of(&b));
    assert_eq!(
        a.value::<StreetGraph>("street_graph"),
        b.value::<StreetGraph>("street_graph")
    );
}

// Task 15: a narrow river is 4-connected; the ring must not pass it diagonally.
#[test]
fn a_diagonal_river_gets_water_gates_where_the_ring_crosses_it() {
    // A one-cell stream as a 4-connected staircase from north-west to south-east, through the
    // zone twice, away from the centre.
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 300.0], "road", "road-w")
        .water_where(1, |r, c| c == r + 30 || c == r + 31);
    let world = walled(&town, "").unwrap();
    let wall = wall_of(&world);
    let water = wall
        .gates
        .iter()
        .filter(|g| g.kind == GateKind::WaterGate)
        .count();
    assert_eq!(water, 2, "{:?}", wall.gates);
    assert_eq!(errors(&checks(&world, "")), Vec::<String>::new());
}
