//! Tests of `local_terrain` on synthetic 64 x 64 parents of 3 m cells (a 192 m window); every
//! parent here is synthetic.

use serde_json::{Map, Value, json};

use super::LocalTerrain;
use crate::child::{ClassFrameValue, ParentFeatureValue, ParentFeatures};
use crate::features::Geometry;
use crate::grid::Grid;
use crate::progress::{CancelToken, Progress};
use crate::stage::{MapKind, Runs, Stage, StageContext, StageError};
use crate::stages::settlement::class::ClassFrame;
use crate::stages::settlement::values::{Entries, Rivers, Site};
use crate::world::{Layer, MapFrame, World};

const N: usize = 64;
const CELL: f64 = 3.0;
const SIZE: f64 = 192.0;

/// A parent feature in the child's frame.
fn feature(id: &str, kind: &str, ty: &str, geometry: Geometry, props: Value) -> ParentFeatureValue {
    let Value::Object(properties) = props else {
        panic!("test properties are objects")
    };
    ParentFeatureValue {
        id: id.to_owned(),
        kind: kind.to_owned(),
        ty: ty.to_owned(),
        geometry,
        properties,
        parent_size_m: [4000.0, 4000.0],
        parent_cell_m: 100.0,
        parent_grid: [40, 40],
        package_sha256: "00".repeat(32),
    }
}

fn town() -> ParentFeatureValue {
    feature(
        "town-1",
        "settlement",
        "town",
        Geometry::Point([96.0, 90.0]),
        json!({ "name": "Wefthithe", "population": 2660 }),
    )
}

fn road(id: &str, ty: &str, points: &[[f64; 2]]) -> ParentFeatureValue {
    let line = points.iter().map(|p| [p[0], p[1], 0.0]).collect();
    feature(id, "road", ty, Geometry::Line(line), json!({ "class": ty }))
}

fn river(id: &str, points: &[[f64; 2]], width: &[f64], discharge: &[f64]) -> ParentFeatureValue {
    let line = points.iter().map(|p| [p[0], p[1], 0.0]).collect();
    feature(
        id,
        "water",
        "river",
        Geometry::Line(line),
        json!({ "width_m": width, "discharge_m3s": discharge }),
    )
}

/// A parent: a ramp for `height`, the given water and features, and the town as the feature.
struct Parent {
    water: Grid<f64>,
    features: Vec<ParentFeatureValue>,
    road_count: Option<usize>,
    town: ParentFeatureValue,
}

impl Parent {
    fn new(features: Vec<ParentFeatureValue>) -> Self {
        Self {
            water: Grid::filled(N, N, 0.0),
            features,
            road_count: None,
            town: town(),
        }
    }

    /// A parent with one road inside the window, so that the stage has a road to find.
    fn with_road(more: Vec<ParentFeatureValue>) -> Self {
        let mut features = vec![road("road-1", "road", &[[0.0, 90.0], [96.0, 90.0]])];
        features.extend(more);
        Self::new(features)
    }

    fn world(&self) -> World {
        let mut world = World::new(MapFrame {
            rows: N,
            cols: N,
            cell_m: CELL,
        });
        let ramp: Vec<f64> = (0..N * N)
            .map(|i| 100.0 + 0.5 * f64::from(u16::try_from(i % N).unwrap()))
            .collect();
        let height = Grid::from_vec(N, N, ramp).unwrap();
        world.insert("parent.height", Layer::F64(height)).unwrap();
        world
            .insert("parent.water", Layer::F64(self.water.clone()))
            .unwrap();
        let roads = self
            .road_count
            .unwrap_or_else(|| self.features.iter().filter(|f| f.kind == "road").count());
        let features = ParentFeatures {
            features: self.features.clone(),
            roads_in_parent: roads,
        };
        world
            .insert("parent.features", Layer::Value(Box::new(features)))
            .unwrap();
        world
            .insert("parent.feature", Layer::Value(Box::new(self.town.clone())))
            .unwrap();
        let class = ClassFrameValue {
            class: "town".to_owned(),
            frame: ClassFrame {
                window_m: SIZE,
                cell_m: CELL,
                r_built_m: 40.0,
            },
        };
        world
            .insert("class_frame", Layer::Value(Box::new(class)))
            .unwrap();
        world
    }
}

