//! Tests of `blocks` on hand-made streets (`build`) and on a planned town (the stage). Everything
//! here is synthetic.

use super::{Blocks as BlocksStage, Ground, build};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, Polygon, twice_area};
use crate::kernels::geometry::overlay;
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph};
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, run};
use crate::stages::settlement::values::{Block, Blocks as BlocksValue, Centre, Wall};
use crate::world::{MapFrame, World};

/// The lattice point at `(x, y)` m.
fn p(x: f64, y: f64) -> Point {
    lattice(x, y)
}

/// A rectangle from `(x0, y0)` to `(x1, y1)` m.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon {
    Polygon {
        outer: vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)],
        holes: Vec::new(),
    }
}

/// A graph of lines `(width_m, points)`; returns it with the line ids.
fn streets(lines: &[(f64, &[[f64; 2]])]) -> (StreetGraph, Vec<u32>) {
    let mut graph = StreetGraph::new();
    let lines: Vec<Line> = lines
        .iter()
        .map(|(width_m, points)| Line {
            points: points.iter().map(|q| p(q[0], q[1])).collect(),
            class: StreetClass::Street,
            width_m: *width_m,
            bridge: false,
            stage: "test".to_owned(),
            entry: None,
        })
        .collect();
    let ids = graph.add_lines(&lines).unwrap();
    (graph, ids)
}

/// The blocks on `zone` around `graph`, `wall` and `cut`.
fn blocks_of(
    zone: Polygon,
    graph: &StreetGraph,
    wall: Option<&Wall>,
    cut: Vec<Polygon>,
    min_block_m2: f64,
) -> Vec<Block> {
    build(&Ground {
        zones: vec![zone],
        graph,
        wall,
        cut,
        min_block_m2,
    })
    .unwrap()
}

/// `[x0, y0, x1, y1]` of the outer ring, in units.
fn bounds(polygon: &Polygon) -> [i32; 4] {
    let xs = polygon.outer.iter().map(|q| q.x);
    let ys = polygon.outer.iter().map(|q| q.y);
    [
        xs.clone().min().unwrap(),
        ys.clone().min().unwrap(),
        xs.max().unwrap(),
        ys.max().unwrap(),
    ]
}

/// The bounds of a rectangle of `(x0, y0, x1, y1)` m, in lattice units.
fn units(x0: f64, y0: f64, x1: f64, y1: f64) -> [i32; 4] {
    bounds(&rect(x0, y0, x1, y1))
}

fn twice_area_of(polygon: &Polygon) -> i128 {
    twice_area(&polygon.outer) + polygon.holes.iter().map(|h| twice_area(h)).sum::<i128>()
}

/// The one block whose outer ring lies within `within`.
fn the_block_within(blocks: &[Block], within: [i32; 4]) -> &Block {
    let found: Vec<&Block> = blocks
        .iter()
        .filter(|b| {
            let [x0, y0, x1, y1] = bounds(&b.polygon);
            x0 >= within[0] && y0 >= within[1] && x1 <= within[2] && y1 <= within[3]
        })
        .collect();
    assert_eq!(found.len(), 1, "blocks within {within:?}: {blocks:?}");
    found[0]
}

const LOOP: [[f64; 2]; 5] = [
    [50.0, 50.0],
    [150.0, 50.0],
    [150.0, 150.0],
    [50.0, 150.0],
    [50.0, 50.0],
];

