//! Snap rounding properties: no new crossings, the classic hazards, order independence, the
//! kept graph against the from-scratch oracle, and the timing probe.

use super::*;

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

/// Shuffles `items` with a Fisher–Yates pass driven by `seed`.
fn shuffled<T: Clone>(items: &[T], seed: u64) -> Vec<T> {
    let mut rng = SplitMix64::new(seed);
    let mut out = items.to_vec();
    for i in (1..out.len()).rev() {
        let j = usize::try_from(rng.next() % (u64::try_from(i).expect("i") + 1)).expect("j");
        out.swap(i, j);
    }
    out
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

    // Random lines packed into 4 m, laid in seeded shuffles, give one graph.
    let lines = random_lines(7, 30, 64, 4);
    let mut first: Option<StreetGraph> = None;
    for seed in [0, 1, 2, 3] {
        let mut g = StreetGraph::new();
        for (line, class) in shuffled(&lines, seed) {
            lay(&mut g, &line, class);
        }
        match &first {
            None => first = Some(g),
            Some(f) => assert_eq!(shape(f), shape(&g), "shuffle {seed}"),
        }
    }
}

// The hazard snap rounding exists for: rounding the crossing of `l1` and `l2` to its pixel
// centre bends `l1` across `l3`, which runs parallel to `l1` through that pixel. Hobby's rule
// routes `l3` through the centre too.
#[test]
fn a_segment_through_a_rounded_crossing_is_routed_through_it() {
    let l1 = [p(0, 0), p(40, 31)];
    let l2 = [p(0, 31), p(40, 0)];
    let l3 = [p(1, 1), p(41, 32)];
    // l1 and l2 cross at (20, 15.5), in the pixel of (20, 16); l3 passes it at y = 15.725.
    let centre = p(20, 16);
    assert!(matches!(
        segments(l1[0], l1[1], l3[0], l3[1]),
        Crossing::None
    ));
    assert!(
        matches!(segments(l1[0], centre, l3[0], l3[1]), Crossing::Proper(_)),
        "naive rounding would make a crossing"
    );
    let mut g = StreetGraph::new();
    for line in [&l1[..], &l2[..], &l3[..]] {
        lay(&mut g, line, StreetClass::Street);
    }
    // l1 also passes the pixel of l3's end (1, 1), so the two share the stretch from there to
    // the centre and merge; four edges leave the centre.
    let node = g.node_at(centre).expect("a node at the centre");
    assert_eq!(
        g.edges
            .iter()
            .filter(|e| e.a == node || e.b == node)
            .count(),
        4
    );
    assert!(g.node_at(p(1, 1)).is_some());
    assert_noded(&g);
}

#[test]
fn three_lines_through_one_pixel_meet_at_one_node() {
    let mut g = StreetGraph::new();
    lay(&mut g, &[p(0, 0), p(40, 31)], StreetClass::Street);
    lay(&mut g, &[p(0, 31), p(40, 0)], StreetClass::Street);
    lay(&mut g, &[p(20, -10), p(20, 40)], StreetClass::Lane);
    let centre = g.node_at(p(20, 16)).expect("the shared node");
    assert_eq!(g.nodes.len(), 7);
    assert_eq!(g.edges.len(), 6);
    assert!(g.edges.iter().all(|e| e.a == centre || e.b == centre));
    assert_noded(&g);
}

#[test]
fn the_kept_graph_equals_noding_from_scratch() {
    // One by one and in batches, against the from-scratch oracle.
    for (seed, count, span, max_points) in [(3, 40, 64, 4), (4, 60, 800, 4), (5, 120, 4000, 3)] {
        let lines = random_lines(seed, count, span, max_points);
        let mut one = StreetGraph::new();
        for (line, class) in &lines {
            lay(&mut one, line, *class);
            let (nodes, edges) = one.scratch_build();
            assert_eq!(one.nodes.iter().map(|n| n.at).collect::<Vec<_>>(), nodes);
            let kept: Vec<(u32, u32, Vec<Point>)> = one
                .edges
                .iter()
                .map(|e| (e.id, e.part, e.line.clone()))
                .collect();
            assert_eq!(kept, edges, "seed {seed}");
        }
        let mut batched = StreetGraph::new();
        for chunk in lines.chunks(7) {
            let chunk: Vec<Line> = chunk
                .iter()
                .map(|(points, class)| Line {
                    points: points.clone(),
                    class: *class,
                    width_m: 4.0,
                    bridge: false,
                    stage: "test".into(),
                    entry: None,
                })
                .collect();
            batched.add_lines(&chunk).expect("laid");
        }
        assert_eq!(shape(&batched), shape(&one));
        assert_noded(&one);
    }
}

/// Street-like polylines: random walks of `steps` steps of about 10 m in a 2.4 km window.
fn street_walks(seed: u64, count: usize, steps: usize) -> Vec<Vec<Point>> {
    let mut rng = SplitMix64::new(seed);
    let mut walks = Vec::new();
    for _ in 0..count {
        let mut at = p(
            i32::try_from(rng.next() % 38_400).expect("x"),
            i32::try_from(rng.next() % 38_400).expect("y"),
        );
        let mut walk = vec![at];
        for _ in 0..steps {
            let dx = i32::try_from(rng.next() % 321).expect("dx") - 160;
            let dy = i32::try_from(rng.next() % 321).expect("dy") - 160;
            at = p(at.x + dx, at.y + dy);
            walk.push(at);
        }
        walks.push(walk);
    }
    walks
}

#[test]
#[ignore = "timing probe, run in release by hand"]
fn timing_probe_lays_streets_one_by_one() {
    for (count, steps) in [(500, 20), (2000, 20), (5000, 20)] {
        let start = std::time::Instant::now();
        let mut g = StreetGraph::new();
        for walk in street_walks(5, count, steps) {
            lay(&mut g, &walk, StreetClass::Lane);
        }
        eprintln!(
            "timing: {count} lines x {steps} segments: {:?}, {} nodes, {} edges",
            start.elapsed(),
            g.nodes.len(),
            g.edges.len()
        );
    }
}
