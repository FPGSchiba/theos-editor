//! Tests of `parcels` on hand-made blocks and on a planned town (the stage). Everything here is
//! synthetic.

use std::collections::BTreeMap;

use super::block::Common;
use super::core::{self, Limits};
use super::cuts::positions;
use super::fronts::{Fronts, edges, lies_on, twice_area_of};
use super::strips::{corner_cut, strips, too_sharp};
use super::{Input, Parcels as ParcelsStage, StyleParams, build};
use crate::kernels::geometry::lattice::{Point, Polygon, dist_m, twice_area};
use crate::kernels::geometry::overlay;
use crate::kernels::num;
use crate::rng::StageRng;
use crate::stages::settlement::blocks::Blocks as BlocksStage;
use crate::stages::settlement::blocks::facing::{Facing, width_units};
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph};
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::organic::OrganicStreets;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, run};
use crate::stages::settlement::values::{
    Block, Blocks, Centre, NO_BLOCK, Parcel, ParcelUse, Parcels as ParcelsValue,
};
use crate::world::World;

fn p(x: f64, y: f64) -> Point {
    lattice(x, y)
}

fn ring(points: &[[f64; 2]]) -> Polygon {
    Polygon {
        outer: points.iter().map(|q| p(q[0], q[1])).collect(),
        holes: Vec::new(),
    }
}