#[test]
fn four_streets_around_a_square_give_one_inset_block() {
    let sides: [&[[f64; 2]]; 4] = [
        &[[50.0, 50.0], [150.0, 50.0]],
        &[[150.0, 50.0], [150.0, 150.0]],
        &[[150.0, 150.0], [50.0, 150.0]],
        &[[50.0, 150.0], [50.0, 50.0]],
    ];
    let lines: Vec<_> = sides.iter().map(|s| (8.0, *s)).collect();
    let (graph, ids) = streets(&lines);
    let zone = rect(0.0, 0.0, 200.0, 200.0);
    let blocks = blocks_of(zone.clone(), &graph, None, Vec::new(), 60.0);
    let inner = the_block_within(&blocks, units(50.0, 50.0, 150.0, 150.0));
    assert_eq!(bounds(&inner.polygon), units(54.0, 54.0, 146.0, 146.0));
    assert_eq!(inner.polygon.outer.len(), 4);
    assert!(!inner.open);
    // Each side faces one of the four streets.
    let mut faced: Vec<u32> = inner.sides.iter().map(|s| s.unwrap()).collect();
    faced.sort_unstable();
    let mut all = ids.clone();
    all.sort_unstable();
    assert_eq!(faced, all);
    // For one width the inset is the offset of the face.
    let paths: Vec<_> = graph.edges.iter().map(|e| e.line.clone()).collect();
    let face = overlay::slice(&[zone], &paths)
        .into_iter()
        .find(|f| bounds(f) == units(50.0, 50.0, 150.0, 150.0))
        .unwrap();
    assert_eq!(
        overlay::offset(&[face], -64).unwrap(),
        vec![inner.polygon.clone()]
    );
}

#[test]
fn a_sliver_and_a_triangle_become_open_ground() {
    // Review Focus 5. Streets at x = 50 and x = 94 (6 m wide) cut a sliver off the right edge:
    // 3 m wide and 100 m long after the inset, 300 m², below the 400 m² of the recipe.
    let (graph, _) = streets(&[
        (6.0, &[[50.0, 0.0], [50.0, 100.0]]),
        (6.0, &[[94.0, 0.0], [94.0, 100.0]]),
    ]);
    let blocks = blocks_of(
        rect(0.0, 0.0, 100.0, 100.0),
        &graph,
        None,
        Vec::new(),
        400.0,
    );
    let sliver = the_block_within(&blocks, units(94.0, 0.0, 100.0, 100.0));
    assert_eq!(bounds(&sliver.polygon), units(97.0, 0.0, 100.0, 100.0));
    assert!(sliver.open, "a sliver of 300 m² is open ground");
    let big = the_block_within(&blocks, units(0.0, 0.0, 50.0, 100.0));
    assert!(!big.open);

    // A triangle of 200 m² with no street on any side is open ground at any minimum.
    let triangle = Polygon {
        outer: vec![p(0.0, 0.0), p(20.0, 0.0), p(0.0, 20.0)],
        holes: Vec::new(),
    };
    let blocks = blocks_of(triangle.clone(), &StreetGraph::new(), None, Vec::new(), 1.0);
    assert_eq!(blocks.len(), 1);
    assert!(blocks[0].open && blocks[0].sides.iter().all(Option::is_none));

    // Cut off by a street, the same triangle below the minimum is open ground too, and above it
    // a block with one street side.
    let (graph, _) = streets(&[(4.0, &[[-10.0, 0.0], [30.0, 0.0]])]);
    let small = blocks_of(triangle.clone(), &graph, None, Vec::new(), 1000.0);
    assert!(small.iter().all(|b| b.open), "{small:?}");
    let blocks = blocks_of(triangle, &graph, None, Vec::new(), 1.0);
    let below = blocks.iter().find(|b| !b.open).expect("a block");
    assert_eq!(below.sides.iter().flatten().count(), 1);
}

#[test]
fn a_block_with_a_hole_keeps_it() {
    // A street loop inside the zone: the face around it has the loop as a hole.
    let (graph, ids) = streets(&[(8.0, &LOOP)]);
    let blocks = blocks_of(rect(0.0, 0.0, 200.0, 200.0), &graph, None, Vec::new(), 60.0);
    let ring = blocks
        .iter()
        .find(|b| b.polygon.holes.len() == 1)
        .expect("the face around the loop keeps its hole");
    assert_eq!(bounds(&ring.polygon), units(0.0, 0.0, 200.0, 200.0));
    // The hole grows by half the street's width.
    let hole = Polygon {
        outer: ring.polygon.holes[0].iter().rev().copied().collect(),
        holes: Vec::new(),
    };
    assert_eq!(bounds(&hole), units(46.0, 46.0, 154.0, 154.0));
    assert!(twice_area(&ring.polygon.holes[0]) < 0);
    assert!(!ring.open);
    // Its four outer sides are the zone's edge; the loop's sides are not listed.
    assert_eq!(ring.sides, vec![None; 4]);
    // The loop's inside is a block facing the street on every side.
    let inner = the_block_within(&blocks, units(50.0, 50.0, 150.0, 150.0));
    assert!(inner.sides.iter().all(|s| *s == Some(ids[0])));
}

