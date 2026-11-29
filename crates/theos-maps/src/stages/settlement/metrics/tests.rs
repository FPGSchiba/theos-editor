//! Tests of `settlement_metrics` on hand-made worlds and (slow) on the town of the `fixture-small`
//! parent. Everything here is synthetic.

use std::collections::BTreeMap;

use super::{METRIC_NAMES, SettlementMetrics};
use crate::features::{Feature, FeatureSet, Geometry, Prop};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, Polygon};
use crate::kernels::geometry::raster::cells_of;
use crate::stages::settlement::buildings::tests::{TOWN_RECIPE, town_1_with};
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::test_support::{lattice, run_report};
use crate::stages::settlement::values::{
    Centre, Entries, Entry, Gate, GateKind, LandmarkPlan, Wall,
};
use crate::world::{Layer, MapFrame, World};

/// The cell width of the hand-made worlds, m.
const CELL: f64 = 4.0;

/// A hand-made `n` x `n` world: flat, dry, no street, no building.
struct Case {
    n: usize,
    streets: Grid<u8>,
    height: Grid<f64>,
    water: Grid<u8>,
    /// The footprints (rings in metres, closed) and their `use`.
    buildings: Vec<(Vec<[f64; 2]>, &'static str)>,
    landmarks: Vec<&'static str>,
    /// Entries and the centre, as `(row, col)` cells.
    entries: Vec<(usize, usize)>,
    centre: (usize, usize),
    required: Vec<&'static str>,
    graph: StreetGraph,
    wall: Option<Wall>,
}

/// The metres of the centre of row or column `i`.
fn mid(i: f64) -> f64 {
    (i + 0.5) * CELL
}

/// The closed ring of the rectangle from the centre of cell `(r0, c0)` to that of `(r1, c1)`.
fn rect(r0: f64, c0: f64, r1: f64, c1: f64) -> Vec<[f64; 2]> {
    let (x0, x1, y0, y1) = (mid(c0), mid(c1), mid(r0), mid(r1));
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]
}

impl Case {
    fn new(n: usize) -> Self {
        Self {
            n,
            streets: Grid::filled(n, n, 0),
            height: Grid::filled(n, n, 100.0),
            water: Grid::filled(n, n, 0),
            buildings: Vec::new(),
            landmarks: Vec::new(),
            entries: Vec::new(),
            centre: (n / 2, n / 2),
            required: Vec::new(),
            graph: StreetGraph::new(),
            wall: None,
        }
    }

    fn street(mut self, cells: impl IntoIterator<Item = (usize, usize)>) -> Self {
        for (r, c) in cells {
            self.streets.set(r, c, 2);
        }
        self
    }

    fn house(mut self, ring: Vec<[f64; 2]>) -> Self {
        self.buildings.push((ring, "house"));
        self
    }

    fn world(&self) -> World {
        let frame = MapFrame {
            rows: self.n,
            cols: self.n,
            cell_m: CELL,
        };
        let at = |(r, c): (usize, usize)| lattice(mid(usize_f(c)), mid(usize_f(r)));
        let mut set = FeatureSet::default();
        for (ring, use_) in &self.buildings {
            let mut props = BTreeMap::new();
            props.insert("use".to_owned(), Prop::Text((*use_).to_owned()));
            set.add(Feature {
                kind: "building",
                ty: "building".to_owned(),
                geometry: Geometry::Polygon(vec![ring.clone()]),
                props,
            });
        }
        for ty in &self.landmarks {
            set.add(Feature::point("landmark", ty, [1.0, 1.0], BTreeMap::new()));
        }
        let entries = Entries {
            entries: self
                .entries
                .iter()
                .map(|&e| Entry {
                    at: at(e),
                    class: "road".to_owned(),
                    road: None,
                    inward: [0, 1],
                })
                .collect(),
        };
        let centre = Centre {
            at: at(self.centre),
            square: Polygon {
                outer: Vec::new(),
                holes: Vec::new(),
            },
        };
        let plan = LandmarkPlan {
            landmarks: Vec::new(),
            required: self.required.iter().map(|s| (*s).to_owned()).collect(),
            absent: Vec::new(),
        };
        let mut world = World::new(frame);
        world
            .insert("height", Layer::F64(self.height.clone()))
            .unwrap();
        world
            .insert("water", Layer::U8(self.water.clone()))
            .unwrap();
        world
            .insert("streets", Layer::U8(self.streets.clone()))
            .unwrap();
        world
            .insert("street_graph", Layer::Value(Box::new(self.graph.clone())))
            .unwrap();
        world
            .insert("entries", Layer::Value(Box::new(entries)))
            .unwrap();
        world
            .insert("centre", Layer::Value(Box::new(centre)))
            .unwrap();
        world
            .insert("features", Layer::Value(Box::new(set)))
            .unwrap();
        world
            .insert("landmark_plan", Layer::Value(Box::new(plan)))
            .unwrap();
        if let Some(wall) = &self.wall {
            world
                .insert("wall", Layer::Value(Box::new(wall.clone())))
                .unwrap();
        }
        world
    }

