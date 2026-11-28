//! Tests of `main_streets` on synthetic windows of 4 m cells (`test_support::Town`), each
//! planned by `site_plan` first.

use std::collections::{BTreeMap, BTreeSet};

use super::MainStreets;
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::stage::StageError;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, run};
use crate::stages::settlement::values::Centre;
use crate::world::World;

const N: usize = 100;
const CELL: f64 = 4.0;
const R_BUILT: f64 = 330.0;

fn laid(town: &Town, params: &str) -> Result<World, StageError> {
    let mut world = town.world();
    run(&SitePlan, &mut world, "").unwrap();
    run(&MainStreets, &mut world, params)?;
    Ok(world)
}

fn graph_of(world: &World) -> &StreetGraph {
    world.value::<StreetGraph>("street_graph").unwrap()
}

fn centre(world: &World) -> Point {
    world.value::<Centre>("centre").unwrap().at
}

/// The number of edge ends at each node.
fn degrees(graph: &StreetGraph) -> BTreeMap<u32, usize> {
    let mut out = BTreeMap::new();
    for e in &graph.edges {
        *out.entry(e.a).or_default() += 1;
        *out.entry(e.b).or_default() += 1;
    }
    out
}

/// The nodes reachable from `from` over the edges.
fn reachable(graph: &StreetGraph, from: u32) -> BTreeSet<u32> {
    let mut seen = BTreeSet::from([from]);
    let mut todo = vec![from];
    while let Some(n) = todo.pop() {
        for e in &graph.edges {
            for (x, y) in [(e.a, e.b), (e.b, e.a)] {
                if x == n && seen.insert(y) {
                    todo.push(y);
                }
            }
        }
    }
    seen
}

fn node_point(graph: &StreetGraph, id: u32) -> Point {
    graph.nodes.iter().find(|n| n.id == id).unwrap().at
}

fn distance(a: Point, b: Point) -> f64 {
    let (a, b) = (point_m(a), point_m(b));
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

#[test]
fn main_streets_merge_before_the_square() {
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 140.0], "road", "road-1")
        .entry([0.0, 260.0], "road", "road-2");
    let junctions = |params: &str| {
        let world = laid(&town, params).unwrap();
        let graph = graph_of(&world);
        let at = centre(&world);
        degrees(graph)
            .into_iter()
            .filter(|&(n, d)| d >= 3 && distance(node_point(graph, n), at) > 14.0)
            .count()
    };
    assert!(junctions("") >= 1);
    // Without the merge discount the two streets meet only at the centre.
    assert_eq!(junctions("route = { merge_discount = 1.0 }"), 0);
}

#[test]
fn two_entries_at_one_cell_share_a_node() {
    // Two entries 1 m apart in the same edge cell: both streets reach one node right away.
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 201.0], "road", "road-a")
        .entry([0.0, 202.5], "track", "road-b");
    let world = laid(&town, "").unwrap();
    let graph = graph_of(&world);
    let next = |p: Point| {
        let id = graph.node_at(p).expect("a node at the entry");
        let ends: Vec<u32> = graph
            .edges
            .iter()
            .filter_map(|e| match (e.a == id, e.b == id) {
                (true, _) => Some(e.b),
                (_, true) => Some(e.a),
                _ => None,
            })
            .collect();
        assert_eq!(ends.len(), 1, "{p:?}: {ends:?}");
        ends[0]
    };
    let [a, b] = [&town.entries[0], &town.entries[1]].map(|e| next(e.at));
    assert_eq!(a, b);
    // Two entries at the very same point give one node with one edge.
    let same = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 150.0], "road", "road-a")
        .entry([0.0, 150.0], "road", "road-b");
    let world = laid(&same, "").unwrap();
    let graph = graph_of(&world);
    let id = graph.node_at(same.entries[0].at).unwrap();
    let touching = graph
        .edges
        .iter()
        .filter(|e| e.a == id || e.b == id)
        .count();
    assert_eq!(touching, 1);
}

#[test]
fn an_entry_on_a_river_bridges_or_fails_naming_it() {
    // A river 12 m wide along the west edge: the street bridges it straight inwards.
    let narrow = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 200.0], "road", "road-1")
        .water_where(2, |_, c| c <= 2);
    let world = laid(&narrow, "").unwrap();
    let bridges: Vec<_> = graph_of(&world).edges.iter().filter(|e| e.bridge).collect();
    assert_ne!(bridges.len(), 0);
    assert!(bridges.iter().all(|e| e.entry.as_deref() == Some("road-1")));
    assert_eq!(world.u8("streets").unwrap().get(50, 1), 3);
    // One 60 m wide is beyond the longest bridge: the stage fails naming the entry.
    let wide = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 200.0], "road", "road-1")
        .entry([400.0, 200.0], "road", "road-2")
        .water_where(2, |_, c| c <= 14);
    let err = laid(&wide, "").unwrap_err().to_string();
    assert!(err.contains("road-1") && !err.contains("road-2"), "{err}");
    // A stream across the way is bridged too, never forded.
    let stream = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 200.0], "road", "road-1")
        .water_where(1, |_, c| c == 25);
    let world = laid(&stream, "").unwrap();
    assert!(graph_of(&world).edges.iter().any(|e| e.bridge));
}

