//! Tests of `site_terrain` on a 64 x 64 window of 3 m cells (192 m); synthetic.

use super::SiteTerrain;
use crate::child::ClassFrameValue;
use crate::kernels::geometry::lattice::{Point, snap};
use crate::progress::{CancelToken, Progress};
use crate::stage::{ParamError, Stage, StageContext, StageError, StageParams};
use crate::stages::settlement::class::ClassFrame;
use crate::stages::settlement::values::{Entries, Rivers, SettlementClass, Site};
use crate::world::{Layer, MapFrame, World};

const N: usize = 64;
const CELL: f64 = 3.0;
const SIZE: f64 = 192.0;

/// The parameters every test needs: a class and one entry on the west edge.
const BASE: &str = "class = \"town\"\nentries = [{ at = [0.0, 0.5], class = \"main\" }]\n";

fn world() -> World {
    let mut world = World::new(MapFrame {
        rows: N,
        cols: N,
        cell_m: CELL,
    });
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

fn parse(params: &str) -> Result<Box<dyn StageParams>, ParamError> {
    let table: toml::Table = toml::from_str(params).unwrap();
    Stage::params(&SiteTerrain, &table)
}

fn run(world: &mut World, params: &str, seed: u64) -> Result<(), StageError> {
    let stage = SiteTerrain;
    let params = parse(params).unwrap();
    let mut sink = |_: &Progress| {};
    let mut ctx = StageContext::new(
        world,
        &stage,
        params.as_ref(),
        "site_terrain#0",
        seed,
        &CancelToken::new(),
        &mut sink,
    );
    Stage::run(&stage, &mut ctx, params.as_ref())?;
    ctx.finish()
}

fn ran(params: &str, seed: u64) -> World {
    let mut world = world();
    run(&mut world, &format!("{BASE}{params}"), seed).unwrap();
    world
}

#[test]
fn an_entry_off_the_edge_is_refused() {
    let err = parse("class = \"town\"\nentries = [{ at = [0.5, 0.5], class = \"main\" }]")
        .unwrap_err()
        .to_string();
    assert!(err.contains("entries[0]"), "{err}");
    let second = parse(
        "class = \"town\"\nentries = [{ at = [0.0, 0.5], class = \"main\" }, \
         { at = [1.5, 0.5], class = \"main\" }]",
    )
    .unwrap_err()
    .to_string();
    assert!(second.contains("entries[1]"), "{second}");
}

#[test]
fn a_class_and_at_least_one_entry_are_required() {
    let no_class = parse("entries = [{ at = [0.0, 0.5], class = \"main\" }]")
        .unwrap_err()
        .to_string();
    assert!(no_class.contains("class"), "{no_class}");
    let none = parse("class = \"town\"").unwrap_err().to_string();
    assert!(none.contains("entries"), "{none}");
    let unknown =
        parse("class = \"metropolis\"\nentries = [{ at = [0.0, 0.5], class = \"main\" }]")
            .unwrap_err()
            .to_string();
    assert!(unknown.contains("metropolis"), "{unknown}");
}

#[test]
fn the_tilted_plane_has_the_given_slope() {
    let world = ran("tilt = [0.1, -0.05]\nrelief_m = 0.0", 1);
    let height = world.f64("height").unwrap();
    for (r, c) in [(0, 0), (10, 20), (40, 5), (62, 62)] {
        let east = height.get(r, c + 1) - height.get(r, c);
        let south = height.get(r + 1, c) - height.get(r, c);
        assert!((east - 0.1 * CELL).abs() < 1e-9, "east {east}");
        assert!((south + 0.05 * CELL).abs() < 1e-9, "south {south}");
    }
}

#[test]
fn the_relief_has_the_given_deviation_and_follows_the_seed() {
    let a = ran("relief_m = 1.5", 1);
    let b = ran("relief_m = 1.5", 2);
    assert_ne!(
        a.f64("height").unwrap().as_slice(),
        b.f64("height").unwrap().as_slice()
    );
    assert_eq!(
        a.f64("height").unwrap().as_slice(),
        ran("relief_m = 1.5", 1).f64("height").unwrap().as_slice()
    );
    let h = a.f64("height").unwrap().as_slice();
    let n = f64::from(u16::try_from(h.len()).unwrap());
    let mean = h.iter().sum::<f64>() / n;
    let sd = (h.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n).sqrt();
    assert!((sd - 1.5).abs() < 1e-9, "{sd}");
}

#[test]
fn the_river_is_drawn_at_its_width() {
    let world = ran(
        "[river]\npath = [[0.0, 0.5], [1.0, 0.5]]\nwidth_m = 12.0\ndischarge_m3s = 5.0",
        1,
    );
    let water = world.u8("water").unwrap();
    for c in [0, 10, 31, 63] {
        let marked: Vec<u8> = (0..N)
            .map(|r| water.get(r, c))
            .filter(|&v| v != 0)
            .collect();
        assert_eq!(marked.len(), 4, "12 m is four cells of 3 m at column {c}");
        assert!(marked.iter().all(|&v| v == 2), "a river, not a stream");
    }
    let rivers = world.value::<Rivers>("rivers").unwrap();
    assert_eq!(rivers.rivers.len(), 1);
    let line = &rivers.rivers[0];
    assert_eq!(line.line.len(), 2);
    assert_eq!(line.width_m, [12.0, 12.0]);
    assert_eq!(line.discharge_m3s, [5.0, 5.0]);
}

#[test]
fn a_small_discharge_is_a_stream_and_the_threshold_is_a_parameter() {
    let path = "[river]\npath = [[0.0, 0.5], [1.0, 0.5]]\nwidth_m = 6.0\ndischarge_m3s = 1.0";
    let top = |w: &World| w.u8("water").unwrap().as_slice().iter().copied().max();
    assert_eq!(top(&ran(path, 1)), Some(1));
    // `big_river_q` is a top-level key, so it goes before the `[river]` table.
    assert_eq!(top(&ran(&format!("big_river_q = 0.5\n{path}"), 1)), Some(2));
}

#[test]
fn a_river_path_outside_the_frame_is_refused() {
    let err = parse(&format!(
        "{BASE}[river]\npath = [[0.0, 0.5], [1.5, 0.5]]\nwidth_m = 6.0\ndischarge_m3s = 1.0"
    ))
    .unwrap_err()
    .to_string();
    assert!(err.contains("river.path[1]"), "{err}");
}

#[test]
fn no_river_leaves_the_water_dry_and_the_rivers_empty() {
    let world = ran("", 1);
    assert!(
        world
            .u8("water")
            .unwrap()
            .as_slice()
            .iter()
            .all(|&v| v == 0)
    );
    assert_eq!(world.value::<Rivers>("rivers").unwrap().rivers, Vec::new());
}

#[test]
fn site_lies_at_the_frame_centre() {
    let world = ran("population = 900\nname = \"Testby\"", 1);
    let site = world.value::<Site>("site").unwrap();
    let middle = snap(SIZE / 2.0).unwrap();
    assert_eq!(site.at, Point::new(middle, middle));
    assert_eq!(site.class, SettlementClass::Town);
    assert_eq!(site.name, "Testby");
    assert_eq!(site.population, Some(900));
    assert!((site.r_built_m - 40.0).abs() < f64::EPSILON);
    assert_eq!(site.feature, None);
}

#[test]
fn the_entries_sit_on_their_edges_with_the_step_inwards() {
    let params = "class = \"town\"\nentries = [{ at = [0.0, 0.5], class = \"main\" }, \
        { at = [1.0, 0.25], class = \"track\" }, { at = [0.5, 0.0], class = \"main\" }, \
        { at = [0.75, 1.0], class = \"main\" }]";
    let mut w = world();
    run(&mut w, params, 1).unwrap();
    let entries = &w.value::<Entries>("entries").unwrap().entries;
    let got: Vec<(i32, i32, &str, [i32; 2])> = entries
        .iter()
        .map(|e| (e.at.x, e.at.y, e.class.as_str(), e.inward))
        .collect();
    let far = snap(SIZE).unwrap();
    let at = |f: f64| snap(f * SIZE).unwrap();
    assert_eq!(
        got,
        [
            (0, at(0.5), "main", [1, 0]),
            (far, at(0.25), "track", [-1, 0]),
            (at(0.5), 0, "main", [0, 1]),
            (at(0.75), far, "main", [0, -1]),
        ]
    );
    assert!(entries.iter().all(|e| e.road.is_none()));
}

#[test]
fn a_missing_name_is_generated_from_the_seed() {
    let name = |seed| ran("", seed).value::<Site>("site").unwrap().name.clone();
    assert_ne!(name(1), "");
    assert_eq!(name(1), name(1));
}
