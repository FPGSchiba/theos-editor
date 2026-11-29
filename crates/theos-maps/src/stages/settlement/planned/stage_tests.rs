//! Tests of `planned_streets` on synthetic windows of 4 m cells (`test_support::Town`), planned
//! by `site_plan` and given main streets first, and of its parts on synthetic fields.
//! Everything here is synthetic.

use std::cmp::Ordering;

use super::PlannedStreets;
use super::basis::Basis;
use super::field::{FieldError, TensorField};
use super::ground::Ground;
use super::params::PlannedStreetsParams;
use super::planner::{Planner, STAGE};
use super::reach::cmp_dist;
use super::seeds::{SeedQueue, Tier};
use super::separation::Family;
use super::simplify::douglas_peucker;
use super::stubs;
use super::test_world::{self, components};
use super::trace::{Stop, Way, trace_both_ways};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, dist_m, point_m, snap};
use crate::stage::{Stage, StageError};
use crate::stages::settlement::graph::{Edge, Line, StreetClass, StreetGraph};
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, run, run_report};
use crate::stages::settlement::zone::ZoneArea;
use crate::world::{MapFrame, World};

const CELL: f64 = 4.0;

/// A town of `n` x `n` cells with the main streets laid.
fn planned(town: &Town) -> World {
    let mut world = town.world();
    run(&SitePlan, &mut world, "").unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    world
}

fn streets(mut world: World, params: &str) -> Result<World, StageError> {
    run(&PlannedStreets, &mut world, params)?;
    Ok(world)
}

fn graph_of(world: &World) -> &StreetGraph {
    world.value::<StreetGraph>("street_graph").unwrap()
}

fn ours(graph: &StreetGraph) -> impl Iterator<Item = &Edge> {
    graph.edges.iter().filter(|e| e.stage == STAGE)
}

fn middle(e: &Edge) -> [f64; 2] {
    super::line::middle(e.line[0], *e.line.last().unwrap())
}

#[test]
fn bridges_keep_their_spacing() {
    // A river 12 m wide runs north–south through a 600 m window; horizontal major lines every
    // 20 m (offset seeds every 30 m) all meet it. The main street runs south from the north
    // edge, so the lines cross it (a line that joins nothing is removed as an island).
    let town = Town::flat(150, CELL, 280.0)
        .entry([300.0, 0.0], "road", "road-1")
        .water_where(2, |_, c| (100..103).contains(&c));
    let params = |spacing: f64| {
        format!(
            "bases = [{{ type = \"grid\", angle_deg = 0.0 }}]\nd_sep_major = 20.0\n\
             d_sep_minor = 400.0\nbridge_spacing_m = {spacing}"
        )
    };
    let spaced = streets(planned(&town), &params(120.0)).unwrap();
    let graph = graph_of(&spaced);
    let bridges: Vec<&Edge> = ours(graph).filter(|e| e.bridge).collect();
    assert!(bridges.len() >= 2, "{} bridges", bridges.len());
    let all: Vec<[f64; 2]> = graph
        .edges
        .iter()
        .filter(|e| e.bridge)
        .map(middle)
        .collect();
    for b in &bridges {
        let m = middle(b);
        let length: f64 = b.line.windows(2).map(|w| dist_m(w[0], w[1])).sum();
        assert!(length <= 40.0, "a bridge of {length} m");
        for o in &all {
            if o[0].to_bits() != m[0].to_bits() || o[1].to_bits() != m[1].to_bits() {
                let d = libm::hypot(o[0] - m[0], o[1] - m[1]);
                assert!(d >= 120.0, "bridges {m:?} and {o:?} are {d} m apart");
            }
        }
    }
    // Without the spacing rule every line bridges the river.
    let unspaced = streets(planned(&town), &params(0.0)).unwrap();
    let many = ours(graph_of(&unspaced)).filter(|e| e.bridge).count();
    assert!(many > bridges.len() + 3, "{many} vs {}", bridges.len());
}

