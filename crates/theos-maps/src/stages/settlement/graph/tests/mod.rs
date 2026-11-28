use super::*;
use crate::kernels::geometry::predicates::{Crossing, segments};
use crate::rng::SplitMix64;
use crate::world::{MapFrame, ValueType};

mod noding;

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn lay(g: &mut StreetGraph, line: &[Point], class: StreetClass) -> u32 {
    g.add_line(line, class, 4.0, false, "test", None)
        .expect("laid")
}

fn node_point(g: &StreetGraph, id: u32) -> Point {
    g.nodes.iter().find(|n| n.id == id).expect("node").at
}

/// Edges of `g` as (a, b, polyline, class), with node ids resolved to points.
type EdgeShape = (
    Point,
    Point,
    Vec<Point>,
    StreetClass,
    u64,
    bool,
    String,
    Option<String>,
);

/// The graph without its ids: node points and edges with their end points resolved.
fn shape(g: &StreetGraph) -> (Vec<Point>, Vec<EdgeShape>) {
    let nodes = g.nodes.iter().map(|n| n.at).collect();
    let edges = g
        .edges
        .iter()
        .map(|e| {
            (
                node_point(g, e.a),
                node_point(g, e.b),
                e.line.clone(),
                e.class,
                e.width_m.to_bits(),
                e.bridge,
                e.stage.clone(),
                e.entry.clone(),
            )
        })
        .collect();
    (nodes, edges)
}

/// Checks the graph's invariants: edges run node to node with no node inside, and no two
/// segments meet except at a shared vertex that is a node (or the joint of two consecutive
/// segments of one edge).
fn assert_noded(g: &StreetGraph) {
    let mut segs = Vec::new();
    for (e, edge) in g.edges.iter().enumerate() {
        assert!(edge.line.len() >= 2);
        assert_eq!(edge.line[0], node_point(g, edge.a));
        assert_eq!(*edge.line.last().expect("end"), node_point(g, edge.b));
        for v in &edge.line[1..edge.line.len() - 1] {
            assert_eq!(g.node_at(*v), None, "node {v:?} inside edge {e}");
        }
        for (k, pair) in edge.line.windows(2).enumerate() {
            assert_ne!(pair[0], pair[1]);
            segs.push((e, k, pair[0], pair[1]));
        }
    }
    for (i, &(e1, k1, a, b)) in segs.iter().enumerate() {
        for &(e2, k2, c, d) in &segs[i + 1..] {
            if a.x.max(b.x) < c.x.min(d.x)
                || c.x.max(d.x) < a.x.min(b.x)
                || a.y.max(b.y) < c.y.min(d.y)
                || c.y.max(d.y) < a.y.min(b.y)
            {
                continue;
            }
            match segments(a, b, c, d) {
                Crossing::None => {}
                Crossing::Touch(q) => {
                    assert_eq!(q.den, 1);
                    let at = p(
                        i32::try_from(q.x).expect("x"),
                        i32::try_from(q.y).expect("y"),
                    );
                    assert!(
                        (at == a || at == b) && (at == c || at == d),
                        "{a:?}-{b:?} and {c:?}-{d:?} touch inside at {at:?}"
                    );
                    let joint = e1 == e2 && k1.abs_diff(k2) == 1;
                    assert!(
                        joint || g.node_at(at).is_some(),
                        "{at:?} is shared but no node"
                    );
                }
                other => panic!("{a:?}-{b:?} and {c:?}-{d:?} meet as {other:?}"),
            }
        }
    }
}

#[test]
fn a_crossing_splits_both_edges_at_one_node() {
    // On the lattice.
    let mut g = StreetGraph::new();
    lay(&mut g, &[p(0, 0), p(160, 0)], StreetClass::Street);
    lay(&mut g, &[p(80, -80), p(80, 80)], StreetClass::Street);
    assert_eq!(g.nodes.len(), 5);
    assert_eq!(g.edges.len(), 4);
    let centre = g.node_at(p(80, 0)).expect("crossing node");
    assert!(g.edges.iter().all(|e| e.a == centre || e.b == centre));
    assert_noded(&g);

    // Between lattice points: (80, 1.5) lies in the hot pixel of (80, 2).
    let mut g = StreetGraph::new();
    let h = lay(&mut g, &[p(0, 0), p(160, 3)], StreetClass::Street);
    let v = lay(&mut g, &[p(80, -80), p(80, 80)], StreetClass::Lane);
    assert_eq!(g.nodes.len(), 5);
    assert_eq!(g.edges.len(), 4);
    let centre = g.node_at(p(80, 2)).expect("rounded crossing node");
    assert!(g.edges.iter().all(|e| e.a == centre || e.b == centre));
    let parts = |id| {
        let mut parts: Vec<u32> = g
            .edges
            .iter()
            .filter(|e| e.id == id)
            .map(|e| e.part)
            .collect();
        parts.sort_unstable();
        parts
    };
    assert_eq!(parts(h), [0, 1]);
    assert_eq!(parts(v), [0, 1]);
    assert_noded(&g);
}