/// Runs the stage with `params` (TOML) and run seed `seed` over `world`.
fn run(world: &mut World, params: &str, seed: u64) -> Result<(), StageError> {
    let stage = LocalTerrain;
    let table: toml::Table = toml::from_str(params).unwrap();
    let params = Stage::params(&stage, &table).unwrap();
    let mut sink = |_: &Progress| {};
    let mut ctx = StageContext::new(
        world,
        &stage,
        params.as_ref(),
        "local_terrain#0",
        seed,
        &CancelToken::new(),
        &mut sink,
    );
    Stage::run(&stage, &mut ctx, params.as_ref())?;
    ctx.finish()
}

fn ran(parent: &Parent, params: &str, seed: u64) -> World {
    let mut world = parent.world();
    run(&mut world, params, seed).unwrap();
    world
}

fn entries(world: &World) -> &Entries {
    world.value::<Entries>("entries").unwrap()
}

#[test]
fn height_is_the_resampled_parent_plus_relief() {
    let parent = Parent::with_road(Vec::new());
    let flat = ran(&parent, "relief_m = 0.0", 1);
    let source = parent.world();
    assert_eq!(
        flat.f64("height").unwrap().as_slice(),
        source.f64("parent.height").unwrap().as_slice()
    );
    let rough = ran(&parent, "relief_m = 1.2", 1);
    let diff: Vec<f64> = rough
        .f64("height")
        .unwrap()
        .as_slice()
        .iter()
        .zip(source.f64("parent.height").unwrap().as_slice())
        .map(|(h, p)| h - p)
        .collect();
    let n = f64::from(u16::try_from(diff.len()).unwrap());
    let mean = diff.iter().sum::<f64>() / n;
    let sd = (diff.iter().map(|d| (d - mean) * (d - mean)).sum::<f64>() / n).sqrt();
    assert!(mean.abs() < 1e-9, "mean {mean}");
    assert!(
        (sd - 1.2).abs() < 1e-9,
        "the relief has a deviation of relief_m: {sd}"
    );
}

#[test]
fn rivers_keep_their_parent_width() {
    let water = river(
        "river-1",
        &[[-20.0, 96.0], [212.0, 96.0]],
        &[12.0, 12.0],
        &[1.0, 1.0],
    );
    let parent = Parent::with_road(vec![water]);
    let world = ran(&parent, "", 1);
    let grid = world.u8("water").unwrap();
    for c in [0, 10, 31, 63] {
        let marked: Vec<u8> = (0..N).map(|r| grid.get(r, c)).filter(|&v| v != 0).collect();
        assert_eq!(
            marked,
            [1, 1, 1, 1],
            "column {c}: a 12 m band is 4 cells of 3 m"
        );
    }
    let rivers = world.value::<Rivers>("rivers").unwrap();
    assert_eq!(rivers.rivers.len(), 1);
    let line = &rivers.rivers[0];
    assert_eq!(line.line.len(), 2, "clipped to the window");
    assert_eq!(line.width_m, [12.0, 12.0]);
    assert_eq!(line.discharge_m3s, [1.0, 1.0]);
    assert_eq!(line.line[0].x, 0);
    assert_eq!(line.line[1].x, 192 * 16);
}

#[test]
fn a_river_is_a_stream_below_big_river_q_and_a_river_above() {
    let line = [[0.0, 40.0], [96.0, 40.0], [192.0, 40.0]];
    let parent = Parent::with_road(vec![river(
        "river-1",
        &line,
        &[6.0, 6.0, 6.0],
        &[0.5, 0.5, 5.0],
    )]);
    let world = ran(&parent, "big_river_q = 2.0", 1);
    let grid = world.u8("water").unwrap();
    let row = 13; // y = 40 m is in row 13
    assert_eq!(grid.get(row, 5), 1);
    assert_eq!(grid.get(row, 62), 2);
    let all_big = ran(&parent, "big_river_q = 0.1", 1);
    assert_eq!(all_big.u8("water").unwrap().get(row, 5), 2);
}