#[test]
fn a_block_on_both_sides_of_a_river_is_cut_by_it() {
    // A river 4 m wide down the middle (cell 4 m, column 12) and a street along the top.
    let mut water = Grid::filled(25, 25, 0_u8);
    for r in 0..25 {
        water.set(r, 12, 2);
    }
    let frame = MapFrame {
        rows: 25,
        cols: 25,
        cell_m: 4.0,
    };
    let river = super::shape::water_polygons(&frame, &water).unwrap();
    assert_eq!(river.len(), 1);
    let (graph, _) = streets(&[(4.0, &[[0.0, 5.0], [100.0, 5.0]])]);
    let blocks = blocks_of(
        rect(0.0, 0.0, 100.0, 100.0),
        &graph,
        None,
        river.clone(),
        500.0,
    );
    let built: Vec<&Block> = blocks.iter().filter(|b| !b.open).collect();
    assert_eq!(built.len(), 2, "{blocks:?}");
    for b in &built {
        let [x0, _, x1, _] = bounds(&b.polygon);
        assert!(x1 <= units(48.0, 0.0, 48.0, 0.0)[0] || x0 >= units(52.0, 0.0, 52.0, 0.0)[0]);
        assert!(b.sides.iter().any(Option::is_some));
    }
    let polygons: Vec<Polygon> = blocks.iter().map(|b| b.polygon.clone()).collect();
    assert_eq!(
        overlay::intersection(&polygons, &river),
        Vec::<Polygon>::new()
    );
}

#[test]
fn each_side_knows_its_street() {
    let (graph, ids) = streets(&[
        (6.0, &[[50.0, 0.0], [50.0, 100.0]]),
        (6.0, &[[0.0, 50.0], [100.0, 50.0]]),
    ]);
    let (vertical, horizontal) = (ids[0], ids[1]);
    let blocks = blocks_of(rect(0.0, 0.0, 100.0, 100.0), &graph, None, Vec::new(), 60.0);
    assert_eq!(blocks.len(), 4);
    let top_left = the_block_within(&blocks, units(0.0, 0.0, 50.0, 50.0));
    assert_eq!(top_left.sides.len(), top_left.polygon.outer.len());
    let edge = units(47.0, 47.0, 47.0, 47.0)[0];
    let ring = &top_left.polygon.outer;
    for (k, a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        let want = if a.x == edge && b.x == edge {
            Some(vertical)
        } else if a.y == edge && b.y == edge {
            Some(horizontal)
        } else {
            None
        };
        assert_eq!(top_left.sides[k], want, "side {k}: {a:?} to {b:?}");
    }
    assert_eq!(top_left.sides.iter().flatten().count(), 2);
}

#[test]
fn each_side_is_inset_by_its_own_width() {
    // A main street of 8 m along x = 50 and a lane of 4 m along y = 50.
    let (graph, _) = streets(&[
        (8.0, &[[50.0, 0.0], [50.0, 100.0]]),
        (4.0, &[[0.0, 50.0], [100.0, 50.0]]),
    ]);
    let blocks = blocks_of(rect(0.0, 0.0, 100.0, 100.0), &graph, None, Vec::new(), 60.0);
    let top_left = the_block_within(&blocks, units(0.0, 0.0, 50.0, 50.0));
    assert_eq!(bounds(&top_left.polygon), units(0.0, 0.0, 46.0, 48.0));
    assert_eq!(top_left.polygon.outer.len(), 4);
}

