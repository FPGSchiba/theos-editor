//! Tests of the landmark rules and the drops of `buildings` on the synthetic planned town:
//! the mill by a river, the keep inside a wall, the inn by an entry, steep ground, and a landmark
//! whose merged plot takes no footprint. Everything here is synthetic.

use super::Buildings;
use super::plots::middle;
use super::tests::{features, item, organic, parcels, plan, planned, warnings};
use crate::features::{FeatureHandle, Prop};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, Polygon, point_m};
use crate::kernels::geometry::raster::cells_of;
use crate::kernels::num::to_f64;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::test_support::{lattice, run, run_report};
use crate::stages::settlement::values::{
    Centre, Entries, Parcel, ParcelUse, RiverLine, Rivers, Wall,
};
use crate::world::{Layer, World};

/// The index of the parcel of the landmark of type `ty`: its building's parcel, or its own.
fn landmark_parcel(world: &World, ty: &str) -> usize {
    let all = features(world);
    let landmark = all
        .iter()
        .find(|f| f.kind == "landmark" && f.ty == ty)
        .unwrap_or_else(|| panic!("no {ty} in {:?}", plan(world).absent));
    match landmark.props.get("building") {
        Some(Prop::Ref(FeatureHandle(h))) => item(&all[*h as usize], "parcel").unwrap(),
        _ => item(landmark, "parcel").unwrap(),
    }
}

fn dist2(a: Point, b: Point) -> i128 {
    let (dx, dy) = (
        i128::from(a.x) - i128::from(b.x),
        i128::from(a.y) - i128::from(b.y),
    );
    dx * dx + dy * dy
}

/// The house plots of `world` facing a main street.
fn main_street_houses(world: &World) -> Vec<Parcel> {
    let graph = world.value::<StreetGraph>("street_graph").unwrap();
    let main: Vec<u32> = graph
        .edges
        .iter()
        .filter(|e| e.class == StreetClass::MainStreet)
        .map(|e| e.id)
        .collect();
    parcels(world)
        .iter()
        .filter(|q| q.use_ == ParcelUse::House && q.street.is_some_and(|s| main.contains(&s)))
        .cloned()
        .collect()
}

#[test]
fn a_mill_by_a_river_takes_the_nearest_plot() {
    let mut world = planned();
    let houses: Vec<Parcel> = parcels(&world)
        .iter()
        .filter(|q| q.use_ == ParcelUse::House)
        .cloned()
        .collect();
    let target = houses[houses.len() / 2].clone();
    let at = middle(&target.polygon).unwrap();
    let river = RiverLine {
        line: vec![at, Point::new(at.x + 1, at.y)],
        width_m: vec![2.0, 2.0],
        discharge_m3s: vec![5.0, 5.0],
    };
    world
        .insert(
            "rivers",
            Layer::Value(Box::new(Rivers {
                rivers: vec![river],
            })),
        )
        .unwrap();
    run(
        &Buildings,
        &mut world,
        "landmarks = [{ type = \"mill\" }]\nmill_q = 2.0\nlandmark_area_m2 = { mill = 0.0 }",
    )
    .unwrap();
    let k = landmark_parcel(&world, "mill");
    assert_eq!(parcels(&world)[k].polygon, target.polygon);
    assert_eq!(parcels(&world)[k].use_, ParcelUse::Landmark);
    assert_eq!(plan(&world).absent, Vec::new());
}

#[test]
fn a_river_below_mill_q_gets_no_mill() {
    let mut world = planned();
    let at = lattice(200.0, 200.0);
    let river = RiverLine {
        line: vec![at, Point::new(at.x + 16, at.y)],
        width_m: vec![2.0, 2.0],
        discharge_m3s: vec![0.5, 0.5],
    };
    world
        .insert(
            "rivers",
            Layer::Value(Box::new(Rivers {
                rivers: vec![river],
            })),
        )
        .unwrap();
    run(&Buildings, &mut world, "landmarks = [{ type = \"mill\" }]").unwrap();
    let absent = &plan(&world).absent;
    assert_eq!(absent.len(), 1);
    assert!(absent[0].reason.contains("mill_q"), "{}", absent[0].reason);
}

#[test]
fn steep_ground_leaves_yards() {
    let mut world = planned();
    let frame = *world.frame();
    let before = parcels(&world).to_vec();
    // Flat west of column 50, then rising 2 m per metre (slope 2 > max_slope 0.3).
    let mut height = Grid::filled(frame.rows, frame.cols, 100.0);
    for r in 0..frame.rows {
        for c in 50..frame.cols {
            height.set(r, c, 100.0 + 2.0 * 4.0 * to_f64(c - 49));
        }
    }
    world.insert("height", Layer::F64(height)).unwrap();
    run(&Buildings, &mut world, "").unwrap();
    let after = parcels(&world);
    let east = |q: &Parcel| middle(&q.polygon).is_some_and(|m| point_m(m)[0] > 52.0 * 4.0);
    let mut turned = 0;
    for (b, a) in before.iter().zip(after) {
        if b.use_ == ParcelUse::House && east(b) {
            assert_eq!(a.use_, ParcelUse::Yard, "{:?}", middle(&b.polygon));
            turned += 1;
        }
    }
    assert!(turned >= 5, "{turned}");
    // The west keeps its houses, none on the slope.
    let built = super::tests::buildings(&world);
    assert!(built.len() >= 10);
    for (footprint, _) in &built {
        for i in cells_of(footprint, &frame) {
            assert!(i % frame.cols < 50, "cell {i}");
        }
    }
}