// Review Focus 3: "a street ending exactly on another street's vertex".
#[test]
fn an_end_on_a_vertex_makes_one_node() {
    let mut g = StreetGraph::new();
    lay(
        &mut g,
        &[p(0, 0), p(80, 0), p(160, 40)],
        StreetClass::MainStreet,
    );
    lay(&mut g, &[p(80, 80), p(80, 0)], StreetClass::Lane);
    assert_eq!(g.nodes.len(), 4);
    assert_eq!(g.edges.len(), 3);
    let joint = g.node_at(p(80, 0)).expect("one node at the vertex");
    assert!(g.edges.iter().all(|e| e.a == joint || e.b == joint));
    assert_noded(&g);

    // An end on an edge between its vertices splits it there.
    lay(&mut g, &[p(40, -64), p(40, 0)], StreetClass::Lane);
    assert_eq!(g.nodes.len(), 6);
    assert_eq!(g.edges.len(), 5);
    assert!(g.node_at(p(40, 0)).is_some());
    assert_noded(&g);
}

// Review Focus 3: "collinear overlapping streets".
#[test]
fn collinear_overlaps_merge_keeping_the_higher_class() {
    let main = [p(0, 0), p(320, 0)];
    let lane = [p(80, 0), p(240, 0)];
    let mut first = StreetGraph::new();
    lay(&mut first, &main, StreetClass::MainStreet);
    lay(&mut first, &lane, StreetClass::Lane);
    let mut second = StreetGraph::new();
    lay(&mut second, &lane, StreetClass::Lane);
    lay(&mut second, &main, StreetClass::MainStreet);
    for g in [&first, &second] {
        assert!(g.edges.iter().all(|e| e.class == StreetClass::MainStreet));
        let covering: Vec<&Edge> = g
            .edges
            .iter()
            .filter(|e| e.line.contains(&p(80, 0)) && e.line.contains(&p(240, 0)))
            .collect();
        assert_eq!(covering.len(), 1, "one edge on the shared stretch");
        assert_eq!(covering[0].line, [p(80, 0), p(240, 0)]);
        assert_eq!(g.edges.len(), 3);
        assert!((g.length_m(StreetClass::MainStreet) - 20.0).abs() < 1e-12);
        assert_noded(g);
    }
    assert_eq!(shape(&first), shape(&second));

    // A lane that overlaps part of a main street and leaves it keeps the part off the street.
    let mut g = StreetGraph::new();
    lay(&mut g, &main, StreetClass::MainStreet);
    let id = lay(
        &mut g,
        &[p(160, 0), p(400, 0), p(400, 80)],
        StreetClass::Lane,
    );
    let lane_edges: Vec<&Edge> = g.edges.iter().filter(|e| e.id == id).collect();
    assert_eq!(lane_edges.len(), 1);
    assert_eq!(lane_edges[0].line, [p(320, 0), p(400, 0), p(400, 80)]);
    assert_noded(&g);
}

/// The edge that covers the stretch from `a` to `b` (in either direction).
fn covering(g: &StreetGraph, a: Point, b: Point) -> &Edge {
    let found: Vec<&Edge> = g
        .edges
        .iter()
        .filter(|e| e.line.contains(&a) && e.line.contains(&b))
        .collect();
    assert_eq!(found.len(), 1, "one edge from {a:?} to {b:?}");
    found[0]
}