#[test]
fn a_bridge_longer_than_bridge_max_m_is_never_laid() {
    // A river 48 m wide: no crossing is shorter than 40 m, so the lines stop at the banks.
    let town = Town::flat(150, CELL, 280.0)
        .entry([0.0, 300.0], "road", "road-1")
        .water_where(2, |_, c| (100..112).contains(&c));
    let world = streets(
        planned(&town),
        "bases = [{ type = \"grid\", angle_deg = 0.0 }]\nd_sep_major = 20.0",
    )
    .unwrap();
    let graph = graph_of(&world);
    assert!(ours(graph).count() > 10);
    assert!(ours(graph).all(|e| !e.bridge));
    for e in ours(graph) {
        for p in &e.line {
            let x = point_m(*p)[0];
            assert!(
                !(400.0 + 1e-9..448.0 - 1e-9).contains(&x),
                "{p:?} is in the river"
            );
        }
    }
}

#[test]
fn no_seed_near_a_degenerate_point() {
    // A planned zone with a degenerate point inside (Review Focus 3): the centre of a radial
    // basis. No line starts or runs within the disc around it.
    let at = [300.0, 100.0];
    let town = Town::flat(100, CELL, 330.0).entry([0.0, 200.0], "road", "road-1");
    let params = |clear: f64| {
        format!(
            "bases = [{{ type = \"radial\", at = [300.0, 100.0] }}]\nd_sep_major = 20.0\n\
             d_sep_minor = 20.0\ndegenerate_clear_m = {clear}"
        )
    };
    let nearest = |world: &World| {
        ours(graph_of(world))
            .flat_map(|e| e.line.iter())
            .map(|&p| libm::hypot(point_m(p)[0] - at[0], point_m(p)[1] - at[1]))
            .fold(f64::INFINITY, f64::min)
    };
    let cleared = streets(planned(&town), &params(40.0)).unwrap();
    assert!(ours(graph_of(&cleared)).count() > 5);
    // The disc is measured between cell centres: at most a cell diagonal closer.
    let near = nearest(&cleared);
    assert!(
        near >= 40.0 - 2.0 * CELL * std::f64::consts::SQRT_2,
        "{near} m"
    );
    // Without the disc the rings come right up to the point.
    let open = streets(planned(&town), &params(0.0)).unwrap();
    assert!(nearest(&open) < 20.0, "{} m", nearest(&open));
    // The ground refuses a seed in the disc.
    let world = planned(&town);
    let field = flat_field(&world, &[(Basis::Radial { at }, 1.0, f64::INFINITY)]);
    let ground = ground_of(&world, &field, 40.0);
    assert!(!ground.seed_ok(lattice(310.0, 100.0)));
    assert!(!ground.seed_ok(lattice(300.0, 130.0)));
    assert!(ground.seed_ok(lattice(300.0, 160.0)));
}

#[test]
fn a_join_may_pass_a_disc_but_not_water() {
    // A disc of 40 m around (200, 200); a river at x = 120..128 and a lake at x = 280..288.
    let town = Town::flat(100, CELL, 330.0)
        .entry([0.0, 200.0], "road", "road-1")
        .water_where(2, |_, c| (30..32).contains(&c))
        .water_where(3, |_, c| (70..72).contains(&c));
    let world = planned(&town);
    let at = [200.0, 200.0];
    let field = flat_field(&world, &[(Basis::Radial { at }, 1.0, f64::INFINITY)]);
    let ground = ground_of(&world, &field, 40.0);
    let params = PlannedStreetsParams::default();
    let planner = Planner::new(
        &ground,
        &field,
        &params,
        lattice(at[0], at[1]),
        StreetGraph::new(),
    );
    let join = |a: f64, b: f64| planner.joinable(lattice(a, 200.0), lattice(b, 200.0));
    assert!(
        ground
            .passed(lattice(170.0, 200.0), lattice(230.0, 200.0))
            .disc
    );
    assert!(join(170.0, 230.0), "a disc refuses no join");
    assert!(!join(100.0, 150.0), "a river refuses it");
    assert!(!join(250.0, 300.0), "a lake refuses it");
    assert!(join(20.0, 100.0));
}

