//! Tests of `buildings` on hand-made parcels, on synthetic towns and (slow) on the town of the
//! `fixture-small` parent. Everything here is synthetic.

use std::collections::BTreeSet;

use super::footprints::{Shape, footprint};
use super::{Buildings, BuildingsParams};
use crate::features::{Feature, FeatureSet, Geometry, Prop};
use crate::kernels::geometry::lattice::{Point, Polygon, snap, twice_area};
use crate::kernels::geometry::overlay;
use crate::kernels::geometry::raster::cells_of;
use crate::stage::{Severity, StageReport};
use crate::stages::settlement::blocks::Blocks as BlocksStage;
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::organic::OrganicStreets;
use crate::stages::settlement::parcels::Parcels as ParcelsStage;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, run, run_report};
use crate::stages::settlement::values::{LandmarkPlan, Parcel, ParcelUse, Parcels};
use crate::world::{Layer, MapFrame, World};

/// market-town's landmarks (spec §5.16): all but `well` and `mill` required.
const MARKET_TOWN: &str = "landmarks = [\
    { type = \"market\", required = true }, { type = \"well\" }, \
    { type = \"shrine\", required = true }, { type = \"inn\", required = true }, \
    { type = \"smithy\", required = true }, { type = \"guardhouse\", required = true }, \
    { type = \"granary\", required = true }, { type = \"mill\" }]";

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon {
    Polygon {
        outer: vec![
            lattice(x0, y0),
            lattice(x1, y0),
            lattice(x1, y1),
            lattice(x0, y1),
        ],
        holes: Vec::new(),
    }
}

fn twice_area_of(polygons: &[Polygon]) -> i128 {
    polygons
        .iter()
        .map(|p| twice_area(&p.outer) + p.holes.iter().map(|h| twice_area(h)).sum::<i128>())
        .sum()
}

/// A planned town: three roads meet at the centre; its blocks and parcels.
pub(super) fn planned() -> World {
    let town = Town::flat(100, 4.0, 180.0)
        .entry([0.0, 190.0], "road", "road-w")
        .entry([400.0, 214.0], "road", "road-e")
        .entry([206.0, 0.0], "track", "road-n");
    let mut world = town.world();
    run(&SitePlan, &mut world, "").unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    run(&BlocksStage, &mut world, "").unwrap();
    run(&ParcelsStage, &mut world, "").unwrap();
    world
}

/// An organic town: one road, organic streets; its blocks and parcels.
pub(super) fn organic() -> World {
    let town = Town::flat(100, 4.0, 180.0).entry([0.0, 190.0], "road", "road-w");
    let mut world = town.world();
    run(&SitePlan, &mut world, "").unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    run(&OrganicStreets, &mut world, "").unwrap();
    run(&BlocksStage, &mut world, "").unwrap();
    run(&ParcelsStage, &mut world, "").unwrap();
    world
}

pub(super) fn parcels(world: &World) -> &[Parcel] {
    &world.value::<Parcels>("parcels").unwrap().parcels
}

pub(super) fn features(world: &World) -> Vec<Feature> {
    world
        .value::<FeatureSet>("features")
        .unwrap()
        .iter()
        .map(|(_, f)| f.clone())
        .collect()
}

pub(super) fn plan(world: &World) -> &LandmarkPlan {
    world.value::<LandmarkPlan>("landmark_plan").unwrap()
}

/// The lattice polygon of a feature's polygon geometry (metres are exact sixteenths).
fn polygon_of(feature: &Feature) -> Polygon {
    let Geometry::Polygon(rings) = &feature.geometry else {
        panic!("not a polygon: {feature:?}");
    };
    // Rings are closed (the first point repeated at the end), as GeoJSON writes them.
    let ring = |r: &Vec<[f64; 2]>| {
        assert_eq!(r.first(), r.last());
        r[..r.len() - 1]
            .iter()
            .map(|p| Point::new(snap(p[0]).unwrap(), snap(p[1]).unwrap()))
            .collect::<Vec<_>>()
    };
    Polygon {
        outer: ring(&rings[0]),
        holes: rings[1..].iter().map(ring).collect(),
    }
}