#[test]
fn equal_classes_on_one_stretch_keep_the_higher_rank_in_both_orders() {
    let long = vec![p(0, 0), p(160, 0)];
    let short = vec![p(120, 0), p(40, 0)];
    let street = |points: &Vec<Point>, width_m, bridge| Line {
        points: points.clone(),
        class: StreetClass::Street,
        width_m,
        bridge,
        stage: "test".into(),
        entry: None,
    };
    // (long line, short line, whether the long line keeps the stretch)
    let cases = [
        // The wider street wins.
        (street(&long, 4.0, false), street(&short, 6.0, false), false),
        // With equal widths, the bridge wins.
        (street(&long, 4.0, true), street(&short, 4.0, false), true),
        // With equal attributes, the line with the smaller points wins: (0, 0) first.
        (street(&long, 4.0, false), street(&short, 4.0, false), true),
    ];
    for (long_line, short_line, long_wins) in cases {
        for order in [[0, 1], [1, 0]] {
            let pair = [long_line.clone(), short_line.clone()];
            let mut g = StreetGraph::new();
            let ids = g
                .add_lines(&[pair[order[0]].clone(), pair[order[1]].clone()])
                .expect("laid");
            let (long_id, short_id) = if order[0] == 0 {
                (ids[0], ids[1])
            } else {
                (ids[1], ids[0])
            };
            let edge = covering(&g, p(40, 0), p(120, 0));
            let (winner, id, line) = if long_wins {
                (&long_line, long_id, vec![p(40, 0), p(120, 0)])
            } else {
                (&short_line, short_id, vec![p(120, 0), p(40, 0)])
            };
            assert_eq!(edge.id, id, "{order:?}");
            assert_eq!(edge.line, line, "{order:?}");
            assert_eq!((edge.width_m, edge.bridge), (winner.width_m, winner.bridge));
            assert_noded(&g);
        }
    }
}

#[test]
fn a_graph_read_back_keeps_its_ids_and_grows() {
    let mut g = StreetGraph::new();
    lay(&mut g, &[p(0, 0), p(160, 0)], StreetClass::Street);
    lay(&mut g, &[p(80, -80), p(80, 80)], StreetClass::Street);
    let json = serde_json::to_string(&g).expect("json");
    let mut back: StreetGraph = serde_json::from_str(&json).expect("read");
    assert_eq!(back, g);
    lay(&mut g, &[p(40, -80), p(40, 80)], StreetClass::Lane);
    lay(&mut back, &[p(40, -80), p(40, 80)], StreetClass::Lane);
    assert_eq!(back, g);
}

#[test]
fn a_width_that_is_not_positive_is_refused() {
    let mut g = StreetGraph::new();
    for width_m in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let laid = g.add_line(
            &[p(0, 0), p(16, 0)],
            StreetClass::Lane,
            width_m,
            false,
            "t",
            None,
        );
        assert!(matches!(laid, Err(GraphError::Width { .. })));
    }
    assert_eq!(g.edges, []);
    assert_eq!(lay(&mut g, &[p(0, 0), p(16, 0)], StreetClass::Lane), 0);
}

#[test]
fn the_raster_marks_width_and_keeps_the_higher_class() {
    let frame = MapFrame {
        rows: 10,
        cols: 10,
        cell_m: 1.0,
    };
    let mut g = StreetGraph::new();
    // A lane 3 m wide along row 4's centre line (y = 4.5 m = 72 units).
    g.add_line(
        &[p(0, 72), p(160, 72)],
        StreetClass::Lane,
        3.0,
        false,
        "test",
        None,
    )
    .expect("laid");
    // A main street 1 m wide down column 4's centre line.
    g.add_line(
        &[p(72, 0), p(72, 160)],
        StreetClass::MainStreet,
        1.0,
        false,
        "test",
        None,
    )
    .expect("laid");
    let grid = rasterise(&g, &frame);
    for r in 0..10 {
        for c in 0..10 {
            let want = match (c, r) {
                (4, _) => 3,
                (_, 3..=5) => 1,
                _ => 0,
            };
            assert_eq!(grid.get(r, c), want, "cell ({r}, {c})");
        }
    }
}

#[test]
fn queries_find_nodes_points_and_lengths() {
    let mut g = StreetGraph::new();
    assert_eq!(g.nearest(p(0, 0)), None);
    let id = g
        .add_line(
            &[p(0, 0), p(160, 0)],
            StreetClass::Street,
            5.0,
            true,
            "main_streets",
            Some("road-1"),
        )
        .expect("laid");
    assert_eq!(g.node_at(p(0, 0)), g.nodes.first().map(|n| n.id));
    assert_eq!(g.node_at(p(80, 0)), None);
    // The foot (40, 0) of (40, 33) on the street.
    assert_eq!(g.nearest(p(40, 33)), Some((id, p(40, 0))));
    assert!((g.length_m(StreetClass::Street) - 10.0).abs() < 1e-12);
    let edge = &g.edges[0];
    assert_eq!(
        (edge.bridge, edge.stage.as_str(), edge.entry.as_deref()),
        (true, "main_streets", Some("road-1"))
    );
    assert_eq!(StreetGraph::NAME, "street_graph");
    assert_eq!(StreetClass::MainStreet.code(), 3);
}