    /// The metrics of the case under the stage parameters `params` (TOML).
    fn metrics(&self, params: &str) -> BTreeMap<String, f64> {
        let mut world = self.world();
        run_report(&SettlementMetrics, &mut world, params)
            .unwrap()
            .values
    }
}

fn usize_f(i: usize) -> f64 {
    crate::kernels::num::to_f64(i)
}

#[test]
fn every_metric_is_reported() {
    let metrics = Case::new(8).house(rect(2.0, 2.0, 3.0, 3.0)).metrics("");
    let reported: Vec<&str> = metrics.keys().map(String::as_str).collect();
    let mut named = METRIC_NAMES.to_vec();
    named.sort_unstable();
    assert_eq!(reported, named);
}

#[test]
fn a_footprint_on_a_street_cell_counts() {
    // The street runs along row 10; one house covers cells of it, one lies clear of it.
    let case = Case::new(32)
        .street((0..32).map(|c| (10, c)))
        .house(rect(9.0, 4.0, 11.0, 6.0))
        .house(rect(14.0, 4.0, 15.0, 6.0));
    let m = case.metrics("");
    assert_eq!(m["buildings"], 2.0);
    assert_eq!(m["buildings_on_street"], 1.0);
    assert_eq!(m["buildings_on_water"], 0.0);
}

#[test]
fn a_footprint_on_water_counts() {
    let mut case = Case::new(32).house(rect(4.0, 4.0, 5.0, 5.0));
    case.water.set(5, 5, 1);
    assert_eq!(case.metrics("")["buildings_on_water"], 1.0);
}

#[test]
fn overlap_counts_cells_not_buildings() {
    // Two 3 x 3-cell footprints share a 2 x 2 block; a third lies on the same block.
    let case = Case::new(32)
        .house(rect(4.0, 4.0, 6.0, 6.0))
        .house(rect(5.0, 5.0, 7.0, 7.0));
    assert_eq!(case.metrics("")["building_overlap_cells"], 4.0);
    let three = case.house(rect(5.0, 5.0, 6.0, 6.0));
    assert_eq!(three.metrics("")["building_overlap_cells"], 4.0);
}

#[test]
fn access_uses_8_m() {
    // Cell 4 m, so 8 m is two cells: a footprint cell two rows from the street has access, three
    // do not (12 m), and one two rows and one column away is 8.94 m.
    let street = || (0..32).map(|c| (10, c));
    let near = Case::new(32)
        .street(street())
        .house(rect(12.0, 4.0, 13.0, 6.0));
    let far = Case::new(32)
        .street(street())
        .house(rect(13.0, 4.0, 14.0, 6.0));
    assert_eq!(near.metrics("")["street_access_pct"], 100.0);
    assert_eq!(far.metrics("")["street_access_pct"], 0.0);
    assert_eq!(
        far.metrics("access_m = 12.0")["street_access_pct"],
        100.0,
        "market-town's 12 m reaches three cells"
    );
    // A single street cell at (10, 10): the house cell (12, 11) is at 2 rows, 1 column.
    let diagonal = Case::new(32)
        .street([(10, 10)])
        .house(rect(12.0, 11.0, 12.4, 11.4));
    assert_eq!(diagonal.metrics("")["street_access_pct"], 0.0);
    assert_eq!(
        diagonal.metrics("access_m = 9.0")["street_access_pct"],
        100.0
    );
}

#[test]
fn a_footprint_without_a_cell_counts_and_fails_access() {
    let case = Case::new(32)
        .street((0..32).map(|c| (10, c)))
        .house(rect(10.0, 4.0, 11.0, 6.0))
        .house(vec![
            [mid(20.2), mid(20.2)],
            [mid(20.8), mid(20.2)],
            [mid(20.8), mid(20.8)],
            [mid(20.2), mid(20.2)],
        ]);
    let m = case.metrics("");
    assert_eq!((m["buildings"], m["street_access_pct"]), (2.0, 50.0));
}