#[test]
fn a_river_with_the_wrong_number_of_widths_fails_naming_it() {
    let parent = Parent::with_road(vec![river(
        "river-7",
        &[[0.0, 40.0], [96.0, 40.0]],
        &[6.0],
        &[1.0, 1.0],
    )]);
    let mut world = parent.world();
    let err = run(&mut world, "", 1).unwrap_err().to_string();
    assert!(err.contains("river-7") && err.contains("width_m"), "{err}");
}

#[test]
fn lake_shores_do_not_change_with_the_seed() {
    let mut parent = Parent::with_road(Vec::new());
    for r in 20..40 {
        for c in 25..50 {
            parent.water.set(r, c, 3.0);
        }
    }
    parent.water.set(30, 36, 0.0); // an island
    let one = ran(&parent, "", 1);
    let two = ran(&parent, "", 2);
    let water = one.u8("water").unwrap();
    assert_eq!(water.as_slice(), two.u8("water").unwrap().as_slice());
    assert_ne!(
        one.f64("height").unwrap().as_slice(),
        two.f64("height").unwrap().as_slice(),
        "the relief does change with the seed"
    );
    assert_eq!(water.get(25, 30), 3);
    assert_eq!(water.get(5, 5), 0);
    assert_eq!(water.get(30, 36), 0, "the island stays dry");
}

#[test]
fn a_road_crossing_twice_gives_two_entries() {
    // In at the west edge, across the corner, out at the north edge.
    let parent = Parent::new(vec![road(
        "road-3",
        "trail",
        &[[-30.0, 40.0], [60.0, 40.0], [60.0, -30.0]],
    )]);
    let world = ran(&parent, "", 1);
    let entries = &entries(&world).entries;
    assert_eq!(entries.len(), 2);
    assert_eq!((entries[0].at.x, entries[0].at.y), (0, 40 * 16));
    assert_eq!(entries[0].inward, [1, 0]);
    assert_eq!((entries[1].at.x, entries[1].at.y), (60 * 16, 0));
    assert_eq!(entries[1].inward, [0, 1]);
    for e in entries {
        assert_eq!(e.class, "trail");
        assert_eq!(e.road.as_deref(), Some("road-3"));
    }
}

#[test]
fn a_road_ending_inside_gives_the_one_entry_at_its_other_end() {
    let parent = Parent::new(vec![
        road("road-1", "road", &[[96.0, 90.0], [300.0, 90.0]]),
        road("track-1", "track", &[[50.0, 50.0], [60.0, 60.0]]),
    ]);
    let world = ran(&parent, "", 1);
    let entries = &entries(&world).entries;
    assert_eq!(entries.len(), 1, "a road inside the window has no entry");
    assert_eq!((entries[0].at.x, entries[0].at.y), (192 * 16, 90 * 16));
    assert_eq!(entries[0].inward, [-1, 0]);
}

// Review Focus 1: a parent that has no road at all.
#[test]
fn a_parent_without_roads_fails_naming_the_feature() {
    let parent = Parent::new(vec![river(
        "river-1",
        &[[0.0, 40.0], [96.0, 40.0]],
        &[6.0, 6.0],
        &[1.0, 1.0],
    )]);
    let mut world = parent.world();
    let err = run(&mut world, "", 1).unwrap_err().to_string();
    assert!(err.contains("no road enters the window of town-1"), "{err}");
}

#[test]
fn roads_elsewhere_in_the_parent_leave_the_window_without_entries_and_do_not_fail() {
    let mut parent = Parent::new(Vec::new());
    parent.road_count = Some(3);
    let world = ran(&parent, "", 1);
    assert_eq!(entries(&world).entries.len(), 0);
}

