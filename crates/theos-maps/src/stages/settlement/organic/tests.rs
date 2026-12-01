//! Tests of `organic_streets` on synthetic windows of 4 m cells (`test_support::Town`), each
//! planned by `site_plan` and given main streets first. Everything here is synthetic.

use std::collections::BTreeSet;

use super::OrganicStreets;
use super::candidates::{self, Spacing};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, Polygon, dist_m, point_m};
use crate::kernels::geometry::predicates::{Crossing, segments};
use crate::rng::StageRng;
use crate::stage::StageError;
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph};
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::planned::stubs;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, run};
use crate::stages::settlement::values::{Centre, Gate, GateKind, Wall};
use crate::world::{Layer, MapFrame, World};

const N: usize = 100;
const CELL: f64 = 4.0;
const R_BUILT: f64 = 330.0;
const ID: &str = "organic_streets";

fn town() -> Town {
    Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "road", "road-1")
}

fn planned(town: &Town) -> World {
    let mut world = town.world();
    run(&SitePlan, &mut world, "").unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    world
}

fn grown(mut world: World, params: &str) -> Result<World, StageError> {
    run(&OrganicStreets, &mut world, params)?;
    Ok(world)
}

fn graph_of(world: &World) -> &StreetGraph {
    world.value::<StreetGraph>("street_graph").unwrap()
}

fn organic(graph: &StreetGraph) -> impl Iterator<Item = &crate::stages::settlement::graph::Edge> {
    graph.edges.iter().filter(|e| e.stage == ID)
}

