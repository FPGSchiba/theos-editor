//! Tests of `wall` on synthetic windows of 4 m cells (`test_support::Town`), planned by
//! `site_plan` and `main_streets` first, and of its checks on hand-made walls. Everything here is
//! synthetic.

use super::Wall as WallStage;
use crate::grid::Grid;
use crate::kernels::geometry::lattice::Polygon;
use crate::kernels::geometry::lattice::{Point, dist_m, point_m, twice_area};
use crate::kernels::geometry::predicates::{Containment, contains};
use crate::stage::{Finding, Severity, Stage, StageError, StageReport};
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph};
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, run};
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
        let d = dist_m(p, centre_at);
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
    hand_made_with(SQUARE, &[("road-1", points)], gates, |_, _| false)
}

/// The square ring of [`hand_made`], m.
const SQUARE: &[[f64; 2]] = &[[90.0, 90.0], [90.0, 314.0], [314.0, 314.0], [314.0, 90.0]];

/// A hand-made walled window as [`hand_made`], with the ring `ring` (m), the main streets
/// `streets` (entry, points in m), the gates `gates` and lakes where `lake` holds.
fn hand_made_with(
    ring: &[[f64; 2]],
    streets: &[(&str, &[[f64; 2]])],
    gates: &[[f64; 2]],
    lake: impl Fn(usize, usize) -> bool,
) -> World {
    let frame = MapFrame {
        rows: N,
        cols: N,
        cell_m: CELL,
    };
    let mut world = World::new(frame);
    let mut water = Grid::filled(N, N, 0);
    for r in 0..N {
        for c in 0..N {
            if lake(r, c) {
                water.set(r, c, 3);
            }
        }
    }
    world.insert("water", Layer::U8(water)).unwrap();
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
    let ring: Vec<Point> = ring.iter().map(|p| lattice(p[0], p[1])).collect();
    let ring = if twice_area(&ring) > 0 {
        ring
    } else {
        ring.into_iter().rev().collect()
    };
    let mut graph = StreetGraph::new();
    let lines: Vec<Line> = streets
        .iter()
        .map(|(entry, points)| Line {
            points: points.iter().map(|p| lattice(p[0], p[1])).collect(),
            class: StreetClass::MainStreet,
            width_m: 6.0,
            bridge: false,
            stage: "main_streets".to_owned(),
            entry: Some((*entry).to_owned()),
        })
        .collect();
    let ids = graph.add_lines(&lines).unwrap();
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

// Ruling (fix round 1): "exactly once" includes "at least once".
#[test]
fn a_main_street_that_never_crosses_fails_the_check() {
    // It stops short of the wall.
    let short = hand_made(&[[2.0, 202.0], [60.0, 202.0]], &[]);
    let found = errors(&checks(&short, ""));
    assert!(
        found
            .iter()
            .any(|m| m.contains("`road-1`") && m.contains("does not cross the wall")),
        "{found:?}"
    );

    // It ends on the wall where another main street goes on to the centre: both cross once.
    let merged = hand_made_with(
        SQUARE,
        &[
            ("road-1", &[[2.0, 202.0], [90.0, 202.0]]),
            ("road-2", &[[90.0, 202.0], [202.0, 202.0]]),
        ],
        &[[90.0, 202.0]],
        |_, _| false,
    );
    assert_eq!(errors(&checks(&merged, "")), Vec::<String>::new());
}

#[test]
fn a_ring_that_is_not_simple_fails_the_check() {
    let bow_tie = hand_made_with(
        &[[90.0, 90.0], [314.0, 314.0], [314.0, 90.0], [90.0, 314.0]],
        &[],
        &[],
        |_, _| false,
    );
    let found = errors(&checks(&bow_tie, ""));
    assert!(
        found.iter().any(|m| m.contains("not closed and simple")),
        "{found:?}"
    );
}

#[test]
fn a_ring_off_the_centre_fails_the_check() {
    let off = hand_made_with(
        &[[20.0, 20.0], [20.0, 150.0], [150.0, 150.0], [150.0, 20.0]],
        &[],
        &[],
        |_, _| false,
    );
    let found = errors(&checks(&off, ""));
    assert!(
        found
            .iter()
            .any(|m| m.contains("does not enclose the centre")),
        "{found:?}"
    );
}

#[test]
fn a_ring_over_a_lake_fails_the_check() {
    // Lake cells under the west side of the square (x = 90 m is column 22).
    let wet = hand_made_with(SQUARE, &[], &[], |r, c| c == 22 && (40..=45).contains(&r));
    let found = errors(&checks(&wet, ""));
    assert!(
        found.iter().any(|m| m.contains("crosses a lake")),
        "{found:?}"
    );
}

/// A dry window with the height `height(d)` at distance `d` m from the centre (202, 202) m, a
/// wall zone from 100 to 124 m and the main streets `streets` (m), walled with `params`.
fn terrain_walled(
    height: impl Fn(f64) -> f64,
    streets: &[&[[f64; 2]]],
    params: &str,
) -> Result<World, StageError> {
    let frame = MapFrame {
        rows: N,
        cols: N,
        cell_m: CELL,
    };
    let mut world = hand_made_with(SQUARE, &[], &[], |_, _| false);
    world.remove("wall");
    world.remove("street_graph");
    let mut heights = Grid::filled(N, N, 0.0);
    for (i, h) in heights.as_mut_slice().iter_mut().enumerate() {
        let [x, y] = frame.index_centre_m(i);
        *h = height(libm::hypot(x - 202.0, y - 202.0));
    }
    world.insert("height", Layer::F64(heights)).unwrap();
    let mut graph = StreetGraph::new();
    for (k, points) in streets.iter().enumerate() {
        graph
            .add_line(
                &points
                    .iter()
                    .map(|p| lattice(p[0], p[1]))
                    .collect::<Vec<_>>(),
                StreetClass::MainStreet,
                6.0,
                false,
                "main_streets",
                Some(&format!("road-{k}")),
            )
            .unwrap();
    }
    world
        .insert("street_graph", Layer::Value(Box::new(graph)))
        .unwrap();
    run(&WallStage, &mut world, params)?;
    Ok(world)
}

/// The mean distance of the ring's vertices from the centre, m.
fn mean_radius(world: &World) -> f64 {
    let ring = &wall_of(world).ring;
    let centre_at = centre(world);
    ring.iter().map(|&p| dist_m(p, centre_at)).sum::<f64>()
        / crate::kernels::num::to_f64(ring.len())
}

#[test]
fn the_ring_follows_the_high_ground() {
    let ridge = |d: f64| if d >= 112.0 { 120.0 } else { 100.0 };
    let high = terrain_walled(ridge, &[], "high_ground_w = 5.0\nslope_w = 0.0").unwrap();
    assert!(mean_radius(&high) >= 112.0, "{}", mean_radius(&high));
    let blind = terrain_walled(ridge, &[], "high_ground_w = 0.0\nslope_w = 0.0").unwrap();
    assert!(mean_radius(&blind) < 112.0, "{}", mean_radius(&blind));
}

#[test]
fn the_ring_avoids_steep_ground() {
    // Steep (3 m per m) inside 112 m, flat beyond.
    let steep = |d: f64| 100.0 + 3.0 * (112.0 - d).max(0.0);
    let careful = terrain_walled(steep, &[], "high_ground_w = 0.0\nslope_w = 10.0").unwrap();
    assert!(mean_radius(&careful) >= 112.0, "{}", mean_radius(&careful));
    let blind = terrain_walled(steep, &[], "high_ground_w = 0.0\nslope_w = 0.0").unwrap();
    assert!(mean_radius(&blind) < 112.0, "{}", mean_radius(&blind));
}

/// The largest |cos| between a ring segment that passes a cell of the first segment of
/// `street` (m) and that segment.
fn steepest_along(world: &World, street: &[[f64; 2]]) -> f64 {
    let frame = *world.frame();
    let mut on_street = vec![false; N * N];
    let (a, b) = (
        lattice(street[0][0], street[0][1]),
        lattice(street[1][0], street[1][1]),
    );
    crate::stages::settlement::barrier::walk(&frame, a, b, &mut |i| on_street[i] = true);
    let [sx, sy] = [street[1][0] - street[0][0], street[1][1] - street[0][1]];
    let ring = &wall_of(world).ring;
    let mut most: f64 = 0.0;
    for (k, &p) in ring.iter().enumerate() {
        let q = ring[(k + 1) % ring.len()];
        let mut touches = false;
        crate::stages::settlement::barrier::walk(&frame, p, q, &mut |i| touches |= on_street[i]);
        if touches {
            let ([px, py], [qx, qy]) = (point_m(p), point_m(q));
            let (dx, dy) = (qx - px, qy - py);
            let cos = (dx * sx + dy * sy) / (libm::hypot(dx, dy) * libm::hypot(sx, sy));
            most = most.max(cos.abs());
        }
    }
    most
}

#[test]
fn the_ring_crosses_a_main_street_square_to_it() {
    // The ring keeps to the high ground from 112 m out; the street runs west to east at
    // y = 94 m (108 m north of the centre), so it meets the ring at about 25 degrees, then turns
    // to the centre inside the wall.
    let ridge = |d: f64| if d >= 112.0 { 120.0 } else { 100.0 };
    let street: &[[f64; 2]] = &[[2.0, 94.0], [180.0, 94.0], [202.0, 202.0]];
    let square = terrain_walled(
        ridge,
        &[street],
        "high_ground_w = 5.0\nslope_w = 0.0\nstreet_w = 40.0",
    )
    .unwrap();
    assert_eq!(errors(&checks(&square, "")), Vec::<String>::new());
    let blind = terrain_walled(
        ridge,
        &[street],
        "high_ground_w = 5.0\nslope_w = 0.0\nstreet_w = 0.0",
    )
    .unwrap();
    let (square, blind) = (
        steepest_along(&square, street),
        steepest_along(&blind, street),
    );
    assert!(square < 0.1, "square {square}, blind {blind}");
    assert!(blind > 0.6, "square {square}, blind {blind}");
}