#[test]
fn site_takes_name_and_population_from_the_parent_feature() {
    let parent = Parent::with_road(Vec::new());
    let world = ran(&parent, "", 1);
    let site = world.value::<Site>("site").unwrap();
    assert_eq!(site.name, "Wefthithe");
    assert_eq!(site.population, Some(2660));
    assert_eq!(site.class.as_str(), "town");
    assert_eq!((site.at.x, site.at.y), (96 * 16, 90 * 16));
    assert!((site.r_built_m - 40.0).abs() < 1e-12);
    assert_eq!(site.feature.as_deref(), Some("town-1"));
}

#[test]
fn a_feature_without_name_or_population_falls_back() {
    let mut parent = Parent::with_road(Vec::new());
    parent.town.properties = Map::new();
    let world = ran(&parent, "", 1);
    let site = world.value::<Site>("site").unwrap();
    assert_eq!(site.name, "town-1");
    assert_eq!(site.population, None);
}

#[test]
fn the_stage_runs_only_in_child_runs_of_settlement_maps() {
    assert_eq!(Stage::runs(&LocalTerrain), Runs::Child);
    assert_eq!(Stage::kinds(&LocalTerrain), [MapKind::Settlement]);
}

/// The cells of `water` that are not dry and the ones among them that a 4-connected flood fill
/// from the first one reaches.
fn flood(water: &Grid<u8>) -> (usize, usize) {
    let marked: Vec<(usize, usize)> = (0..N)
        .flat_map(|r| (0..N).map(move |c| (r, c)))
        .filter(|&(r, c)| water.get(r, c) != 0)
        .collect();
    let mut seen = Grid::filled(N, N, false);
    let mut stack = vec![marked[0]];
    seen.set(marked[0].0, marked[0].1, true);
    let mut reached = 0;
    while let Some((r, c)) = stack.pop() {
        reached += 1;
        for (dr, dc) in [(0_isize, 1_isize), (0, -1), (1, 0), (-1, 0)] {
            let (Some(r2), Some(c2)) = (r.checked_add_signed(dr), c.checked_add_signed(dc)) else {
                continue;
            };
            if r2 < N && c2 < N && water.get(r2, c2) != 0 && !seen.get(r2, c2) {
                seen.set(r2, c2, true);
                stack.push((r2, c2));
            }
        }
    }
    (marked.len(), reached)
}

// Spec 5.6 and 5.7 rule 5: a river must not be crossable without a bridge.
#[test]
fn a_diagonal_river_narrower_than_a_cell_is_4_connected() {
    for (from, to, corners) in [
        ([0.0, 0.0], [192.0, 192.0], [(0, 0), (N - 1, N - 1)]),
        ([192.0, 0.0], [0.0, 192.0], [(0, N - 1), (N - 1, 0)]),
    ] {
        let parent = Parent::with_road(vec![river(
            "river-1",
            &[from, to],
            &[1.5, 1.5],
            &[1.0, 1.0],
        )]);
        let world = ran(&parent, "", 1);
        let water = world.u8("water").unwrap();
        let (marked, reached) = flood(water);
        assert!(marked >= N, "the river marks its cells: {marked}");
        assert_eq!(reached, marked, "no cell joins the river by a corner only");
        for (r, c) in corners {
            assert_ne!(water.get(r, c), 0);
        }
    }
}

#[test]
fn a_road_touching_the_edge_from_outside_gives_no_entry() {
    let parent = Parent::new(vec![
        road(
            "trail-1",
            "trail",
            &[[-20.0, 30.0], [0.0, 40.0], [-20.0, 50.0]],
        ),
        // Leaves through a vertex on the edge: one entry.
        road(
            "track-1",
            "track",
            &[[50.0, 50.0], [192.0, 60.0], [230.0, 60.0]],
        ),
    ]);
    let world = ran(&parent, "", 1);
    let entries = &entries(&world).entries;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].road.as_deref(), Some("track-1"));
    assert_eq!(entries[0].inward, [-1, 0]);
}