#[test]
fn every_entry_reaches_the_centre() {
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 120.0], "main", "road-w")
        .entry([400.0, 300.0], "road", "road-e")
        .entry([180.0, 0.0], "track", "road-n")
        .entry([260.0, 400.0], "trail", "road-s");
    let world = laid(&town, "").unwrap();
    let graph = graph_of(&world);
    let at = graph.node_at(centre(&world)).expect("a node at the centre");
    let joined = reachable(graph, at);
    for (entry, width) in town.entries.iter().zip([8.0, 7.0, 6.0, 5.0]) {
        let id = graph.node_at(entry.at).expect("a node at the entry");
        assert!(joined.contains(&id), "{entry:?}");
        let first = graph.edges.iter().find(|e| e.a == id || e.b == id).unwrap();
        assert_eq!(first.class, StreetClass::MainStreet);
        assert_eq!(first.stage, "main_streets");
        assert_eq!(first.entry, entry.road);
        assert!((first.width_m - width).abs() < 1e-12, "{entry:?}");
    }
    let streets = world.u8("streets").unwrap();
    assert_eq!(
        streets.as_slice()[town.frame.index_at_m(point_m(centre(&world)))],
        3
    );
    // An entry in a pocket walled off by a lake 120 m wide fails, naming it.
    let pocket = Town::flat(N, CELL, R_BUILT)
        .entry([400.0, 200.0], "road", "road-1")
        .entry([0.0, 20.0], "road", "road-2")
        .water_where(3, |r, c| r < 40 && c < 40 && !(r < 10 && c < 10));
    let err = laid(&pocket, "").unwrap_err().to_string();
    assert!(err.contains("road-2") && !err.contains("road-1"), "{err}");
}

#[test]
fn a_town_without_entries_lays_no_street() {
    let town = Town::flat(N, CELL, R_BUILT);
    let world = laid(&town, "").unwrap();
    assert_eq!(graph_of(&world).edges.len(), 0);
    assert!(
        world
            .u8("streets")
            .unwrap()
            .as_slice()
            .iter()
            .all(|&s| s == 0)
    );
}

#[test]
fn an_entry_of_an_unknown_class_fails_naming_it() {
    let town = Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "highway", "road-7");
    // `site_plan` routes by the class too and fails first.
    let err = run(&SitePlan, &mut town.world(), "")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("site_plan") && err.contains("road-7") && err.contains("highway"),
        "{err}"
    );
    // `main_streets` names it as well.
    let planned = Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "road", "road-1");
    let mut world = planned.world();
    run(&SitePlan, &mut world, "").unwrap();
    world.remove("entries");
    let entries = crate::stages::settlement::values::Entries {
        entries: town.entries.clone(),
    };
    world
        .insert("entries", crate::world::Layer::Value(Box::new(entries)))
        .unwrap();
    let err = run(&MainStreets, &mut world, "").unwrap_err().to_string();
    assert!(
        err.contains("main_streets") && err.contains("road-7") && err.contains("highway"),
        "{err}"
    );
}

#[test]
fn the_same_input_lays_the_same_graph() {
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 120.0], "main", "road-w")
        .entry([400.0, 300.0], "road", "road-e");
    let a = laid(&town, "").unwrap();
    let b = laid(&town, "").unwrap();
    assert_eq!(graph_of(&a), graph_of(&b));
}

#[test]
fn a_street_keeps_the_grade_limit_of_its_entry_road() {
    // Ground rising 0.2 eastwards: a track (0.15) climbs it in knight moves (0.089), a main
    // road (0.08) cannot move east at all.
    let tilted = |town: Town| {
        let mut town = town;
        for r in 0..N {
            for c in 0..N {
                let [x, _] = town.frame.centre_m(r, c);
                town.height.set(r, c, 0.2 * x);
            }
        }
        town
    };
    let track = tilted(Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "track", "road-t"));
    laid(&track, "").unwrap();
    let both = tilted(
        Town::flat(N, CELL, R_BUILT)
            .entry([0.0, 200.0], "track", "road-t")
            .entry([0.0, 100.0], "main", "road-m"),
    );
    let err = laid(&both, "").unwrap_err().to_string();
    assert!(err.contains("road-m") && !err.contains("road-t"), "{err}");
}