// The street's edges bend at (50, 0) where the cross street's crossing (50, 0.5) rounds; the
// foot on the bent edge would round to (26, 1), a pixel the laid street misses. The nearest
// point comes from the laid street, so a lane ending there is noded onto it.
#[test]
fn a_line_ending_at_the_nearest_point_is_noded_onto_the_street() {
    let mut g = StreetGraph::new();
    let street = lay(&mut g, &[p(0, 0), p(100, 1)], StreetClass::Street);
    lay(&mut g, &[p(50, -10), p(50, 10)], StreetClass::Street);
    let (id, q) = g.nearest(p(25, 30)).expect("nearest");
    assert_eq!((id, q), (street, p(25, 0)));
    lay(&mut g, &[p(25, 30), q], StreetClass::Lane);
    let node = g.node_at(q).expect("a node where the lane ends");
    let street_edges = g
        .edges
        .iter()
        .filter(|e| e.id == street && (e.a == node || e.b == node))
        .count();
    assert_eq!(street_edges, 2, "the street is split where the lane ends");
    assert_noded(&g);
}

/// The graph's nodes and edges against the from-scratch oracle.
fn assert_matches_scratch(g: &StreetGraph) {
    let (nodes, edges) = g.scratch_build();
    assert_eq!(g.nodes.iter().map(|n| n.at).collect::<Vec<_>>(), nodes);
    let kept: Vec<(u32, u32, Vec<Point>)> = g
        .edges
        .iter()
        .map(|e| (e.id, e.part, e.line.clone()))
        .collect();
    assert_eq!(kept, edges);
}

// Task 21: a gate splits a main street where the wall crosses it.
#[test]
fn split_at_puts_a_node_on_a_street_and_keeps_its_line_id() {
    let mut g = StreetGraph::new();
    let street = lay(&mut g, &[p(0, 0), p(160, 3)], StreetClass::MainStreet);
    // (80, 1.5) lies on the street, in the hot pixel of (80, 2).
    let node = g.split_at(p(80, 2)).expect("on the street");
    assert_eq!(g.node_at(p(80, 2)), Some(node));
    let mut parts: Vec<(u32, u32)> = g.edges.iter().map(|e| (e.id, e.part)).collect();
    parts.sort_unstable();
    assert_eq!(parts, [(street, 0), (street, 1)]);
    assert!(g.edges.iter().all(|e| e.a == node || e.b == node));
    assert_matches_scratch(&g);
    assert_noded(&g);

    // A later line crossing elsewhere keeps the split; laying in another order gives the same.
    lay(&mut g, &[p(40, -40), p(40, 40)], StreetClass::Lane);
    assert_eq!(g.node_at(p(80, 2)), Some(node));
    assert_matches_scratch(&g);
    assert_noded(&g);

    // A split on an existing node changes nothing but the laid lines.
    let before = shape(&g);
    assert_eq!(g.split_at(p(80, 2)), Ok(node));
    assert_eq!(shape(&g), before);

    // A graph read back keeps the split.
    let json = serde_json::to_string(&g).expect("json");
    let mut back: StreetGraph = serde_json::from_str(&json).expect("read");
    lay(&mut back, &[p(120, -40), p(120, 40)], StreetClass::Lane);
    lay(&mut g, &[p(120, -40), p(120, 40)], StreetClass::Lane);
    assert_eq!(back, g);
    assert_eq!(g.node_at(p(80, 2)), Some(node));
}

#[test]
fn split_at_refuses_a_point_off_every_street() {
    let mut g = StreetGraph::new();
    assert_eq!(
        g.split_at(p(0, 0)),
        Err(GraphError::OffStreet { at: p(0, 0) })
    );
    lay(&mut g, &[p(0, 0), p(160, 0)], StreetClass::Street);
    let before = g.clone();
    assert_eq!(
        g.split_at(p(80, 1)),
        Err(GraphError::OffStreet { at: p(80, 1) })
    );
    assert_eq!(g, before);
}