#[test]
fn a_disc_over_a_main_street_does_not_cut_the_lines_off() {
    // A radial basis 30 m beside the main street: its 60 m disc covers the street. A disc that
    // refused joins would cut the lines off; every planned edge still shares a component with a
    // main street, and no island had to be removed.
    let town = Town::flat(100, CELL, 330.0).entry([0.0, 200.0], "road", "road-1");
    let mut world = planned(&town);
    let report = run_report(
        &PlannedStreets,
        &mut world,
        "bases = [{ type = \"radial\", at = [120.0, 230.0] }]
d_sep_major = 20.0
         d_sep_minor = 20.0
degenerate_clear_m = 60.0",
    )
    .unwrap();
    let graph = graph_of(&world);
    assert!(ours(graph).count() > 5);
    let comp = components(graph);
    let main: std::collections::BTreeSet<u32> = graph
        .edges
        .iter()
        .filter(|e| e.class == StreetClass::MainStreet)
        .map(|e| comp[&e.a])
        .collect();
    for e in ours(graph) {
        assert!(main.contains(&comp[&e.a]), "{:?} hangs free", e.line);
    }
    assert_eq!(report.values["islands_removed"], 0.0);
}

/// The field of `bases` on `world`'s water and graph (flat ground).
fn flat_field(world: &World, bases: &[(Basis, f64, f64)]) -> TensorField {
    test_world::field(
        world.frame(),
        world.u8("water").unwrap(),
        graph_of(world),
        bases,
    )
}

/// The ground of the whole frame of `world`, without a wall.
fn ground_of(world: &World, field: &TensorField, clear_m: f64) -> Ground {
    let zone = ZoneArea::everywhere();
    test_world::ground(
        world.frame(),
        zone,
        world.u8("water").unwrap(),
        None,
        field,
        clear_m,
    )
}

#[test]
fn lines_exactly_d_sep_apart_are_decided_by_lattice_order() {
    // Review Focus 3: two seeds with the same key (as far from the centre, as clear) whose
    // horizontal lines run exactly `d_sep` apart. Lines `d_sep` apart are not "closer than
    // d_sep", so both are laid, the one first in lattice order (north) first; two units closer
    // the second is refused. The order the seeds were queued in changes nothing.
    let frame = MapFrame {
        rows: 100,
        cols: 100,
        cell_m: CELL,
    };
    let mut world = World::new(frame);
    world
        .insert(
            "height",
            crate::world::Layer::F64(Grid::filled(100, 100, 100.0)),
        )
        .unwrap();
    world
        .insert("water", crate::world::Layer::U8(Grid::filled(100, 100, 0)))
        .unwrap();
    world
        .insert(
            "street_graph",
            crate::world::Layer::Value(Box::new(StreetGraph::new())),
        )
        .unwrap();
    let field = flat_field(&world, &[(Basis::Grid { angle: 0.0 }, 1.0, f64::INFINITY)]);
    let ground = ground_of(&world, &field, 0.0);
    let params = PlannedStreetsParams {
        d_sep_major: 40.0,
        ..PlannedStreetsParams::default()
    };
    let lay = |north: f64, south: f64, centre_y: f64, flip: bool| {
        let centre = lattice(200.0, centre_y);
        let mut planner = Planner::new(&ground, &field, &params, centre, StreetGraph::new());
        let mut queue = SeedQueue::default();
        let mut seeds = [lattice(200.0, north), lattice(200.0, south)];
        if flip {
            seeds.reverse();
        }
        for s in seeds {
            planner.push(&mut queue, s, Tier::Other);
        }
        assert!(planner.run(Family::Major, queue, &|| false).unwrap());
        (planner.lines, planner.graph)
    };
    let (lines, graph) = lay(180.0, 220.0, 200.0, false);
    let (flipped_lines, flipped) = lay(180.0, 220.0, 200.0, true);
    assert_eq!(graph, flipped);
    assert_eq!(lines, flipped_lines);
    let ys = |l: &Line| l.points.iter().map(|p| p.y).collect::<Vec<i32>>();
    let y = |m: f64| snap(m).unwrap();
    assert!(
        ys(&lines[0]).iter().all(|&v| v == y(180.0)),
        "{:?}",
        ys(&lines[0])
    );
    assert!(
        ys(&lines[1]).iter().all(|&v| v == y(220.0)),
        "{:?}",
        ys(&lines[1])
    );
    // Both run the whole width: exactly d_sep apart never stops a line.
    for l in &lines[..2] {
        let xs: Vec<f64> = l.points.iter().map(|p| point_m(*p)[0]).collect();
        assert!(xs.iter().copied().fold(f64::INFINITY, f64::min) <= 2.0);
        assert!(xs.iter().copied().fold(0.0, f64::max) >= 398.0);
    }
    // Two units (1/8 m) closer, with the centre still midway: north wins, south is refused.
    let (lines, graph) = lay(180.0, 219.875, 199.9375, false);
    let (_, flipped) = lay(180.0, 219.875, 199.9375, true);
    assert_eq!(graph, flipped);
    assert!(ys(&lines[0]).iter().all(|&v| v == y(180.0)));
    assert!(lines.iter().all(|l| ys(l).iter().all(|&v| v != y(219.875))));
}