#[test]
fn steep_is_the_mean_slope_of_the_footprint() {
    // 0.5 m/m east of column 10 (a rise of 2 m a cell).
    let mut case = Case::new(32)
        .house(rect(4.0, 14.0, 5.0, 16.0))
        .house(rect(4.0, 2.0, 5.0, 4.0));
    for r in 0..32 {
        for c in 10..32 {
            case.height.set(r, c, 100.0 + 2.0 * usize_f(c - 10));
        }
    }
    assert_eq!(case.metrics("")["buildings_steep"], 1.0);
    assert_eq!(case.metrics("max_slope = 0.6")["buildings_steep"], 0.0);
}

#[test]
fn two_street_parts_give_two_components() {
    let apart = Case::new(32).street((0..10).map(|c| (5, c)).chain((12..20).map(|c| (5, c))));
    assert_eq!(apart.metrics("")["street_components"], 2.0);
    // Cells that touch at a corner are one part (8-connected).
    let diagonal = Case::new(32).street([(5, 5), (6, 6), (7, 7)]);
    assert_eq!(diagonal.metrics("")["street_components"], 1.0);
    assert_eq!(Case::new(32).metrics("")["street_components"], 0.0);
}

#[test]
fn entries_join_through_the_nearest_street_cell() {
    let mut case = Case::new(32)
        .street((0..32).map(|c| (16, c)))
        .street((0..6).map(|r| (r, 3)));
    case.centre = (17, 10);
    // (0, 0) is nearest to the cell (0, 3) of the separate lane; the other two to the street.
    case.entries = vec![(0, 0), (16, 31), (31, 31)];
    let m = case.metrics("");
    assert!((m["entries_connected"] - 2.0 / 3.0).abs() < 1e-12);
    case.entries.clear();
    assert_eq!(case.metrics("")["entries_connected"], 1.0);
    // Entries and no street at all: none is joined.
    let mut dry = Case::new(16);
    dry.entries = vec![(0, 0)];
    assert_eq!(dry.metrics("")["entries_connected"], 0.0);
}

#[test]
fn a_tie_goes_to_the_smallest_row_then_column() {
    // The entry (10, 10) is 3 cells from (10, 7) and from (10, 13), the centre's street cell
    // is (10, 13)'s part; the tie takes (10, 7), a different part, so it is not joined.
    let mut case = Case::new(32).street([(10, 7), (10, 13)]);
    case.centre = (10, 14);
    case.entries = vec![(10, 10)];
    assert_eq!(case.metrics("")["entries_connected"], 0.0);
    // From the other side the smaller (row, col) is the one with the smaller row.
    let mut rows = Case::new(32).street([(7, 10), (13, 10)]);
    rows.centre = (7, 11);
    rows.entries = vec![(10, 10)];
    assert_eq!(rows.metrics("")["entries_connected"], 1.0);
}

#[test]
fn landmarks_missing_required_come_from_the_plan_or_the_param() {
    let mut case = Case::new(8).house(rect(2.0, 2.0, 3.0, 3.0));
    case.required = vec!["market", "inn", "well"];
    case.landmarks = vec!["market", "mill"];
    let m = case.metrics("");
    assert_eq!(
        (m["landmarks"], m["landmarks_missing_required"]),
        (2.0, 2.0)
    );
    assert_eq!(
        case.metrics("required = [\"market\"]")["landmarks_missing_required"],
        0.0
    );
}

#[test]
fn counts_population_and_area() {
    let mut case = Case::new(16)
        .house(rect(2.0, 2.0, 4.0, 4.0))
        .house(rect(8.0, 8.0, 9.0, 10.0));
    case.buildings.push((rect(12.0, 2.0, 13.0, 3.0), "market"));
    let m = case.metrics("");
    assert_eq!((m["buildings"], m["houses"]), (3.0, 2.0));
    assert_eq!(m["population_est"], 10.0);
    assert_eq!(
        case.metrics("persons_per_house = 4.0")["population_est"],
        8.0
    );
    // 8 x 8 + 4 x 8 + 4 x 4 m².
    assert!((m["built_area_ha"] - 112.0 / 10_000.0).abs() < 1e-12);
}