#[test]
fn the_centre_square_is_cut_from_the_blocks() {
    let (graph, _) = streets(&[
        (6.0, &[[50.0, 0.0], [50.0, 100.0]]),
        (6.0, &[[0.0, 50.0], [100.0, 50.0]]),
    ]);
    let square = rect(40.0, 40.0, 60.0, 60.0);
    let blocks = blocks_of(
        rect(0.0, 0.0, 100.0, 100.0),
        &graph,
        None,
        vec![square.clone()],
        60.0,
    );
    assert_eq!(blocks.len(), 4);
    let polygons: Vec<Polygon> = blocks.iter().map(|b| b.polygon.clone()).collect();
    assert_eq!(
        overlay::intersection(&polygons, &[square]),
        Vec::<Polygon>::new()
    );
    // The corner next to the square is cut away: 47 x 47 m less 7 x 7 m.
    let top_left = the_block_within(&blocks, units(0.0, 0.0, 50.0, 50.0));
    assert_eq!(
        twice_area_of(&top_left.polygon),
        2 * 256 * (47 * 47 - 7 * 7)
    );
}

#[test]
fn a_side_on_the_wall_is_inset_by_half_its_thickness() {
    let wall = Wall {
        ring: rect(20.0, 20.0, 80.0, 80.0).outer,
        band: rect(0.0, 0.0, 1.0, 1.0),
        thickness_m: 4.0,
        height_m: 8.0,
        gates: Vec::new(),
        towers: Vec::new(),
    };
    let blocks = blocks_of(
        rect(0.0, 0.0, 100.0, 100.0),
        &StreetGraph::new(),
        Some(&wall),
        Vec::new(),
        60.0,
    );
    let inside = the_block_within(&blocks, units(20.0, 20.0, 80.0, 80.0));
    assert_eq!(bounds(&inside.polygon), units(22.0, 22.0, 78.0, 78.0));
    // A wall is no street: no frontage, so open ground.
    assert!(inside.open && inside.sides.iter().all(Option::is_none));
}

/// A planned town: three roads meet at the centre.
fn planned() -> World {
    let town = Town::flat(100, 4.0, 180.0)
        .entry([0.0, 190.0], "road", "road-w")
        .entry([400.0, 214.0], "road", "road-e")
        .entry([206.0, 0.0], "track", "road-n");
    let mut world = town.world();
    run(&SitePlan, &mut world, "").unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    world
}

#[test]
fn the_stage_writes_ordered_blocks_around_the_square_and_is_repeatable() {
    let mut first = planned();
    run(&BlocksStage, &mut first, "").unwrap();
    let blocks = &first.value::<BlocksValue>("blocks").unwrap().blocks;
    assert!(blocks.iter().filter(|b| !b.open).count() >= 2, "{blocks:?}");
    let outers: Vec<_> = blocks.iter().map(|b| b.polygon.outer.clone()).collect();
    assert!(outers.windows(2).all(|w| w[0] <= w[1]));
    for b in blocks {
        assert_eq!(b.sides.len(), b.polygon.outer.len());
        assert!(twice_area(&b.polygon.outer) > 0);
    }
    let centre = first.value::<Centre>("centre").unwrap();
    let polygons: Vec<Polygon> = blocks.iter().map(|b| b.polygon.clone()).collect();
    assert_eq!(
        overlay::intersection(&polygons, std::slice::from_ref(&centre.square)),
        Vec::<Polygon>::new()
    );

    let mut second = planned();
    run(&BlocksStage, &mut second, "").unwrap();
    assert_eq!(
        second.value::<BlocksValue>("blocks").unwrap(),
        first.value::<BlocksValue>("blocks").unwrap()
    );
}

#[test]
fn an_unknown_zone_fails_naming_it() {
    let mut world = planned();
    let err = run(&BlocksStage, &mut world, "zones = [\"nowhere\"]").unwrap_err();
    assert!(err.to_string().contains("nowhere"), "{err}");
}

/// Asserts that `polygons` hold no area.
fn assert_nothing(polygons: &[Polygon]) {
    assert_eq!(polygons, &[] as &[Polygon]);
}

/// The bands of `graph` as the stage strokes them.
fn bands_of(graph: &StreetGraph) -> Vec<Polygon> {
    super::bands::bands(graph, None).unwrap()
}

fn polygons_of(blocks: &[Block]) -> Vec<Polygon> {
    blocks.iter().map(|b| b.polygon.clone()).collect()
}