#[test]
fn the_grid_hangs_off_the_main_streets() {
    let town = Town::flat(150, CELL, 280.0)
        .entry([0.0, 300.0], "road", "road-1")
        .entry([300.0, 600.0], "road", "road-2");
    let world = streets(planned(&town), "zone = \"outer\"").unwrap();
    let graph = graph_of(&world);
    let major: Vec<&Edge> = ours(graph)
        .filter(|e| e.class == StreetClass::Street)
        .collect();
    let minor = ours(graph).filter(|e| e.class == StreetClass::Lane).count();
    assert!(
        major.len() >= 5 && minor >= 5,
        "{} major, {minor} minor",
        major.len()
    );
    // Lines start on the main streets: they share nodes.
    let main_nodes: std::collections::BTreeSet<u32> = graph
        .edges
        .iter()
        .filter(|e| e.class == StreetClass::MainStreet)
        .flat_map(|e| [e.a, e.b])
        .collect();
    let touching = ours(graph)
        .filter(|e| main_nodes.contains(&e.a) || main_nodes.contains(&e.b))
        .count();
    assert!(touching >= 4, "{touching} planned edges meet a main street");
    // Every planned street hangs off a main street: its component holds one.
    let comp = components(graph);
    let main_comps: std::collections::BTreeSet<u32> = main_nodes.iter().map(|n| comp[n]).collect();
    for e in ours(graph) {
        assert!(main_comps.contains(&comp[&e.a]), "{:?} hangs free", e.line);
    }
    // The major lines run along the nearest main street.
    let mains: Vec<(Point, Point)> = graph
        .edges
        .iter()
        .filter(|e| e.class == StreetClass::MainStreet)
        .flat_map(|e| e.line.windows(2).map(|w| (w[0], w[1])))
        .collect();
    let (mut along, mut total) = (0.0, 0.0);
    for e in &major {
        for w in e.line.windows(2) {
            let len = dist_m(w[0], w[1]);
            let mid = {
                let m = super::line::middle(w[0], w[1]);
                lattice(m[0], m[1])
            };
            let (a, b) = *mains
                .iter()
                .min_by(|p, q| {
                    super::reach::segment_dist2_floor(mid, p.0, p.1)
                        .cmp(&super::reach::segment_dist2_floor(mid, q.0, q.1))
                })
                .unwrap();
            let u = [
                point_m(w[1])[0] - point_m(w[0])[0],
                point_m(w[1])[1] - point_m(w[0])[1],
            ];
            let v = [point_m(b)[0] - point_m(a)[0], point_m(b)[1] - point_m(a)[1]];
            let cos = (u[0] * v[0] + u[1] * v[1]).abs() / (len * libm::hypot(v[0], v[1]));
            total += len;
            if cos >= libm::cos(20f64.to_radians()) {
                along += len;
            }
        }
    }
    assert!(along >= 0.8 * total, "{along} of {total} m run along");
}