#[test]
fn a_lake_touching_the_window_edge_is_filled_to_it() {
    let mut parent = Parent::with_road(Vec::new());
    for r in 0..20 {
        for c in 0..20 {
            parent.water.set(r, c, 3.0);
        }
    }
    let world = ran(&parent, "", 1);
    let water = world.u8("water").unwrap();
    assert_eq!(water.get(0, 0), 3);
    assert_eq!(water.get(10, 0), 3);
    assert_eq!(water.get(0, 10), 3);
    assert_eq!(water.get(10, 10), 3);
    assert_eq!(water.get(40, 40), 0);
}

#[test]
fn a_river_that_leaves_and_comes_back_is_two_pieces() {
    let parent = Parent::with_road(vec![river(
        "river-1",
        &[[20.0, 40.0], [20.0, -30.0], [60.0, -30.0], [60.0, 40.0]],
        &[6.0; 4],
        &[1.0; 4],
    )]);
    let world = ran(&parent, "", 1);
    let rivers = &world.value::<Rivers>("rivers").unwrap().rivers;
    assert_eq!(rivers.len(), 2);
    assert_eq!(rivers[0].line.len(), 2);
    assert_eq!(rivers[1].line.len(), 2);
    assert_eq!((rivers[0].line[1].x, rivers[0].line[1].y), (20 * 16, 0));
    assert_eq!((rivers[1].line[0].x, rivers[1].line[0].y), (60 * 16, 0));
    for piece in rivers {
        assert_eq!(piece.width_m.len(), piece.line.len());
        assert_eq!(piece.discharge_m3s.len(), piece.line.len());
    }
}

#[test]
fn a_spur_through_an_edge_vertex_gives_its_enter_and_its_leave() {
    // In at (0, 40), across the window, back to (0, 40) and out again.
    let parent = Parent::new(vec![road(
        "trail-1",
        "trail",
        &[
            [-20.0, 30.0],
            [0.0, 40.0],
            [96.0, 40.0],
            [0.0, 40.0],
            [-20.0, 50.0],
        ],
    )]);
    let world = ran(&parent, "", 1);
    let entries = &entries(&world).entries;
    assert_eq!(entries.len(), 2, "{entries:?}");
    for e in entries {
        assert_eq!((e.at.x, e.at.y), (0, 40 * 16));
    }
}

#[test]
fn a_road_that_leaves_and_comes_back_through_one_point_gives_no_entry() {
    let parent = Parent::new(vec![
        // Through a vertex on the edge.
        road(
            "trail-1",
            "trail",
            &[
                [50.0, 40.0],
                [0.0, 40.0],
                [-20.0, 40.0],
                [0.0, 40.0],
                [50.0, 40.0],
            ],
        ),
        // Through the edge itself, from a vertex inside.
        road(
            "track-1",
            "track",
            &[[10.0, 90.0], [-10.0, 90.0], [10.0, 90.0]],
        ),
    ]);
    let world = ran(&parent, "", 1);
    assert_eq!(entries(&world).entries.len(), 0);
}

#[test]
fn a_segment_grazing_a_corner_gives_no_entry() {
    let parent = Parent::new(vec![road(
        "trail-1",
        "trail",
        &[[-10.0, 10.0], [10.0, -10.0]],
    )]);
    let world = ran(&parent, "", 1);
    assert_eq!(entries(&world).entries.len(), 0);
}

#[test]
fn a_duplicate_vertex_in_a_touch_gives_no_entry() {
    let parent = Parent::new(vec![road(
        "trail-1",
        "trail",
        &[[-20.0, 30.0], [0.0, 40.0], [0.0, 40.0], [-20.0, 50.0]],
    )]);
    let world = ran(&parent, "", 1);
    assert_eq!(entries(&world).entries.len(), 0);
}

// A road that ends on the corner from outside is a piece of no length: no entry.
#[test]
fn a_road_ending_on_the_corner_from_outside_gives_no_entry() {
    let parent = Parent::new(vec![road(
        "trail-1",
        "trail",
        &[[-20.0, -20.0], [0.0, 0.0]],
    )]);
    let world = ran(&parent, "", 1);
    assert_eq!(entries(&world).entries.len(), 0);
}