#[test]
fn a_thirty_degree_corner_between_unequal_streets_leaves_no_street_in_a_block() {
    // 8 m along y = 50 and 4 m leaving its end at 30 degrees.
    let (graph, _) = streets(&[
        (8.0, &[[0.0, 50.0], [100.0, 50.0]]),
        (4.0, &[[100.0, 50.0], [13.4, 100.0]]),
    ]);
    let zone = rect(0.0, 0.0, 100.0, 100.0);
    let blocks = blocks_of(zone.clone(), &graph, None, Vec::new(), 1.0);
    assert!(blocks.iter().any(|b| !b.open), "{blocks:?}");
    assert_nothing(&overlay::intersection(
        &polygons_of(&blocks),
        &bands_of(&graph),
    ));
    assert_nothing(&overlay::difference(&polygons_of(&blocks), &[zone]));
}

#[test]
fn a_dead_end_lane_is_cut_out_of_its_block_and_is_frontage() {
    // A street at x = 50 and a lane of 4 m from it that stops at x = 20 inside the left face.
    let (graph, ids) = streets(&[
        (6.0, &[[50.0, 0.0], [50.0, 100.0]]),
        (4.0, &[[50.0, 25.0], [20.0, 25.0]]),
    ]);
    let blocks = blocks_of(rect(0.0, 0.0, 100.0, 100.0), &graph, None, Vec::new(), 60.0);
    assert_nothing(&overlay::intersection(
        &polygons_of(&blocks),
        &bands_of(&graph),
    ));
    let left = the_block_within(&blocks, units(0.0, 0.0, 50.0, 100.0));
    // 47 x 100 m less the slot of the lane: x from 18 (square cap) to 47, 4 m wide.
    assert_eq!(twice_area_of(&left.polygon), 2 * 256 * (47 * 100 - 29 * 4));
    assert!(left.sides.contains(&Some(ids[1])), "{:?}", left.sides);
    assert!(left.sides.contains(&Some(ids[0])));
}

#[test]
fn a_street_meeting_the_wall_is_cut_out_of_both() {
    let wall = Wall {
        ring: rect(20.0, 20.0, 80.0, 80.0).outer,
        band: rect(0.0, 0.0, 1.0, 1.0),
        thickness_m: 4.0,
        height_m: 8.0,
        gates: Vec::new(),
        towers: Vec::new(),
    };
    let (graph, ids) = streets(&[(6.0, &[[0.0, 50.0], [100.0, 50.0]])]);
    let blocks = blocks_of(
        rect(0.0, 0.0, 100.0, 100.0),
        &graph,
        Some(&wall),
        Vec::new(),
        60.0,
    );
    let north = the_block_within(&blocks, units(20.0, 20.0, 80.0, 50.0));
    assert_eq!(bounds(&north.polygon), units(22.0, 22.0, 78.0, 47.0));
    assert!(!north.open);
    assert_eq!(north.sides.iter().flatten().count(), 1);
    assert!(north.sides.contains(&Some(ids[0])));
    let wall_band = overlay::stroke(&wall.ring, 64, true).unwrap();
    assert_nothing(&overlay::intersection(&polygons_of(&blocks), &wall_band));
    assert_nothing(&overlay::intersection(
        &polygons_of(&blocks),
        &bands_of(&graph),
    ));
}

#[test]
fn a_hole_with_a_street_of_another_width_is_inset_by_that_street() {
    // 12 m street along the top and an 8 m loop inside the face below it.
    let (graph, ids) = streets(&[(12.0, &[[0.0, 10.0], [200.0, 10.0]]), (8.0, &LOOP)]);
    let blocks = blocks_of(rect(0.0, 0.0, 200.0, 200.0), &graph, None, Vec::new(), 60.0);
    let ring = blocks
        .iter()
        .find(|b| b.polygon.holes.len() == 1)
        .expect("a block with the loop as its hole");
    assert_eq!(bounds(&ring.polygon), units(0.0, 16.0, 200.0, 200.0));
    let hole = Polygon {
        outer: ring.polygon.holes[0].iter().rev().copied().collect(),
        holes: Vec::new(),
    };
    assert_eq!(bounds(&hole), units(46.0, 46.0, 154.0, 154.0));
    assert_eq!(ring.sides.iter().flatten().count(), 1);
    assert!(ring.sides.contains(&Some(ids[0])));
    assert_nothing(&overlay::intersection(
        &polygons_of(&blocks),
        &bands_of(&graph),
    ));
}