#[test]
fn stubs_are_removed() {
    // A street of another stage along y = 100 m; our line crosses it from y = 40 to 104 m: a
    // 4 m overhang past the crossing, and 60 m dangling the other way.
    let mut base = StreetGraph::new();
    base.add_line(
        &[lattice(0.0, 100.0), lattice(200.0, 100.0)],
        StreetClass::Street,
        6.0,
        false,
        "organic_streets",
        None,
    )
    .unwrap();
    let ours_line = Line {
        points: vec![lattice(100.0, 40.0), lattice(100.0, 104.0)],
        class: StreetClass::Lane,
        width_m: 4.0,
        bridge: false,
        stage: STAGE.to_owned(),
        entry: None,
    };
    let mut graph = base.clone();
    let ids = graph.add_lines(std::slice::from_ref(&ours_line)).unwrap();
    assert_eq!(stubs::stubs(&graph, STAGE, 10.0).len(), 1);
    let (clean, lines, removed) =
        stubs::remove(&base, graph, vec![ours_line], ids, STAGE, 10.0).unwrap();
    assert_eq!(removed.stubs, 1);
    assert!(stubs::stubs(&clean, STAGE, 10.0).is_empty());
    assert_eq!(
        lines[0].points,
        [lattice(100.0, 40.0), lattice(100.0, 100.0)]
    );
    // The long dangling stretch stays, and the other stage's street is whole.
    assert_eq!(ours(&clean).count(), 1);
    assert_eq!(
        clean.length_m(StreetClass::Street),
        base.length_m(StreetClass::Street)
    );
    // A whole run leaves no stub shorter than stub_min_m.
    let town = Town::flat(100, CELL, 330.0).entry([0.0, 200.0], "road", "road-1");
    let world = streets(planned(&town), "stub_min_m = 15.0").unwrap();
    assert!(ours(graph_of(&world)).count() > 5);
    assert!(stubs::stubs(graph_of(&world), STAGE, 15.0).is_empty());
}

#[test]
fn simplified_lines_stay_within_0_5_m() {
    // A ring traced around a radial centre has a vertex every 2 m.
    let frame = MapFrame {
        rows: 100,
        cols: 100,
        cell_m: CELL,
    };
    let field = TensorField::build(
        &[(Basis::Radial { at: [200.0, 200.0] }, 1.0, f64::INFINITY)],
        &Grid::filled(100, 100, 100.0),
        &Grid::filled(100, 100, 0),
        &StreetGraph::new(),
        None,
        &frame,
        0.01,
    )
    .unwrap();
    let mut go = |_: Way, _: Point, _: Point| Stop::Go;
    let raw = trace_both_ways(
        &field,
        [270.0, 200.0],
        [0.0, 0.0],
        true,
        2.0,
        300.0,
        &mut go,
    );
    assert!(raw.len() > 140);
    let simple = douglas_peucker(&raw, 0.5);
    assert_eq!(simple.first(), raw.first());
    assert_eq!(simple.last(), raw.last());
    assert!(
        simple.len() * 4 < raw.len(),
        "{} of {}",
        simple.len(),
        raw.len()
    );
    // Every raw vertex lies within 0.5 m (8 units) of the kept segment that spans it.
    let mut k = 0;
    for p in &raw {
        while k + 1 < simple.len() - 1 && raw_index(&raw, simple[k + 1]) <= raw_index(&raw, *p) {
            k += 1;
        }
        let d = cmp_dist(*p, simple[k], simple[k + 1], 8);
        assert_ne!(d, Ordering::Greater, "{p:?} is farther than 0.5 m");
    }
    // The stage lays simplified lines: far fewer vertices than 2 m steps.
    let town = Town::flat(100, CELL, 330.0).entry([0.0, 200.0], "road", "road-1");
    let world = streets(planned(&town), "").unwrap();
    let (mut vertices, mut length) = (0usize, 0.0);
    for e in ours(graph_of(&world)) {
        vertices += e.line.len() - 1;
        length += e.line.windows(2).map(|w| dist_m(w[0], w[1])).sum::<f64>();
    }
    assert!(length > 200.0);
    assert!(
        length / f64::from(u32::try_from(vertices).unwrap()) > 8.0,
        "{length} m in {vertices} segments"
    );
}

fn raw_index(raw: &[Point], p: Point) -> usize {
    raw.iter().position(|&q| q == p).unwrap()
}