pub(super) fn item(feature: &Feature, key: &str) -> Option<usize> {
    match feature.props.get(key) {
        Some(Prop::Item { list, index }) => {
            assert_eq!(*list, "parcels");
            Some(*index as usize)
        }
        _ => None,
    }
}

/// The buildings of `world` as (footprint, parcel index).
pub(super) fn buildings(world: &World) -> Vec<(Polygon, usize)> {
    features(world)
        .iter()
        .filter(|f| f.kind == "building")
        .map(|f| {
            (
                polygon_of(f),
                item(f, "parcel").expect("a building names its parcel"),
            )
        })
        .collect()
}

/// `building_overlap_cells` and `buildings_on_street` of spec §5.13 on `world`'s raster.
fn defects(world: &World, footprints: &[Polygon]) -> (usize, usize) {
    let frame = *world.frame();
    let streets = world.u8("streets").unwrap();
    let mut covered = vec![0_u32; frame.rows * frame.cols];
    let mut on_street = 0;
    for footprint in footprints {
        let cells = cells_of(footprint, &frame);
        for &i in &cells {
            covered[i] += 1;
        }
        if cells.iter().any(|&i| streets.as_slice()[i] != 0) {
            on_street += 1;
        }
    }
    (covered.iter().filter(|&&n| n > 1).count(), on_street)
}

/// Checks that each building lies in its parcel and that no building covers a street cell or
/// a cell of another building.
fn assert_clean(world: &World) {
    let parcels = parcels(world);
    let found = buildings(world);
    assert!(found.len() >= 10, "{} buildings", found.len());
    for (footprint, k) in &found {
        let outside = overlay::difference(
            std::slice::from_ref(footprint),
            std::slice::from_ref(&parcels[*k].polygon),
        );
        assert_eq!(
            twice_area_of(&outside),
            0,
            "{footprint:?} leaves parcel {k}"
        );
        assert!(
            matches!(parcels[*k].use_, ParcelUse::House | ParcelUse::Landmark),
            "{:?}",
            parcels[*k].use_
        );
    }
    let footprints: Vec<Polygon> = found.into_iter().map(|(f, _)| f).collect();
    assert_eq!(defects(world, &footprints), (0, 0));
    let mask = world.u8("buildings").unwrap();
    let marked: BTreeSet<usize> = footprints
        .iter()
        .flat_map(|f| cells_of(f, world.frame()))
        .collect();
    for (i, &v) in mask.as_slice().iter().enumerate() {
        assert_eq!(v != 0, marked.contains(&i), "cell {i}");
    }
}

#[test]
fn no_building_leaves_its_parcel_or_touches_a_street() {
    for mut world in [planned(), organic()] {
        run(&Buildings, &mut world, MARKET_TOWN).unwrap();
        assert_clean(&world);
    }
}