/// A rectangle from `(x0, y0)` to `(x1, y1)` m, its ring starting at the north-west corner.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon {
    ring(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

/// A graph of straight streets `(width_m, from, to)`; returns it with the line ids.
fn streets(lines: &[(f64, [f64; 2], [f64; 2])]) -> (StreetGraph, Vec<u32>) {
    let mut graph = StreetGraph::new();
    let lines: Vec<Line> = lines
        .iter()
        .map(|(width_m, a, b)| Line {
            points: vec![p(a[0], a[1]), p(b[0], b[1])],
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

fn block(polygon: Polygon, sides: Vec<Option<u32>>) -> Block {
    assert!(twice_area(&polygon.outer) > 0);
    Block {
        polygon,
        sides,
        open: false,
    }
}

const COMMON: Common = Common {
    irregularity: 0.15,
    min_area_m2: 30.0,
};

fn parcels_of(
    blocks: &[Block],
    graph: &StreetGraph,
    style: &StyleParams,
    seed: u64,
) -> Vec<Parcel> {
    parcels_with(blocks, graph, style, COMMON, seed)
}

fn parcels_with(
    blocks: &[Block],
    graph: &StreetGraph,
    style: &StyleParams,
    common: Common,
    seed: u64,
) -> Vec<Parcel> {
    build(&Input {
        blocks,
        graph,
        styles: vec![style; blocks.len()],
        common,
        seeds: (0..blocks.len())
            .map(|k| seed.wrapping_add(k as u64))
            .collect(),
    })
    .unwrap()
}

fn fronts_of(block: &Block, graph: &StreetGraph) -> Fronts {
    let widths: BTreeMap<u32, i32> = graph
        .edges
        .iter()
        .map(|e| (e.id, width_units(e.width_m).unwrap()))
        .collect();
    Fronts::of(block, &Facing::new(graph).unwrap(), &widths)
}

fn houses(parcels: &[Parcel]) -> Vec<&Parcel> {
    parcels
        .iter()
        .filter(|q| q.use_ == ParcelUse::House)
        .collect()
}

/// The x extent, m, of the points of `polygon` within two units of the line y = `y_m`.
fn front_on_row(polygon: &Polygon, y_m: f64) -> Option<f64> {
    let y = p(0.0, y_m).y;
    let xs: Vec<i32> = polygon
        .outer
        .iter()
        .filter(|q| (q.y - y).abs() <= 2)
        .map(|q| q.x)
        .collect();
    let (lo, hi) = (xs.iter().min()?, xs.iter().max()?);
    Some(f64::from(hi - lo) / 16.0)
}

/// A street along the top of a block from (0, 54) to (100, 114) m; the other sides face nothing.
fn top_street_block(width_m: f64) -> (Block, StreetGraph, u32) {
    let (graph, ids) = streets(&[(8.0, [-20.0, 50.0], [width_m + 20.0, 50.0])]);
    let b = block(
        rect(0.0, 54.0, width_m, 114.0),
        vec![Some(ids[0]), None, None, None],
    );
    (b, graph, ids[0])
}

#[test]
fn frontages_stay_within_the_range() {
    let (b, graph, id) = top_street_block(100.0);
    let organic = StyleParams::organic();
    for seed in 0..20 {
        let parcels = parcels_of(std::slice::from_ref(&b), &graph, &organic, seed);
        let fronting = houses(&parcels);
        assert!(fronting.len() >= 11, "seed {seed}: {}", fronting.len());
        let mut total = 0.0;
        for house in fronting {
            assert_eq!(house.street, Some(id));
            let front = front_on_row(&house.polygon, 54.0).unwrap();
            assert!(
                (5.0 - 0.125..=9.0 + 0.125).contains(&front),
                "seed {seed}: frontage {front} m"
            );
            total += front;
        }
        assert!((total - 100.0).abs() < 0.5, "seed {seed}: {total}");
    }
}

#[test]
fn frontage_wider_than_the_strip_gives_one_parcel() {
    let (b, graph, id) = top_street_block(30.0);
    let wide = StyleParams {
        frontage_m: [50.0, 60.0],
        depth_m: [20.0, 20.0],
    };
    let parcels = parcels_of(std::slice::from_ref(&b), &graph, &wide, 7);
    let fronting = houses(&parcels);
    assert_eq!(fronting.len(), 1, "{parcels:?}");
    assert_eq!(fronting[0].street, Some(id));
    assert_eq!(front_on_row(&fronting[0].polygon, 54.0), Some(30.0));
}

#[test]
fn a_straight_corner_gets_no_cut() {
    // Point 1 bends the top side by 1/16 m over 100 m (0.036 degrees): straight.
    let polygon = ring(&[
        [0.0, 0.0],
        [100.0, 0.0],
        [200.0, 0.0625],
        [200.0, 60.0],
        [0.0, 60.0],
    ]);
    let (graph, ids) = streets(&[(8.0, [-10.0, -4.0], [210.0, -4.0])]);
    let b = block(polygon.clone(), vec![Some(ids[0]); 5]);
    let fronts = fronts_of(&b, &graph);
    let sides = &fronts.rings[0];
    assert_eq!(corner_cut(&polygon.outer, sides, 1, 400, &fronts), None);
    assert!(corner_cut(&polygon.outer, sides, 0, 400, &fronts).is_some());
    // One strip runs along both top sides; with the other three sides, four strips.
    let split = strips(&polygon, &fronts, 400).unwrap();
    assert_eq!(split.strips.len(), 4, "{:?}", split.strips);
    // A clear bend of 10 m over 100 m is cut.
    let bent = ring(&[
        [0.0, 0.0],
        [100.0, 0.0],
        [200.0, 10.0],
        [200.0, 60.0],
        [0.0, 60.0],
    ]);
    let b = block(bent.clone(), vec![Some(ids[0]); 5]);
    let fronts = fronts_of(&b, &graph);
    assert!(corner_cut(&bent.outer, &fronts.rings[0], 1, 400, &fronts).is_some());
    assert_eq!(strips(&bent, &fronts, 400).unwrap().strips.len(), 5);
}

#[test]
fn a_corner_sharper_than_29_degrees_gets_no_cut() {
    let corner = p(0.0, 0.0);
    let at = |deg: f64| {
        let r = deg.to_radians();
        p(100.0 * libm::cos(r), 100.0 * libm::sin(r))
    };
    // `next` east, `prev` at the angle: the ring prev-corner-next turns left (convex).
    assert!(too_sharp(at(20.0), corner, p(100.0, 0.0)));
    assert!(too_sharp(at(28.5), corner, p(100.0, 0.0)));
    assert!(!too_sharp(at(29.5), corner, p(100.0, 0.0)));
    assert!(!too_sharp(at(90.0), corner, p(100.0, 0.0)));
    assert!(!too_sharp(at(150.0), corner, p(100.0, 0.0)));
    // A 20 degree wedge between two streets gets no cut there.
    let (graph, ids) = streets(&[(8.0, [-10.0, -4.0], [110.0, -4.0])]);
    let wedge = Polygon {
        outer: vec![corner, p(100.0, 0.0), at(20.0)],
        holes: Vec::new(),
    };
    let wedge = if twice_area(&wedge.outer) > 0 {
        wedge
    } else {
        Polygon {
            outer: vec![corner, at(20.0), p(100.0, 0.0)],
            holes: Vec::new(),
        }
    };
    let b = block(wedge.clone(), vec![Some(ids[0]); 3]);
    let fronts = fronts_of(&b, &graph);
    assert_eq!(
        corner_cut(&wedge.outer, &fronts.rings[0], 0, 160, &fronts),
        None
    );
}

#[test]
fn the_wider_street_keeps_the_corner() {
    // Top street 12 m wide, left street 6 m wide.
    let (graph, ids) = streets(&[
        (12.0, [-20.0, 48.0], [120.0, 48.0]),
        (6.0, [-3.0, 30.0], [-3.0, 130.0]),
    ]);
    let (top, left) = (ids[0], ids[1]);
    let b = block(
        rect(0.0, 54.0, 100.0, 114.0),
        vec![Some(top), None, None, Some(left)],
    );
    let fronts = fronts_of(&b, &graph);
    let split = strips(&b.polygon, &fronts, 320).unwrap();
    let corner = p(0.0, 54.0);
    let owner: Vec<_> = split
        .strips
        .iter()
        .filter(|s| s.polygon.outer.contains(&corner))
        .collect();
    assert_eq!(owner.len(), 1, "{:?}", split.strips);
    assert_eq!(owner[0].street, top);
    // The left street's strip starts below the top strip, a plot depth (20 m) down.
    let left_strip = split.strips.iter().find(|s| s.street == left).unwrap();
    let top_y = left_strip.polygon.outer.iter().map(|q| q.y).min().unwrap();
    assert!((top_y - p(0.0, 74.0).y).abs() <= 2, "{left_strip:?}");
}

#[test]
fn a_reflex_corner_where_the_street_changes_is_cut() {
    // An L-shaped block: street A on top, street B on the inner top side, street C on the inner
    // west side; B and C meet at the reflex corner (60, 40) m.
    let (graph, ids) = streets(&[
        (8.0, [-10.0, -4.0], [110.0, -4.0]),
        (8.0, [56.0, 44.0], [110.0, 44.0]),
        (8.0, [56.0, 44.0], [56.0, 110.0]),
    ]);
    let (a, b_, c) = (ids[0], ids[1], ids[2]);
    let polygon = ring(&[
        [0.0, 0.0],
        [100.0, 0.0],
        [100.0, 40.0],
        [60.0, 40.0],
        [60.0, 100.0],
        [0.0, 100.0],
    ]);
    let b = block(
        polygon.clone(),
        vec![Some(a), None, Some(b_), Some(c), None, None],
    );
    let fronts = fronts_of(&b, &graph);
    assert!(corner_cut(&polygon.outer, &fronts.rings[0], 3, 240, &fronts).is_some());
    let split = strips(&polygon, &fronts, 240).unwrap();
    let mut faced = Vec::new();
    for strip in &split.strips {
        assert_eq!(
            fronts.streets(&strip.polygon),
            vec![strip.street],
            "{strip:?}"
        );
        faced.push(strip.street);
    }
    faced.sort_unstable();
    assert_eq!(faced, vec![a, b_, c]);
}

#[test]
fn a_street_round_a_hole_gets_house_plots() {
    // A loop street 8 m wide round (44, 44)-(56, 56) m leaves the hole (40, 40)-(60, 60) m.
    let (graph, ids) = streets(&[
        (8.0, [44.0, 44.0], [56.0, 44.0]),
        (8.0, [56.0, 44.0], [56.0, 56.0]),
        (8.0, [56.0, 56.0], [44.0, 56.0]),
        (8.0, [44.0, 56.0], [44.0, 44.0]),
    ]);
    let mut polygon = rect(0.0, 0.0, 100.0, 100.0);
    polygon
        .holes
        .push(ring(&[[40.0, 40.0], [40.0, 60.0], [60.0, 60.0], [60.0, 40.0]]).outer);
    let b = block(polygon, vec![None; 4]);
    let parcels = parcels_of(std::slice::from_ref(&b), &graph, &StyleParams::planned(), 5);
    let fronting = houses(&parcels);
    assert!(fronting.len() >= 4, "{parcels:?}");
    assert!(
        fronting
            .iter()
            .all(|h| h.street.is_some_and(|s| ids.contains(&s)))
    );
}

#[test]
fn every_house_parcel_faces_a_street() {
    let mut world = planned();
    run(&BlocksStage, &mut world, "").unwrap();
    run(&ParcelsStage, &mut world, "").unwrap();
    let graph = world.value::<StreetGraph>("street_graph").unwrap().clone();
    let parcels = &world.value::<ParcelsValue>("parcels").unwrap().parcels;
    let fronting = houses(parcels);
    assert!(fronting.len() >= 10, "{}", fronting.len());
    for house in fronting {
        let id = house.street.expect("a house faces a street");
        // Grown by two units, the plot meets the band of its street.
        let band: Vec<Polygon> = graph
            .edges
            .iter()
            .filter(|e| e.id == id)
            .flat_map(|e| overlay::stroke(&e.line, width_units(e.width_m).unwrap(), false).unwrap())
            .collect();
        let grown = overlay::offset(std::slice::from_ref(&house.polygon), 2).unwrap();
        assert!(
            !overlay::intersection(&grown, &band).is_empty(),
            "house {house:?} does not reach street {id}"
        );
    }
    for q in parcels.iter().filter(|q| q.use_ != ParcelUse::House) {
        assert_eq!(q.street, None, "{q:?}");
    }
}

#[test]
fn the_square_is_the_plaza_parcel() {
    let mut world = planned();
    run(&BlocksStage, &mut world, "").unwrap();
    run(&ParcelsStage, &mut world, "").unwrap();
    let square = world.value::<Centre>("centre").unwrap().square.clone();
    let parcels = &world.value::<ParcelsValue>("parcels").unwrap().parcels;
    let plazas: Vec<_> = parcels
        .iter()
        .filter(|q| q.use_ == ParcelUse::Plaza)
        .collect();
    assert_eq!(plazas.len(), 1);
    assert_eq!(plazas[0].polygon, square);
    assert_eq!((plazas[0].street, plazas[0].block), (None, NO_BLOCK));
    // No other parcel reaches into the square.
    let others: Vec<Polygon> = parcels
        .iter()
        .filter(|q| q.use_ != ParcelUse::Plaza)
        .map(|q| q.polygon.clone())
        .collect();
    assert_eq!(
        overlay::intersection(&others, std::slice::from_ref(&square)),
        Vec::<Polygon>::new()
    );
}

#[test]
fn a_change_in_one_block_leaves_the_others() {
    let (graph, ids) = streets(&[(8.0, [-20.0, 50.0], [400.0, 50.0])]);
    let sides = vec![Some(ids[0]), None, None, None];
    let first = block(rect(0.0, 54.0, 100.0, 114.0), sides.clone());
    let changed = block(rect(0.0, 54.0, 83.0, 120.0), sides.clone());
    let other = block(rect(200.0, 54.0, 300.0, 114.0), sides);
    let organic = StyleParams::organic();
    let before = parcels_of(&[first, other.clone()], &graph, &organic, 3);
    let after = parcels_of(&[changed, other], &graph, &organic, 3);
    let of = |all: &[Parcel], k: u32| -> Vec<Parcel> {
        all.iter().filter(|q| q.block == k).cloned().collect()
    };
    assert_ne!(of(&before, 0), of(&after, 0));
    assert_ne!(of(&before, 1), Vec::<Parcel>::new());
    assert_eq!(of(&before, 1), of(&after, 1));
}

#[test]
fn a_cut_that_would_take_access_is_turned() {
    // A 40 m x 10 m piece whose only street runs along its short west side: a cut across the
    // long side would leave the east half without access, so it is cut along the long side.
    let (graph, ids) = streets(&[(8.0, [-4.0, -10.0], [-4.0, 20.0])]);
    let b = block(
        rect(0.0, 0.0, 40.0, 10.0),
        vec![None, None, None, Some(ids[0])],
    );
    let fronts = fronts_of(&b, &graph);
    let limits = Limits {
        max_area2: 2 * 250 * 256,
        min_area2: 2 * 30 * 256,
        irregularity: 0.0,
    };
    let pieces = core::split(
        vec![b.polygon.clone()],
        &fronts,
        limits,
        &mut StageRng::for_key(1, "test"),
    );
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    for piece in &pieces {
        assert!(fronts.has_access(piece), "{piece:?}");
        assert_eq!(fronts.street(piece), Some(ids[0]));
    }
}

#[test]
fn positions_stay_in_range_and_leave_a_plot_in_range() {
    let mut rng = StageRng::for_key(9, "test");
    for length in [3.0, 9.0, 9.5, 14.0, 17.0, 18.5, 40.0, 100.0, 333.3] {
        for _ in 0..20 {
            let cuts = positions(length, [5.0, 9.0], &mut rng);
            let mut bounds = vec![0.0];
            bounds.extend(&cuts);
            bounds.push(length);
            let plots: Vec<f64> = bounds.windows(2).map(|w| w[1] - w[0]).collect();
            if length < 10.0 {
                // Up to 9 m one plot; 9-10 m no count fits, so floor(length / 5) = 1 plot.
                assert_eq!(plots, vec![length]);
            } else {
                assert!(
                    plots.iter().all(|f| (5.0 - 1e-9..=9.0 + 1e-9).contains(f)),
                    "{length}: {plots:?}"
                );
            }
        }
    }
}

#[test]
fn a_length_no_count_fits_gives_equal_plots_over_the_widest() {
    let mut rng = StageRng::for_key(9, "test");
    for length in [9.2, 9.5, 9.9] {
        assert_eq!(positions(length, [5.0, 9.0], &mut rng), Vec::<f64>::new());
    }
    assert_eq!(positions(19.0, [10.0, 18.0], &mut rng), Vec::<f64>::new());
    // 13 m in plots of 5-6 m: two plots are too short, three too long: two of 6.5 m.
    assert_eq!(positions(13.0, [5.0, 6.0], &mut rng), vec![6.5]);
}

#[test]
fn the_stage_is_repeatable_and_ordered_by_block() {
    let mut first = planned();
    run(&BlocksStage, &mut first, "").unwrap();
    run(&ParcelsStage, &mut first, "").unwrap();
    let mut second = planned();
    run(&BlocksStage, &mut second, "").unwrap();
    run(&ParcelsStage, &mut second, "").unwrap();
    let parcels = &first.value::<ParcelsValue>("parcels").unwrap().parcels;
    assert_eq!(
        parcels,
        &second.value::<ParcelsValue>("parcels").unwrap().parcels
    );
    assert!(parcels.windows(2).all(|w| w[0].block <= w[1].block));
    assert!(parcels.iter().all(|q| edges(&q.polygon).count() >= 3));
}

#[test]
fn an_unknown_planned_zone_fails_naming_it() {
    let mut world = planned();
    run(&BlocksStage, &mut world, "").unwrap();
    let err = run(&ParcelsStage, &mut world, "planned_zones = [\"nowhere\"]").unwrap_err();
    assert!(err.to_string().contains("nowhere"), "{err}");
}

/// Twice the area of `polygons`, holes taken out.
fn area2(polygons: &[Polygon]) -> i128 {
    polygons.iter().map(twice_area_of).sum()
}

/// Whether `polygon` is no wider than one lattice unit: twice its area is at most twice its
/// longest edge, `(2A)^2 <= 4 L^2`, exact.
fn is_sliver(polygon: &Polygon) -> bool {
    let longest2 = edges(polygon)
        .map(|(p, q)| {
            let (dx, dy) = (i128::from(q.x - p.x), i128::from(q.y - p.y));
            dx * dx + dy * dy
        })
        .max()
        .unwrap_or(0);
    let twice = twice_area_of(polygon);
    twice * twice <= 4 * longest2
}

/// No two of `parcels` overlap (intersection area exactly 0), and each lies in its block but
/// for slivers no wider than one unit: the overlay snaps every point it outputs within one unit,
/// and drops a block vertex that lies that close to a parcel edge.
fn assert_exact_partition(parcels: &[Parcel], blocks: &[Block]) {
    for (i, a) in parcels.iter().enumerate() {
        for b in &parcels[i + 1..] {
            let both = overlay::intersection(
                std::slice::from_ref(&a.polygon),
                std::slice::from_ref(&b.polygon),
            );
            assert_eq!(area2(&both), 0, "{a:?} and {b:?} overlap: {both:?}");
        }
        if a.block != NO_BLOCK {
            let block = &blocks[a.block as usize].polygon;
            let out = overlay::difference(
                std::slice::from_ref(&a.polygon),
                std::slice::from_ref(block),
            );
            for part in &out {
                assert!(is_sliver(part), "{a:?} leaves its block: {part:?}");
            }
        }
    }
}

/// The parcels and blocks of `world` after `blocks` and `parcels`.
fn parcels_and_blocks(mut world: World) -> (Vec<Parcel>, Vec<Block>) {
    run(&BlocksStage, &mut world, "").unwrap();
    run(&ParcelsStage, &mut world, "").unwrap();
    (
        world
            .value::<ParcelsValue>("parcels")
            .unwrap()
            .parcels
            .clone(),
        world.value::<Blocks>("blocks").unwrap().blocks.clone(),
    )
}

#[test]
fn no_two_parcels_overlap_and_each_lies_in_its_block() {
    for world in [planned(), organic()] {
        let (parcels, blocks) = parcels_and_blocks(world);
        assert!(houses(&parcels).len() >= 10, "{}", parcels.len());
        assert_exact_partition(&parcels, &blocks);
    }
}

#[test]
fn random_blocks_give_exact_parcels() {
    let mut rng = StageRng::for_key(11, "test");
    let (graph, ids) = streets(&[
        (8.0, [-500.0, -4.0], [500.0, -4.0]),
        (12.0, [-500.0, -8.0], [500.0, -8.0]),
        (5.0, [-500.0, -12.0], [500.0, -12.0]),
    ]);
    for case in 0..30 {
        // A random simple polygon: points round a centre at random radii, in angle order.
        let n = 4 + usize::try_from(rng.below(6)).unwrap();
        let (cx, cy) = (rng.range(80.0, 120.0), rng.range(80.0, 120.0));
        let mut points = Vec::new();
        for k in 0..n {
            let angle =
                std::f64::consts::TAU * (num::to_f64(k) + rng.range(0.0, 0.6)) / num::to_f64(n);
            let r = rng.range(35.0, 80.0);
            points.push([cx + r * libm::cos(angle), cy + r * libm::sin(angle)]);
        }
        let mut polygon = ring(&points);
        if twice_area(&polygon.outer) < 0 {
            polygon.outer.reverse();
        }
        let sides: Vec<Option<u32>> = (0..n)
            .map(|_| match rng.below(4) {
                0 => None,
                k => Some(ids[usize::try_from(k).unwrap() - 1]),
            })
            .collect();
        let blocks = vec![block(polygon, sides)];
        for style in [StyleParams::organic(), StyleParams::planned()] {
            let parcels = parcels_of(&blocks, &graph, &style, case);
            assert_exact_partition(&parcels, &blocks);
        }
    }
}

#[test]
fn an_l_block_wrapped_by_one_street_keeps_frontages_in_range() {
    // Legs 100 m thick: thicker than two strips of the deepest plots (2 x 45 m).
    let polygon = ring(&[
        [0.0, 0.0],
        [200.0, 0.0],
        [200.0, 100.0],
        [100.0, 100.0],
        [100.0, 200.0],
        [0.0, 200.0],
    ]);
    let (graph, ids) = streets(&[(8.0, [-10.0, -4.0], [210.0, -4.0])]);
    let b = block(polygon.clone(), vec![Some(ids[0]); 6]);
    let sides: Vec<(Point, Point)> = edges(&polygon).collect();
    // A small minimum area keeps the corner triangles (12.5 m2 and more) as plots.
    let common = Common {
        irregularity: 0.15,
        min_area_m2: 10.0,
    };
    for seed in 0..10 {
        let parcels = parcels_with(
            std::slice::from_ref(&b),
            &graph,
            &StyleParams::organic(),
            common,
            seed,
        );
        let fronting = houses(&parcels);
        for house in &fronting {
            let front: f64 = edges(&house.polygon)
                .filter(|&(p, q)| sides.iter().any(|&(a, c)| lies_on(p, q, a, c)))
                .map(|(p, q)| dist_m(p, q))
                .sum();
            assert!(
                (5.0 - 0.125..=9.0 + 0.125).contains(&front),
                "seed {seed}: frontage {front} m of {house:?}"
            );
        }
        assert!(fronting.len() >= 70, "seed {seed}: {}", fronting.len());
    }
}

/// An organic town: one road, organic streets.
fn organic() -> World {
    let town = Town::flat(100, 4.0, 180.0).entry([0.0, 190.0], "road", "road-w");
    let mut world = town.world();
    run(&SitePlan, &mut world, "").unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    run(&OrganicStreets, &mut world, "").unwrap();
    world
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