#[test]
fn street_lengths_by_class() {
    let mut case = Case::new(8);
    for (class, y) in [
        (StreetClass::MainStreet, 4.0),
        (StreetClass::Street, 8.0),
        (StreetClass::Lane, 12.0),
    ] {
        let line = [lattice(0.0, y), lattice(100.0 * y, y)];
        case.graph
            .add_line(&line, class, 4.0, false, "test", None)
            .unwrap();
    }
    let m = case.metrics("");
    assert!((m["street_km_main"] - 0.4).abs() < 1e-12);
    assert!((m["street_km_street"] - 0.8).abs() < 1e-12);
    assert!((m["street_km_lane"] - 1.2).abs() < 1e-12);
}

#[test]
fn the_wall_counts_and_lake_cells() {
    let mut case = Case::new(32);
    case.water.set(4, 10, 3);
    case.water.set(4, 11, 3);
    // A river cell is not a lake cell.
    case.water.set(4, 12, 1);
    let ring: Vec<Point> = [(16.0, 18.0), (96.0, 18.0), (96.0, 98.0), (16.0, 98.0)]
        .iter()
        .map(|&(x, y)| lattice(x, y))
        .collect();
    let gate = |x: f64, y: f64, kind| Gate {
        at: lattice(x, y),
        kind,
        edge: None,
    };
    case.wall = Some(Wall {
        ring: ring.clone(),
        band: Polygon {
            outer: ring,
            holes: Vec::new(),
        },
        thickness_m: 2.0,
        height_m: 6.0,
        gates: vec![
            gate(16.0, 50.0, GateKind::Gate),
            gate(96.0, 50.0, GateKind::Gate),
            gate(50.0, 98.0, GateKind::WaterGate),
        ],
        towers: vec![lattice(16.0, 18.0), lattice(96.0, 18.0)],
    });
    let m = case.metrics("");
    assert_eq!(
        (
            m["gates"],
            m["water_gates"],
            m["towers"],
            m["wall_lake_cells"]
        ),
        (2.0, 1.0, 2.0, 2.0)
    );
    let none = Case::new(8).metrics("");
    assert_eq!(
        (
            none["gates"],
            none["water_gates"],
            none["towers"],
            none["wall_lake_cells"]
        ),
        (0.0, 0.0, 0.0, 0.0)
    );
}

/// A graph of the lines `(from, to)` in metres, all streets.
fn graph_of(lines: &[([f64; 2], [f64; 2])]) -> StreetGraph {
    let mut graph = StreetGraph::new();
    for (a, b) in lines {
        let line = [lattice(a[0], a[1]), lattice(b[0], b[1])];
        graph
            .add_line(&line, StreetClass::Street, 4.0, false, "test", None)
            .unwrap();
    }
    graph
}

#[test]
fn grid_index_is_1_for_a_grid_and_near_0_for_a_radial_fan() {
    let mut grid = Vec::new();
    for k in 0..5 {
        let at = 40.0 * f64::from(k);
        grid.push(([0.0, at], [160.0, at]));
        grid.push(([at, 0.0], [at, 160.0]));
    }
    let mut case = Case::new(8);
    case.graph = graph_of(&grid);
    assert!((1.0 - case.metrics("")["grid_index"]).abs() < 1e-12);

    // 36 spokes of 200 m from one centre, a spoke every 10 degrees.
    let mut fan = Vec::new();
    for k in 0..36 {
        let a = f64::from(k) * std::f64::consts::PI / 18.0;
        fan.push((
            [400.0, 400.0],
            [400.0 + 200.0 * libm::cos(a), 400.0 + 200.0 * libm::sin(a)],
        ));
    }
    let mut case = Case::new(8);
    case.graph = graph_of(&fan);
    let index = case.metrics("")["grid_index"];
    assert!(index < 0.2, "{index}");
    // Streets shorter than a chord give no chord and index 0.
    let mut short = Case::new(8);
    short.graph = graph_of(&[([0.0, 0.0], [39.0, 0.0])]);
    assert_eq!(short.metrics("")["grid_index"], 0.0);
}