#[test]
fn neighbours_snap_into_rows() {
    // Two plots on a street along y = 50 (band to y = 54); their shared side leans 1.2 m east
    // over 30 m, within `snap_m` (1.5 m) of the frontage's end.
    let a = Polygon {
        outer: vec![
            lattice(0.0, 54.0),
            lattice(10.0, 54.0),
            lattice(11.2, 84.0),
            lattice(0.0, 84.0),
        ],
        holes: Vec::new(),
    };
    let b = Polygon {
        outer: vec![
            lattice(10.0, 54.0),
            lattice(20.0, 54.0),
            lattice(20.0, 84.0),
            lattice(11.2, 84.0),
        ],
        holes: Vec::new(),
    };
    let params = BuildingsParams::default();
    let shape = Shape::of(&params);
    let fa = footprint(&a, (lattice(0.0, 54.0), lattice(10.0, 54.0)), &shape).unwrap();
    let fb = footprint(&b, (lattice(10.0, 54.0), lattice(20.0, 54.0)), &shape).unwrap();
    // Each footprint fills its plot's band 12 m deep, set back 0.25 m: its sides follow the
    // plot's sides, so the two meet at the leaning side with only the two setbacks between.
    let band = rect(-100.0, 0.0, 100.0, 54.0 + params.building_depth_m);
    for (plot, found) in [(&a, &fa), (&b, &fb)] {
        let inset = overlay::offset(std::slice::from_ref(plot), -4).unwrap();
        let expected = overlay::intersection(&inset, std::slice::from_ref(&band));
        let diff = overlay::difference(&expected, std::slice::from_ref(found));
        // Less than 0.05 m² (twice the area in square units: 0.05 * 512).
        assert!(twice_area_of(&diff) < 26, "{diff:?}");
        assert_eq!(
            twice_area_of(&overlay::difference(std::slice::from_ref(found), &expected)),
            0
        );
    }
    // One row: both fronts on the same line, both backs on the same line.
    let ys = |p: &Polygon| {
        let ys: Vec<i32> = p.outer.iter().map(|q| q.y).collect();
        (*ys.iter().min().unwrap(), *ys.iter().max().unwrap())
    };
    assert_eq!(ys(&fa), ys(&fb));
    assert_eq!(ys(&fa).0, snap(54.25).unwrap());
}

#[test]
fn a_footprint_on_water_leaves_a_yard() {
    let mut world = planned();
    let frame = *world.frame();
    let all = parcels(&world).to_vec();
    let (k, wet) = all
        .iter()
        .enumerate()
        .find(|(_, q)| q.use_ == ParcelUse::House && cells_of(&q.polygon, &frame).len() >= 4)
        .map(|(k, q)| (k, q.polygon.clone()))
        .unwrap();
    let mut water = world.u8("water").unwrap().clone();
    for i in cells_of(&wet, &frame) {
        water.as_mut_slice()[i] = 1;
    }
    world.insert("water", Layer::U8(water)).unwrap();
    run(&Buildings, &mut world, "").unwrap();
    let after = parcels(&world);
    let index = after.iter().position(|q| q.polygon == wet).unwrap();
    assert_eq!(index, k);
    assert_eq!(after[index].use_, ParcelUse::Yard);
    assert!(buildings(&world).iter().all(|(_, p)| *p != index));
    // The other plots keep their houses.
    assert!(buildings(&world).len() >= 10);
}

#[test]
fn the_market_takes_the_square() {
    let mut world = planned();
    run(
        &Buildings,
        &mut world,
        "landmarks = [{ type = \"market\", required = true }]",
    )
    .unwrap();
    let plaza = parcels(&world)
        .iter()
        .position(|q| q.use_ == ParcelUse::Plaza)
        .unwrap();
    let markets: Vec<Feature> = features(&world)
        .into_iter()
        .filter(|f| f.kind == "landmark")
        .collect();
    assert_eq!(markets.len(), 1);
    assert_eq!(markets[0].ty, "market");
    assert_eq!(item(&markets[0], "parcel"), Some(plaza));
    assert!(matches!(markets[0].props.get("name"), Some(Prop::Text(n)) if !n.is_empty()));
    let at = markets[0].point_at().unwrap();
    let at = Point::new(snap(at[0]).unwrap(), snap(at[1]).unwrap());
    let square = &parcels(&world)[plaza].polygon;
    assert_ne!(
        crate::kernels::geometry::predicates::contains(square, at),
        crate::kernels::geometry::predicates::Containment::Outside
    );
    assert_eq!(plan(&world).required, ["market"]);
    assert_eq!(plan(&world).absent, Vec::new());
}

/// The warnings of `report`.
pub(super) fn warnings(report: &StageReport) -> Vec<String> {
    report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Warning)
        .map(|f| f.message.clone())
        .collect()
}