#[test]
fn planned_streets_are_deterministic_and_classed() {
    let town = Town::flat(100, CELL, 330.0).entry([0.0, 200.0], "road", "road-1");
    let a = streets(planned(&town), "").unwrap();
    let b = streets(planned(&town), "").unwrap();
    assert_eq!(graph_of(&a), graph_of(&b));
    assert_eq!(a.u8("streets").unwrap(), b.u8("streets").unwrap());
    for e in ours(graph_of(&a)) {
        let want = if e.class == StreetClass::Lane {
            4.0
        } else {
            6.0
        };
        assert_ne!(e.class, StreetClass::MainStreet);
        assert!((e.width_m - want).abs() < 1e-12);
    }
}

#[test]
fn bad_parameters_and_zones_are_refused() {
    let stage = PlannedStreets;
    for bad in [
        "bases = []",
        "bases = [{ type = \"grid\" }]",
        "bases = [{ type = \"grid\", angle_deg = 10.0, align = \"main-street\" }]",
        "bases = [{ type = \"grid\", angle_deg = 10.0, decay_m = 0.0 }]",
        "bases = [{ type = \"spiral\" }]",
        "bases = [{ type = \"height\", colour = 1 }]",
        "step_m = 0.0",
        "d_sep_major = -1.0",
        "zone = \"\"",
        "stub_min_m = -1.0",
        "bases = [{ type = \"height\", at = [1.0, 2.0] }]",
        "bases = [{ type = \"radial\", angle_deg = 5.0 }]",
    ] {
        let table: toml::Table = toml::from_str(bad).unwrap();
        assert!(stage.params(&table).is_err(), "{bad} was accepted");
    }
    let table: toml::Table = toml::from_str(
        "bases = [{ type = \"radial\" }, { type = \"boundary\", weight = 0.5, decay_m = 50.0 }]",
    )
    .unwrap();
    assert!(stage.params(&table).is_ok());
    let town = Town::flat(60, CELL, 100.0).entry([0.0, 120.0], "road", "road-1");
    let err = streets(planned(&town), "zone = \"harbour\"").unwrap_err();
    assert!(err.to_string().contains("harbour"), "{err}");
}

#[test]
fn the_field_checks_its_inputs() {
    let frame = MapFrame {
        rows: 10,
        cols: 10,
        cell_m: CELL,
    };
    let build = |bases: &[(Basis, f64, f64)], n: usize| {
        TensorField::build(
            bases,
            &Grid::filled(n, n, 0.0),
            &Grid::filled(10, 10, 0),
            &StreetGraph::new(),
            None,
            &frame,
            0.01,
        )
    };
    let grid = Basis::Grid { angle: 0.0 };
    assert!(build(&[(grid, 1.0, f64::INFINITY)], 10).is_ok());
    assert_eq!(
        build(&[(grid, 1.0, 0.0)], 10).unwrap_err(),
        FieldError::Decay {
            index: 0,
            decay_m: 0.0
        }
    );
    assert!(matches!(
        build(&[(grid, 1.0, f64::NAN)], 10),
        Err(FieldError::Decay { index: 0, .. })
    ));
    assert_eq!(
        build(&[(grid, 1.0, 1.0)], 9).unwrap_err(),
        FieldError::Shape { rows: 9, cols: 9 }
    );
    // A radial centre between cell centres is found by the angle's winding.
    let radial = TensorField::build(
        &[(Basis::Radial { at: [20.0, 20.0] }, 1.0, f64::INFINITY)],
        &Grid::filled(10, 10, 0.0),
        &Grid::filled(10, 10, 0),
        &StreetGraph::new(),
        None,
        &frame,
        0.01,
    )
    .unwrap();
    let deg = radial.degenerate();
    let marked: Vec<(usize, usize)> = (0..10)
        .flat_map(|r| (0..10).map(move |c| (r, c)))
        .filter(|&(r, c)| deg.get(r, c))
        .collect();
    // The square around it, and squares beside it where the angle jumps by half a circle
    // between two centres: never a cell farther than two cells from the point.
    for cell in [(4, 4), (4, 5), (5, 4), (5, 5)] {
        assert!(marked.contains(&cell), "{marked:?}");
    }
    for &(r, c) in &marked {
        let [x, y] = frame.centre_m(r, c);
        assert!(libm::hypot(x - 20.0, y - 20.0) < 2.0 * CELL * std::f64::consts::SQRT_2);
    }
}