#[test]
fn no_block_meets_a_street_band_for_random_street_sets() {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |n: u32| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from((state >> 33) % u64::from(n)).unwrap()
    };
    for case in 0..30 {
        let mut lines: Vec<(f64, Vec<[f64; 2]>)> = Vec::new();
        for _ in 0..(3 + next(4)) {
            let width = [4.0, 6.0, 8.0][usize::try_from(next(3)).unwrap()];
            let points = (0..(2 + next(3)))
                .map(|_| [f64::from(next(101)), f64::from(next(101))])
                .collect();
            lines.push((width, points));
        }
        let refs: Vec<(f64, &[[f64; 2]])> = lines.iter().map(|(w, p)| (*w, p.as_slice())).collect();
        let (graph, _) = streets(&refs);
        let zone = rect(0.0, 0.0, 100.0, 100.0);
        let blocks = blocks_of(zone.clone(), &graph, None, Vec::new(), 1.0);
        // Snap rounding of the overlay leaves slivers of a unit; a band is entered by more only
        // when a block covers a street.
        let bands = overlay::offset(&bands_of(&graph), -2).unwrap();
        assert_nothing(&overlay::intersection(&polygons_of(&blocks), &bands));
        assert_nothing(&overlay::difference(&polygons_of(&blocks), &[zone]));
        assert!(
            blocks
                .iter()
                .all(|b| b.sides.len() == b.polygon.outer.len()),
            "case {case}"
        );
    }
}

#[test]
fn a_closed_loop_street_is_mitred_at_its_seam() {
    // A triangle ring street of 8 m whose start corner is oblique (about 66 degrees).
    let ring = [[50.0, 50.0], [150.0, 80.0], [60.0, 130.0], [50.0, 50.0]];
    let (graph, _) = streets(&[(8.0, &ring)]);
    let blocks = blocks_of(rect(0.0, 0.0, 200.0, 200.0), &graph, None, Vec::new(), 1.0);
    let closed: Vec<Point> = ring[..3].iter().map(|q| p(q[0], q[1])).collect();
    let band = overlay::stroke(&closed, 128, true).unwrap();
    let inside = overlay::offset(&band, -2).unwrap();
    assert_nothing(&overlay::intersection(&polygons_of(&blocks), &inside));
    // The band the stage cuts is the closed stroke: nothing of it is left to the blocks.
    assert_nothing(&overlay::intersection(&polygons_of(&blocks), &band));
    assert!(
        blocks
            .iter()
            .any(|b| !b.open && !b.polygon.holes.is_empty())
    );
}

#[test]
fn only_a_simple_loop_is_closed() {
    let (a, b, c) = (p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0));
    assert!(super::bands::is_loop(&[a, b, c, a]));
    assert!(!super::bands::is_loop(&[a, b, c, b, a]));
    assert!(!super::bands::is_loop(&[a, b, a]));
    assert!(!super::bands::is_loop(&[a, b, a, b, a]));
    assert!(!super::bands::is_loop(&[a, b, c]));
    assert!(!super::bands::is_loop(&[]));
}

#[test]
fn a_spur_that_doubles_back_keeps_both_tip_caps() {
    // 8 m street A-B-C-B-A: its tips A (20, 50) and C (50, 80) keep their square caps.
    let spur = [
        [20.0, 50.0],
        [50.0, 50.0],
        [50.0, 80.0],
        [50.0, 50.0],
        [20.0, 50.0],
    ];
    let (graph, _) = streets(&[(8.0, &spur)]);
    let blocks = blocks_of(rect(0.0, 0.0, 100.0, 100.0), &graph, None, Vec::new(), 1.0);
    let caps = [rect(16.0, 46.0, 20.0, 54.0), rect(46.0, 80.0, 54.0, 84.0)];
    assert_nothing(&overlay::intersection(&polygons_of(&blocks), &caps));
}
