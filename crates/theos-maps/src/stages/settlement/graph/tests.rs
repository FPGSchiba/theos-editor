use super::*;
use crate::kernels::geometry::predicates::{Crossing, segments};
use crate::rng::SplitMix64;
use crate::world::{MapFrame, ValueType};

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn lay(g: &mut StreetGraph, line: &[Point], class: StreetClass) -> u32 {
    g.add_line(line, class, 4.0, false, "test", None)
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

fn random_lines(
    seed: u64,
    count: usize,
    span: u64,
    max_points: u64,
) -> Vec<(Vec<Point>, StreetClass)> {
    let mut rng = SplitMix64::new(seed);
    let mut coord = || i32::try_from(rng.next() % span).expect("coord");
    let mut lines = Vec::new();
    for _ in 0..count {
        let n =
            2 + usize::try_from(u64::from(coord().unsigned_abs()) % (max_points - 1)).expect("n");
        let line = (0..n).map(|_| p(coord(), coord())).collect();
        let class = match coord() % 3 {
            0 => StreetClass::Lane,
            1 => StreetClass::Street,
            _ => StreetClass::MainStreet,
        };
        lines.push((line, class));
    }
    lines
}

#[test]
fn snap_rounding_creates_no_new_crossing() {
    // 200 random segments over 250 m, then 40 random polylines packed into 4 m so that many
    // crossings share hot pixels and rounded segments pass near other hot pixels.
    for (seed, count, span, max_points) in [(29, 200, 4000, 2), (14, 40, 64, 4)] {
        let mut g = StreetGraph::new();
        for (line, class) in random_lines(seed, count, span, max_points) {
            lay(&mut g, &line, class);
        }
        assert!(g.edges.len() > count, "the lines cross");
        assert_noded(&g);
    }
}

// Review Focus 7: "ordering of nodes and edges after noding".
#[test]
fn node_and_edge_order_is_canonical() {
    let lines = [
        (vec![p(0, 0), p(320, 0)], StreetClass::MainStreet),
        (vec![p(160, -160), p(160, 160)], StreetClass::Street),
        (vec![p(0, -100), p(320, 100)], StreetClass::Lane),
        (vec![p(0, 37), p(320, 40)], StreetClass::Lane),
        (
            vec![p(240, 0), p(240, 120), p(300, 120)],
            StreetClass::Street,
        ),
        (vec![p(40, 0), p(120, 0)], StreetClass::Lane),
    ];
    let mut forward = StreetGraph::new();
    for (line, class) in &lines {
        lay(&mut forward, line, *class);
    }
    let mut backward = StreetGraph::new();
    for (line, class) in lines.iter().rev() {
        lay(&mut backward, line, *class);
    }
    assert_eq!(shape(&forward), shape(&backward));
    assert!(forward.nodes.windows(2).all(|w| w[0].at < w[1].at));
    let ends: Vec<(Point, Point)> = forward
        .edges
        .iter()
        .map(|e| (node_point(&forward, e.a), node_point(&forward, e.b)))
        .collect();
    assert!(ends.windows(2).all(|w| w[0] <= w[1]));
    assert_noded(&forward);

    // Random lines packed into 4 m, and two streets of one class on one stretch.
    let mut lines = random_lines(7, 30, 64, 4);
    let mut forward = StreetGraph::new();
    let mut backward = StreetGraph::new();
    for (line, class) in &lines {
        lay(&mut forward, line, *class);
    }
    forward.add_line(
        &[p(0, 0), p(64, 0)],
        StreetClass::Street,
        6.0,
        true,
        "a",
        None,
    );
    backward.add_line(
        &[p(0, 0), p(64, 0)],
        StreetClass::Street,
        6.0,
        true,
        "a",
        None,
    );
    lines.reverse();
    for (line, class) in &lines {
        lay(&mut backward, line, *class);
    }
    assert_eq!(shape(&forward), shape(&backward));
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
    );
    // A main street 1 m wide down column 4's centre line.
    g.add_line(
        &[p(72, 0), p(72, 160)],
        StreetClass::MainStreet,
        1.0,
        false,
        "test",
        None,
    );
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
    let id = g.add_line(
        &[p(0, 0), p(160, 0)],
        StreetClass::Street,
        5.0,
        true,
        "main_streets",
        Some("road-1"),
    );
    assert_eq!(g.node_at(p(0, 0)), g.nodes.first().map(|n| n.id));
    assert_eq!(g.node_at(p(80, 0)), None);
    // The foot (40, 0) of (40, 33) on the street.
    assert_eq!(g.nearest(p(40, 33)), Some((id, p(40, 0))));
    // A foot between lattice points rounds to the point whose hot pixel holds it.
    g.add_line(
        &[p(0, 16), p(160, 19)],
        StreetClass::Lane,
        3.0,
        false,
        "test",
        None,
    );
    let (_, q) = g.nearest(p(80, 30)).expect("nearest");
    let lane = g.add_line(&[p(80, 30), q], StreetClass::Lane, 3.0, false, "test", None);
    assert!(
        g.node_at(q).is_some(),
        "a line ending at the nearest point is noded there"
    );
    assert!(g.edges.iter().any(|e| e.id == lane));
    assert!((g.length_m(StreetClass::Street) - 10.0).abs() < 1e-12);
    let edge = &g.edges[0];
    assert_eq!(
        (edge.bridge, edge.stage.as_str(), edge.entry.as_deref()),
        (true, "main_streets", Some("road-1"))
    );
    assert_eq!(StreetGraph::NAME, "street_graph");
    assert_eq!(StreetClass::MainStreet.code(), 3);
    assert_noded(&g);
}