#[test]
fn a_mill_without_a_river_is_absent_with_its_reason() {
    let mut world = planned();
    let report = run_report(&Buildings, &mut world, "landmarks = [{ type = \"mill\" }]").unwrap();
    let plan = plan(&world);
    assert_eq!(plan.landmarks, ["mill"]);
    assert_eq!(plan.required, Vec::<String>::new());
    assert_eq!(plan.absent.len(), 1);
    assert_eq!(plan.absent[0].ty, "mill");
    assert!(
        plan.absent[0].reason.contains("river"),
        "{}",
        plan.absent[0].reason
    );
    assert_eq!(report.values["landmarks_absent"], 1.0);
    let warnings = warnings(&report);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("mill") && warnings[0].contains("river"),
        "{warnings:?}"
    );
    assert!(features(&world).iter().all(|f| f.kind != "landmark"));
}

// Review Focus 5: a landmark that cannot grow to its area.
#[test]
fn a_landmark_that_cannot_grow_is_absent_with_its_reason() {
    let mut world = planned();
    let before = parcels(&world).to_vec();
    let report = run_report(
        &Buildings,
        &mut world,
        "landmarks = [{ type = \"smithy\", required = true }]\n\
         landmark_area_m2 = { smithy = 1000000.0 }",
    )
    .unwrap();
    let plan = plan(&world);
    assert_eq!(plan.required, ["smithy"]);
    assert_eq!(plan.absent.len(), 1);
    assert_eq!(plan.absent[0].ty, "smithy");
    assert!(
        plan.absent[0].reason.contains("cannot grow") && plan.absent[0].reason.contains("1000000"),
        "{}",
        plan.absent[0].reason
    );
    let warnings = warnings(&report);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("smithy") && warnings[0].contains("cannot grow"));
    // No plot was merged or taken.
    let after = parcels(&world);
    assert_eq!(after.len(), before.len());
    assert!(after.iter().all(|q| q.use_ != ParcelUse::Landmark));
    assert!(features(&world).iter().all(|f| f.kind != "landmark"));
}

#[test]
fn a_landmark_grows_along_its_street() {
    let mut world = planned();
    let before = parcels(&world).to_vec();
    run(
        &Buildings,
        &mut world,
        "landmarks = [{ type = \"smithy\" }]\nlandmark_area_m2 = { smithy = 400.0 }",
    )
    .unwrap();
    let after = parcels(&world);
    let merged: Vec<&Parcel> = after
        .iter()
        .filter(|q| q.use_ == ParcelUse::Landmark)
        .collect();
    assert_eq!(merged.len(), 1);
    let area2 = twice_area_of(std::slice::from_ref(&merged[0].polygon));
    assert!(area2 >= 400 * 512, "{area2}");
    // It was made of several house plots of one street and one block.
    assert!(after.len() < before.len());
    let members: Vec<&Parcel> = before.iter().filter(|q| !after.contains(q)).collect();
    assert!(members.len() >= 2);
    assert!(members.iter().all(|q| q.use_ == ParcelUse::House
        && q.street == merged[0].street
        && q.block == merged[0].block));
    let smithy = features(&world)
        .into_iter()
        .find(|f| {
            f.kind == "building"
                && matches!(f.props.get("use"), Some(Prop::Text(u)) if u == "smithy")
        })
        .expect("the smithy's building");
    let k = item(&smithy, "parcel").unwrap();
    assert_eq!(after[k].use_, ParcelUse::Landmark);
    assert_eq!(plan(&world).absent, Vec::new());
}