fn find(parent: &mut [usize], i: usize) -> usize {
    let mut i = i;
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// `E − V + C`: the number of independent cycles of the graph.
fn cycles(graph: &StreetGraph) -> usize {
    let (components, nodes) = components_and_nodes(graph);
    graph.edges.len() + components - nodes
}

/// The number of connected components of the graph's nodes.
fn components(graph: &StreetGraph) -> usize {
    components_and_nodes(graph).0
}

/// The number of connected components and the number of nodes.
fn components_and_nodes(graph: &StreetGraph) -> (usize, usize) {
    let ids: Vec<u32> = graph.nodes.iter().map(|n| n.id).collect();
    let index = |id: u32| ids.iter().position(|&n| n == id).unwrap();
    let mut parent: Vec<usize> = (0..ids.len()).collect();
    let mut components = ids.len();
    for e in &graph.edges {
        let (a, b) = (find(&mut parent, index(e.a)), find(&mut parent, index(e.b)));
        if a != b {
            parent[a] = b;
            components -= 1;
        }
    }
    (components, ids.len())
}

#[test]
fn candidates_keep_their_spacing() {
    // One street along row 50; every cell has interest 1. A kept point marks itself as a street
    // (as the stage marks its way), so kept points also keep the spacing from each other.
    let frame = MapFrame {
        rows: N,
        cols: N,
        cell_m: CELL,
    };
    let mut streets = Grid::filled(N, N, false);
    for c in 0..N {
        streets.set(50, c, true);
    }
    let interest = Grid::filled(N, N, 1.0);
    let mut spacing = Spacing::new(&streets, &frame, 30.0).unwrap();
    let mut rng = StageRng::for_key(1, "spacing");
    let mut kept: Vec<usize> = Vec::new();
    for d in candidates::draw(&mut rng, 400, N * N) {
        if spacing.clear(d.cell) && candidates::kept(d, &interest) {
            spacing.mark(&[d.cell], 0.0);
            kept.push(d.cell);
        }
    }
    assert!(kept.len() >= 5, "{}", kept.len());
    let centre = |i: usize| frame.index_centre_m(i);
    for (k, &a) in kept.iter().enumerate() {
        let [_, y] = centre(a);
        assert!(
            (y - centre(50 * N)[1]).abs() >= 30.0,
            "{a} is near the street"
        );
        for &b in &kept[..k] {
            let ([ax, ay], [bx, by]) = (centre(a), centre(b));
            assert!(libm::hypot(ax - bx, ay - by) >= 30.0, "{a} and {b}");
        }
    }
    // Interest 0 keeps nothing; negative interest (water) is clamped to 0.
    for value in [0.0, -1.0] {
        let none = Grid::filled(N, N, value);
        let mut rng = StageRng::for_key(1, "spacing");
        let draws = candidates::draw(&mut rng, 400, N * N);
        assert!(draws.iter().all(|&d| !candidates::kept(d, &none)));
    }
}

#[test]
fn the_attempt_budget_bounds_the_work() {
    // The stream draws exactly `attempts` cells, each a `below` and a `uniform`.
    let mut rng = StageRng::for_key(7, "budget");
    let mut twin = rng.clone();
    let draws = candidates::draw(&mut rng, 37, N * N);
    assert_eq!(draws.len(), 37);
    for d in &draws {
        assert_eq!(usize::try_from(twin.below(10_000)).unwrap(), d.cell);
        assert_eq!(twin.uniform().to_bits(), d.u.to_bits());
    }
    assert_eq!(rng.next_u64(), twin.next_u64());
    // No attempt lays nothing: the graph is the main streets' graph.
    let world = planned(&town());
    let before = graph_of(&world).clone();
    let after = grown(planned(&town()), "attempts = 0").unwrap();
    assert_eq!(graph_of(&after), &before);
    // More attempts lay more streets, never more than one per attempt (plus its loop).
    let some = grown(planned(&town()), "attempts = 300").unwrap();
    let lines: BTreeSet<u32> = organic(graph_of(&some)).map(|e| e.id).collect();
    assert!(!lines.is_empty());
    assert!(lines.len() <= 2 * 300);
}

#[test]
fn the_class_switches_to_lane_after_street_km() {
    let after = grown(planned(&town()), "street_km = 0.2\nattempts = 600").unwrap();
    let graph = graph_of(&after);
    let streets: BTreeSet<u32> = organic(graph)
        .filter(|e| e.class == StreetClass::Street)
        .map(|e| e.id)
        .collect();
    let lanes: BTreeSet<u32> = organic(graph)
        .filter(|e| e.class == StreetClass::Lane)
        .map(|e| e.id)
        .collect();
    assert!(
        !streets.is_empty() && !lanes.is_empty(),
        "{streets:?} {lanes:?}"
    );
    // Every street was laid before the first lane.
    assert!(streets.last() < lanes.first(), "{streets:?} {lanes:?}");
    assert!(graph.length_m(StreetClass::Street) >= 200.0);
    // With no street length at all every new street is a lane.
    let all_lanes = grown(planned(&town()), "street_km = 0.0\nattempts = 600").unwrap();
    assert!(organic(graph_of(&all_lanes)).count() > 10);
    assert!(organic(graph_of(&all_lanes)).all(|e| e.class == StreetClass::Lane));
    // The lanes join the graph too: as many components as the main streets alone.
    let base = components(graph_of(&planned(&town())));
    assert_eq!(components(graph_of(&all_lanes)), base);
    assert_eq!(components(graph), base);
    // Widths follow the class.
    assert!(organic(graph).all(|e| {
        let want = if e.class == StreetClass::Lane {
            4.0
        } else {
            6.0
        };
        (e.width_m - want).abs() < 1e-12
    }));
}

#[test]
fn no_loops_with_loop_p_zero() {
    let world = planned(&town());
    let base = cycles(graph_of(&world));
    let tree = grown(planned(&town()), "loop_p = 0.0\nattempts = 600").unwrap();
    assert!(organic(graph_of(&tree)).count() > 10);
    assert_eq!(cycles(graph_of(&tree)), base);
    // Every organic line joins the graph: no new component (a floating line would add one
    // without changing E - V + C).
    let joined = components(graph_of(&world));
    assert_eq!(components(graph_of(&tree)), joined);
    let looped = grown(planned(&town()), "loop_p = 1.0\nattempts = 600").unwrap();
    assert!(cycles(graph_of(&looped)) > base);
}

#[test]
fn the_same_seed_lays_the_same_streets_inside_the_zone() {
    let world = planned(&town());
    let params = "zone = \"core\"";
    let (a, b) = (
        grown(planned(&town()), params).unwrap(),
        grown(planned(&town()), params).unwrap(),
    );
    assert_eq!(graph_of(&a), graph_of(&b));
    assert_eq!(a.u8("streets").unwrap(), b.u8("streets").unwrap());
    // The free ends (the candidates) lie in the core: the default core of site_plan.
    let centre = world.value::<Centre>("centre").unwrap().at;
    let zones = world
        .value::<crate::stages::settlement::values::Zones>("zones")
        .unwrap();
    let core = zones.zones.iter().find(|z| z.name == "core").unwrap();
    let outer = core.outer_m.unwrap();
    let graph = graph_of(&a);
    assert!(organic(graph).count() > 0);
    for e in organic(graph) {
        let free = e.line[0];
        assert!(dist_m(free, centre) < outer + 2.0 * CELL + 30.0, "{free:?}");
    }
    let unknown = grown(planned(&town()), "zone = \"suburbs\"").unwrap_err();
    assert!(
        matches!(&unknown, StageError::Failed { message, .. } if message.contains("`suburbs`")),
        "{unknown:?}"
    );
}

/// The distance from `p` to the segment `a`-`b`, m.
fn to_segment(p: Point, a: Point, b: Point) -> f64 {
    let ([px, py], [ax, ay], [bx, by]) = (point_m(p), point_m(a), point_m(b));
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    libm::hypot(px - (ax + t * dx), py - (ay + t * dy))
}

#[test]
fn streets_never_cross_the_wall_except_at_gates() {
    let mut world = planned(&town());
    let at = point_m(world.value::<Centre>("centre").unwrap().at);
    let half = 80.0;
    let ring = vec![
        lattice(at[0] - half, at[1] - half),
        lattice(at[0] + half, at[1] - half),
        lattice(at[0] + half, at[1] + half),
        lattice(at[0] - half, at[1] + half),
    ];
    // The gate: where the main street crosses the ring.
    let graph = graph_of(&world).clone();
    let ring_ref = &ring;
    let gates: Vec<Gate> = graph
        .edges
        .iter()
        .flat_map(|e| e.line.windows(2).map(|s| (s[0], s[1])).collect::<Vec<_>>())
        .flat_map(|(a, b)| {
            (0..4).filter_map(move |k| {
                let (c, d) = (ring_ref[k], ring_ref[(k + 1) % 4]);
                match segments(a, b, c, d) {
                    Crossing::Proper(q) | Crossing::Touch(q) => Some(Gate {
                        at: Point::new(
                            i32::try_from(q.x / q.den).unwrap(),
                            i32::try_from(q.y / q.den).unwrap(),
                        ),
                        kind: GateKind::Gate,
                        edge: None,
                    }),
                    _ => None,
                }
            })
        })
        .collect();
    assert_eq!(gates.len(), 1, "{gates:?}");
    let wall = Wall {
        ring: ring.clone(),
        band: Polygon {
            outer: ring.clone(),
            holes: Vec::new(),
        },
        thickness_m: 2.0,
        height_m: 8.0,
        gates: gates.clone(),
        towers: Vec::new(),
    };
    world.insert("wall", Layer::Value(Box::new(wall))).unwrap();
    let after = grown(world, "attempts = 1500\nloop_p = 1.0").unwrap();
    let graph = graph_of(&after);
    let gate = gates[0].at;
    let mut outside = 0;
    for e in organic(graph) {
        for s in e.line.windows(2) {
            let ([x, y], half) = (point_m(s[0]), half - 1.0);
            if (x - at[0]).abs() > half || (y - at[1]).abs() > half {
                outside += 1;
            }
            for k in 0..4 {
                if segments(s[0], s[1], ring[k], ring[(k + 1) % 4]) != Crossing::None {
                    let off = to_segment(gate, s[0], s[1]);
                    assert!(
                        off <= 3.0 * CELL,
                        "{s:?} crosses the wall {off} m from the gate"
                    );
                }
            }
        }
    }
    assert!(outside > 0, "no organic street outside the wall");
    assert!(organic(graph).count() > 10);
}

#[test]
fn a_street_that_never_joined_is_removed() {
    // The graph the stage started from, and a street of this stage that touches none of it.
    let mut base = StreetGraph::new();
    base.add_line(
        &[lattice(0.0, 100.0), lattice(200.0, 100.0)],
        StreetClass::MainStreet,
        8.0,
        false,
        "main_streets",
        None,
    )
    .unwrap();
    let line = |a: [f64; 2], b: [f64; 2]| Line {
        points: vec![lattice(a[0], a[1]), lattice(b[0], b[1])],
        class: StreetClass::Lane,
        width_m: 4.0,
        bridge: false,
        stage: ID.to_owned(),
        entry: None,
    };
    // One street joins the main street, one floats.
    let lines = [
        line([100.0, 100.0], [100.0, 160.0]),
        line([50.0, 300.0], [90.0, 300.0]),
    ];
    let mut graph = base.clone();
    let ids = graph.add_lines(&lines).unwrap();
    let (clean, removed) = stubs::remove_islands(&base, graph, &lines, &ids, ID).unwrap();
    assert_eq!(removed, 1);
    assert_eq!(organic(&clean).count(), 1);
    assert_eq!(components(&clean), 1);
    // Nothing floats: nothing goes.
    let mut joined = base.clone();
    let ids = joined.add_lines(&lines[..1]).unwrap();
    let (same, removed) =
        stubs::remove_islands(&base, joined.clone(), &lines[..1], &ids, ID).unwrap();
    assert_eq!((removed, &same), (0, &joined));
}