/// A square wall ring of half side `half_m` around the centre of `world`.
fn wall_around(world: &World, half_m: f64) -> Wall {
    let c = point_m(world.value::<Centre>("centre").unwrap().at);
    let ring = vec![
        lattice(c[0] - half_m, c[1] - half_m),
        lattice(c[0] + half_m, c[1] - half_m),
        lattice(c[0] + half_m, c[1] + half_m),
        lattice(c[0] - half_m, c[1] + half_m),
    ];
    Wall {
        ring,
        band: Polygon {
            outer: Vec::new(),
            holes: Vec::new(),
        },
        thickness_m: 2.0,
        height_m: 6.0,
        gates: Vec::new(),
        towers: Vec::new(),
    }
}

#[test]
fn the_keep_takes_the_dominant_plot_inside_the_wall() {
    let mut world = planned();
    let frame = *world.frame();
    let wall = wall_around(&world, 100.0);
    let centre = world.value::<Centre>("centre").unwrap().at;
    // A hill on a house plot inside the wall, some 50 m from the centre.
    let target = parcels(&world)
        .iter()
        .filter(|q| q.use_ == ParcelUse::House)
        .min_by_key(|q| {
            let d = dist2(middle(&q.polygon).unwrap(), centre);
            (d - (50 * 16) * (50 * 16)).abs()
        })
        .unwrap()
        .clone();
    let top = point_m(middle(&target.polygon).unwrap());
    let mut height = Grid::filled(frame.rows, frame.cols, 100.0);
    for r in 0..frame.rows {
        for c in 0..frame.cols {
            let (x, y) = ((to_f64(c) + 0.5) * 4.0, (to_f64(r) + 0.5) * 4.0);
            let d2 = (x - top[0]) * (x - top[0]) + (y - top[1]) * (y - top[1]);
            height.set(r, c, 100.0 + 20.0 * libm::exp(-d2 / (2.0 * 12.0 * 12.0)));
        }
    }
    world.insert("height", Layer::F64(height)).unwrap();
    world.insert("wall", Layer::Value(Box::new(wall))).unwrap();
    run(
        &Buildings,
        &mut world,
        "landmarks = [{ type = \"keep\" }]\nmax_slope = 10.0\nlandmark_area_m2 = { keep = 0.0 }",
    )
    .unwrap();
    let k = landmark_parcel(&world, "keep");
    assert_eq!(parcels(&world)[k].polygon, target.polygon);
}

#[test]
fn a_keep_without_a_wall_is_absent() {
    let mut world = planned();
    let report = run_report(&Buildings, &mut world, "landmarks = [{ type = \"keep\" }]").unwrap();
    assert!(plan(&world).absent[0].reason.contains("wall"));
    assert!(warnings(&report)[0].contains("keep"));
}

#[test]
fn the_inn_takes_the_main_street_plot_nearest_an_entry() {
    let mut world = planned();
    let entries: Vec<Point> = world
        .value::<Entries>("entries")
        .unwrap()
        .entries
        .iter()
        .map(|e| e.at)
        .collect();
    let expected = main_street_houses(&world)
        .into_iter()
        .min_by_key(|q| {
            let m = middle(&q.polygon).unwrap();
            entries.iter().map(|&e| dist2(m, e)).min().unwrap()
        })
        .unwrap();
    run(
        &Buildings,
        &mut world,
        "landmarks = [{ type = \"inn\" }]\nlandmark_area_m2 = { inn = 0.0 }",
    )
    .unwrap();
    let k = landmark_parcel(&world, "inn");
    assert_eq!(parcels(&world)[k].polygon, expected.polygon);
}

// A merged landmark plot that takes no footprint does not count as placed: the landmark is
// absent ("no footprint fits") and its plots go back to houses (here yards, as they are wet).
#[test]
fn a_landmark_without_a_footprint_is_absent_and_its_plots_return() {
    // The organic town: its organic streets keep dry houses when the main-street plots are wet.
    let mut world = organic();
    let frame = *world.frame();
    let before = parcels(&world).to_vec();
    let wet = main_street_houses(&world);
    let mut water = world.u8("water").unwrap().clone();
    for q in &wet {
        for i in cells_of(&q.polygon, &frame) {
            water.as_mut_slice()[i] = 1;
        }
    }
    world.insert("water", Layer::U8(water)).unwrap();
    let report = run_report(
        &Buildings,
        &mut world,
        "landmarks = [{ type = \"smithy\", required = true }]\n\
         landmark_area_m2 = { smithy = 400.0 }",
    )
    .unwrap();
    let absent = &plan(&world).absent;
    assert_eq!(absent.len(), 1);
    assert_eq!(absent[0].ty, "smithy");
    assert!(
        absent[0].reason.contains("no footprint fits"),
        "{}",
        absent[0].reason
    );
    assert!(warnings(&report)[0].contains("no footprint fits"));
    let after = parcels(&world);
    assert_eq!(after.len(), before.len());
    assert!(after.iter().all(|q| q.use_ != ParcelUse::Landmark));
    for q in &wet {
        let now = after.iter().find(|a| a.polygon == q.polygon).unwrap();
        assert_eq!(now.use_, ParcelUse::Yard);
    }
    assert!(features(&world).iter().all(|f| f.kind != "landmark"));
}