#[test]
fn storeys_and_heights_follow_the_parameters() {
    let mut world = planned();
    run(
        &Buildings,
        &mut world,
        "storeys_max = 5\nstorey_m = 3.0\nroof_m = 2.0",
    )
    .unwrap();
    let mut seen = BTreeSet::new();
    for f in features(&world).iter().filter(|f| f.kind == "building") {
        let Some(Prop::Int(storeys)) = f.props.get("storeys") else {
            panic!("{f:?}");
        };
        assert!((1..=5).contains(storeys));
        assert_eq!(
            f.props.get("height_m"),
            Some(&Prop::Num(
                crate::kernels::num::to_f64_i64(*storeys) * 3.0 + 2.0
            ))
        );
        assert_eq!(f.props.get("use"), Some(&Prop::Text("house".to_owned())));
        seen.insert(*storeys);
    }
    // Taller near the centre, lower at the edge.
    assert!(seen.len() >= 2, "{seen:?}");
}

#[test]
fn a_town_without_buildings_fails() {
    let mut world = planned();
    let frame = *world.frame();
    world
        .insert(
            "water",
            Layer::U8(crate::grid::Grid::filled(frame.rows, frame.cols, 1)),
        )
        .unwrap();
    let err = run(&Buildings, &mut world, "").unwrap_err();
    assert!(err.to_string().contains("no building fits"), "{err}");
}

#[test]
fn the_stage_is_repeatable() {
    let mut one = planned();
    let mut two = planned();
    run(&Buildings, &mut one, MARKET_TOWN).unwrap();
    run(&Buildings, &mut two, MARKET_TOWN).unwrap();
    assert_eq!(parcels(&one), parcels(&two));
    assert_eq!(features(&one), features(&two));
    assert_eq!(one.u8("buildings"), two.u8("buildings"));
}

#[test]
fn an_unknown_landmark_type_is_refused() {
    use crate::stage::Stage;
    let table: toml::Table = toml::from_str("landmarks = [{ type = \"castle\" }]").unwrap();
    let err = Buildings.params(&table).unwrap_err();
    assert_eq!(err.parameter.as_deref(), Some("landmarks[0].type"), "{err}");
}

/// The recipe of the slow test: market-town's stages on the town of `fixture-small` seed 1.
pub(in crate::stages::settlement) const TOWN_RECIPE: &str = r#"id = "buildings-probe"
title = "Buildings probe (synthetic)"
kind = "settlement"
[inputs.feature]
type = "feature"
parent_types = ["town", "city"]
[[stage]]
id = "local_terrain"
[[stage]]
id = "site_plan"
zones = [{ name = "core", outer = { share = 0.7 } }, { name = "wall", outer = { share = 0.8 } }, { name = "outer" }]
[[stage]]
id = "main_streets"
[[stage]]
id = "wall"
zone = "wall"
[[stage]]
id = "planned_streets"
zone = "core"
[[stage]]
id = "organic_streets"
zone = "outer"
[[stage]]
id = "blocks"
[[stage]]
id = "parcels"
planned_zones = ["core"]
[[stage]]
id = "buildings"
landmarks = [
  { type = "market", required = true }, { type = "well" }, { type = "shrine", required = true },
  { type = "inn", required = true }, { type = "smithy", required = true },
  { type = "guardhouse", required = true }, { type = "granary", required = true },
  { type = "mill" },
]
"#;

/// The town of `fixture-small` seed 1 (`town-1`) built up to `buildings`, with the stage's
/// wall time in seconds.
fn town_1() -> (World, f64) {
    let (world, timing) = town_1_with(TOWN_RECIPE);
    (world, timing["buildings"])
}

/// The market-town-shaped recipe of the budget run: organic streets in the inner zone, planned
/// streets in the outer zone.
const BUDGET_RECIPE: &str = r#"id = "budget-probe"
title = "Settlement budget probe (synthetic)"
kind = "settlement"
[inputs.feature]
type = "feature"
parent_types = ["town", "city"]
[[stage]]
id = "local_terrain"
[[stage]]
id = "site_plan"
zones = [{ name = "core", outer = { share = 0.7 } }, { name = "wall", outer = { share = 0.8 } }, { name = "outer" }]
[[stage]]
id = "main_streets"
[[stage]]
id = "wall"
zone = "wall"
[[stage]]
id = "organic_streets"
zone = "core"
[[stage]]
id = "planned_streets"
zone = "outer"
[[stage]]
id = "blocks"
[[stage]]
id = "parcels"
planned_zones = ["outer"]
[[stage]]
id = "buildings"
landmarks = [
  { type = "market", required = true }, { type = "well" }, { type = "shrine", required = true },
  { type = "inn", required = true }, { type = "smithy", required = true },
  { type = "guardhouse", required = true }, { type = "granary", required = true },
  { type = "mill" },
]
[[stage]]
id = "fields"
"#;