// The shared case: a 16 x 16 world of 4 m cells whose values come from the 0.3.0 reference
// driver's own function `extra_metrics` (`research/P29-settlements/settle_baseline.py`), run with
//   uv run --with numpy --with scipy python shared_case.py research/P29-settlements/settle_baseline.py
// where `shared_case.py` builds the same world as `shared()` below (a street along row 8, a
// separate lane in column 3 rows 0..4, a 0.4 m/m slope east of column 9, water on rows 0..2 and
// columns 12..14, six footprints, three entries, the centre in cell (9, 6), the required landmarks
// `market` and `inn` with only `market` placed). The driver printed:
//   buildings 6, street_access_pct 66.67, street_components 2, entries_connected 0.6667,
//   buildings_on_water 1, buildings_on_street 1, building_overlap_cells 4, buildings_steep 2,
//   landmarks_missing_required ["inn"]
fn shared() -> Case {
    let mut case = Case::new(16)
        .street((0..16).map(|c| (8, c)))
        .street((0..5).map(|r| (r, 3)))
        .house(rect(10.0, 2.0, 12.0, 5.0))
        .house(rect(11.0, 4.0, 13.0, 7.0))
        .house(rect(7.0, 8.0, 9.0, 10.0))
        .house(rect(0.0, 12.0, 2.0, 14.0))
        .house(rect(10.0, 11.0, 12.0, 13.0))
        .house(vec![
            [mid(5.2), mid(5.2)],
            [mid(5.8), mid(5.2)],
            [mid(5.8), mid(5.8)],
            [mid(5.2), mid(5.2)],
        ]);
    // The ring of the last house is given as (x, y); the closing triangle holds no cell centre.
    for r in 0..3 {
        for c in 12..15 {
            case.water.set(r, c, 1);
        }
    }
    for r in 0..16 {
        for c in 10..16 {
            case.height.set(r, c, 100.0 + 1.6 * usize_f(c - 9));
        }
    }
    case.centre = (9, 6);
    case.entries = vec![(0, 0), (8, 15), (15, 15)];
    case.required = vec!["market", "inn"];
    case.landmarks = vec!["market"];
    case
}

#[test]
fn the_metrics_match_the_driver_on_a_shared_case() {
    let m = shared().metrics("access_m = 12.0");
    assert_eq!(m["buildings"], 6.0);
    assert!((m["street_access_pct"] - 100.0 * 4.0 / 6.0).abs() < 1e-12);
    assert_eq!(m["street_components"], 2.0);
    assert!((m["entries_connected"] - 2.0 / 3.0).abs() < 1e-12);
    assert_eq!(m["buildings_on_water"], 1.0);
    assert_eq!(m["buildings_on_street"], 1.0);
    assert_eq!(m["building_overlap_cells"], 4.0);
    assert_eq!(m["buildings_steep"], 2.0);
    assert_eq!(m["landmarks_missing_required"], 1.0);
}

#[test]
fn the_settlement_kind_names_every_metric_as_a_summary_path() {
    let table = crate::kind::table(crate::stage::MapKind::Settlement);
    let paths: Vec<String> = METRIC_NAMES
        .iter()
        .map(|name| format!("stages.settlement_metrics.{name}"))
        .collect();
    assert_eq!(table.summary_paths, paths.as_slice());
    assert_eq!(super::PATHS.len(), METRIC_NAMES.len());
}

/// Slow: the metrics of the town of `fixture-small` seed 1 (`town-1`), the Rust child of the
/// P29 build, measured at market-town's `access_m` of 12 m.
///
/// Every defect metric is 0. `street_access_pct` is below 100 only by the footprints that hold
/// no cell centre (spec 5.13 pins them as failing access, as the 0.3.0 driver does); every
/// footprint that has a cell has a street cell within 12 m.
#[test]
fn slow_town_1_has_no_defects() {
    let (mut world, _) = town_1_with(TOWN_RECIPE);
    let report = run_report(&SettlementMetrics, &mut world, "access_m = 12.0").unwrap();
    for (name, value) in &report.values {
        eprintln!("town-1 {name} = {value}");
    }
    let m = &report.values;
    for name in [
        "buildings_on_water",
        "buildings_on_street",
        "building_overlap_cells",
        "buildings_steep",
        "landmarks_missing_required",
        "wall_lake_cells",
    ] {
        assert_eq!(m[name], 0.0, "{name}");
    }
    let polygons = super::footprints(world.value::<FeatureSet>("features").unwrap()).unwrap();
    let cell_less = polygons
        .iter()
        .filter(|p| cells_of(p, world.frame()).is_empty())
        .count();
    eprintln!(
        "town-1: {cell_less} of {} footprints hold no cell",
        polygons.len()
    );
    let failing = m["buildings"] * (100.0 - m["street_access_pct"]) / 100.0;
    assert!(
        (failing - usize_f(cell_less)).abs() < 1e-6,
        "{failing} fail access, {cell_less} hold no cell"
    );
    assert!(m["buildings"] >= 100.0);
}