/// Runs `recipe` on `town-1` of `fixture-small` seed 1; returns the world and per-stage seconds.
pub(in crate::stages::settlement) fn town_1_with(
    recipe: &str,
) -> (World, std::collections::BTreeMap<String, f64>) {
    use crate::child::ParentContext;
    use crate::progress::CancelToken;
    use crate::recipe::{Planning, RecipeOrigin, parse, plan};
    use crate::runner::{RunOptions, execute};
    use crate::stage::Registry;
    let dir = tempfile::tempdir().unwrap();
    let manifest = crate::run(
        &crate::RunRequest {
            recipe: "fixture-small".to_owned(),
            seed: 1,
            inputs: serde_json::Map::new(),
            from: None,
            notes: Vec::new(),
            options: RunOptions::default(),
        },
        &[],
        dir.path(),
        &mut |_| {},
        &CancelToken::new(),
    )
    .unwrap();
    let path = dir.path().join(&manifest.outputs["package"]);
    let types = ["town", "city"].map(str::to_owned);
    let parent = ParentContext::open(&path, "feature", "town-1", &types).unwrap();
    let loaded = parse(recipe, RecipeOrigin::Builtin).unwrap();
    let registry = Registry::builtin();
    let mut inputs = serde_json::Map::new();
    inputs.insert("feature".to_owned(), "town-1".into());
    let planned = plan(&loaded, &registry, &inputs, Planning::Child(&parent)).unwrap();
    let run = execute(
        &planned,
        1,
        &registry,
        &RunOptions::default(),
        Some(&parent),
        &mut |_| {},
        &CancelToken::new(),
    )
    .unwrap();
    let timing = run.timing_s.iter().map(|(k, v)| (k.clone(), *v)).collect();
    (run.world, timing)
}

#[test]
fn slow_town_1_buildings_keep_off_streets_and_each_other() {
    let (world, seconds) = town_1();
    let houses = buildings(&world).len();
    eprintln!(
        "town-1: {houses} buildings, buildings stage {seconds:.3} s, absent {:?}",
        plan(&world).absent
    );
    assert_clean(&world);
    let frame: MapFrame = *world.frame();
    assert_eq!((frame.rows, frame.cols), (400, 400));
}

/// Spec §7 budget: one 1,600 m town at 4 m (400 x 400) in under 10 s in release. Prints the
/// per-stage times; `settlement_metrics` is not part of the run yet.
///
/// The measure is the sum of the stage times: that is the settlement's own pipeline, while the
/// parent run (region map) is a different job and not part of the budget.
///
/// Debug builds do not assert the budget (they are several times slower) but still build the
/// town, check the frame and print the stage times. Budget check:
/// `cargo nextest run -p theos-maps --release --ignore-default-filter -E 'test(/slow_town_400/)'`
#[test]
fn slow_town_400_stays_within_the_speed_budget() {
    let start = std::time::Instant::now();
    let (world, timing) = town_1_with(BUDGET_RECIPE);
    let total = start.elapsed().as_secs_f64();
    for (stage, s) in &timing {
        eprintln!("budget stage {stage}: {s:.3} s");
    }
    let stages: f64 = timing.values().sum();
    eprintln!("budget total (stages) {stages:.3} s, wall incl. parent {total:.3} s");
    assert_eq!((world.frame().rows, world.frame().cols), (400, 400));
    if !cfg!(debug_assertions) {
        assert!(stages < 10.0, "settlement stages took {stages:.1} s");
    }
}
