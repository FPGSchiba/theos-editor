//! Tests of `fields` on synthetic towns (everything here is synthetic).

use super::Fields;
use crate::grid::Grid;
use crate::kernels::distance::distance;
use crate::kernels::geometry::raster::cells_of;
use crate::stage::StageReport;
use crate::stages::settlement::blocks::Blocks;
use crate::stages::settlement::buildings::Buildings;
use crate::stages::settlement::graph::{StreetGraph, rasterise};
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::organic::OrganicStreets;
use crate::stages::settlement::parcels::Parcels as ParcelsStage;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, run, run_report};
use crate::stages::settlement::values::{ParcelUse, Parcels};
use crate::world::World;

/// An organic town in a 400 m window, built up to `buildings`.
fn built(town: &Town) -> World {
    let mut world = town.world();
    run(
        &SitePlan,
        &mut world,
        "zones = [{ name = \"core\", outer = { share = 1.0 } }]",
    )
    .unwrap();
    run(&MainStreets, &mut world, "").unwrap();
    run(&OrganicStreets, &mut world, "zone = \"core\"").unwrap();
    run(&Blocks, &mut world, "zones = [\"core\"]").unwrap();
    run(&ParcelsStage, &mut world, "").unwrap();
    run(&Buildings, &mut world, "").unwrap();
    world
}

fn flat() -> Town {
    Town::flat(100, 4.0, 100.0).entry([0.0, 190.0], "road", "road-w")
}

/// The window with water on its east margin.
fn town() -> World {
    built(&flat().water_where(1, |_, c| c >= 92))
}

fn fields(world: &World) -> &Grid<u8> {
    world.u8("fields").unwrap()
}

fn streets(world: &World) -> Grid<u8> {
    rasterise(
        world.value::<StreetGraph>("street_graph").unwrap(),
        world.frame(),
    )
}

fn typed(v: u8) -> bool {
    (1..=3).contains(&v)
}

#[test]
fn no_field_beyond_reach() {
    let mut world = town();
    let report: StageReport = run_report(&Fields, &mut world, "reach_m = 40.0").unwrap();
    let built = world.u8("buildings").unwrap().map(|v| v > 0);
    let (d, _) = distance(&built, world.frame().cell_m).unwrap();
    let mut near = 0;
    for (i, &v) in fields(&world).as_slice().iter().enumerate() {
        if typed(v) {
            assert!(d.as_slice()[i] < 40.0, "cell {i}: {} m", d.as_slice()[i]);
            near += 1;
        }
    }
    assert!(near > 0, "no land typed at all: {report:?}");
}

#[test]
fn water_and_streets_stay_0() {
    let mut world = town();
    run(&Fields, &mut world, "").unwrap();
    let f = fields(&world);
    let water = world.u8("water").unwrap();
    let buildings = world.u8("buildings").unwrap();
    let streets = streets(&world);
    assert!(water.as_slice().iter().any(|&w| w != 0));
    assert!(streets.as_slice().iter().any(|&s| s != 0));
    assert!(f.as_slice().iter().any(|&v| typed(v)));
    for i in 0..f.len() {
        if water.as_slice()[i] != 0 || streets.as_slice()[i] != 0 || buildings.as_slice()[i] != 0 {
            assert_eq!(f.as_slice()[i], 0, "cell {i}");
        }
    }
}

#[test]
fn parcels_set_garden_yard_open_and_plaza() {
    let mut world = town();
    run(&Fields, &mut world, "").unwrap();
    let f = fields(&world);
    let water = world.u8("water").unwrap();
    let buildings = world.u8("buildings").unwrap();
    let streets = streets(&world);
    let frame = *world.frame();
    // Every code a cell may take: the uses of the parcels that cover it (a border cell is
    // covered by two).
    let mut allowed: Vec<Vec<u8>> = vec![Vec::new(); f.len()];
    for parcel in &world.value::<Parcels>("parcels").unwrap().parcels {
        let want = match parcel.use_ {
            ParcelUse::Garden => 4,
            ParcelUse::Yard => 5,
            ParcelUse::Open => 6,
            ParcelUse::Plaza => 7,
            ParcelUse::House | ParcelUse::Landmark => 0,
        };
        for i in cells_of(&parcel.polygon, &frame) {
            allowed[i].push(want);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for (i, codes) in allowed.iter().enumerate() {
        if codes.is_empty() {
            continue;
        }
        let free =
            water.as_slice()[i] == 0 && streets.as_slice()[i] == 0 && buildings.as_slice()[i] == 0;
        let got = f.as_slice()[i];
        if free && codes.iter().any(|&c| c != 0) {
            assert!(codes.contains(&got), "cell {i}: {got} not in {codes:?}");
            seen.insert(got);
        } else {
            // A cell of house plots only, or one that is not free: no field either.
            assert!(!typed(got), "cell {i}: {got}");
        }
    }
    assert!(seen.contains(&7), "no plaza cell: {seen:?}");
    assert!(seen.len() >= 2, "{seen:?}");
}

#[test]
fn the_same_seed_gives_the_same_fields() {
    let (mut a, mut b) = (town(), town());
    run(&Fields, &mut a, "").unwrap();
    run(&Fields, &mut b, "").unwrap();
    assert_eq!(fields(&a), fields(&b));
}

#[test]
fn steep_ground_carries_no_field() {
    let mut town = flat();
    for r in 0..town.frame.rows {
        for c in 85..town.frame.cols {
            town.height
                .set(r, c, 100.0 + 50.0 * crate::kernels::num::to_f64(c - 85));
        }
    }
    let mut world = built(&town);
    run(&Fields, &mut world, "").unwrap();
    let slope = crate::kernels::diff::slope(world.f64("height").unwrap(), world.frame().cell_m);
    let mut painted = 0;
    for (i, &v) in fields(&world).as_slice().iter().enumerate() {
        if typed(v) {
            assert!(slope.as_slice()[i] < 0.3, "cell {i}");
            painted += 1;
        }
    }
    assert!(painted > 0);
}

#[test]
fn bad_parameters_are_refused() {
    let registry = crate::stage::Registry::builtin();
    let stage = registry.get("fields").unwrap();
    for text in ["parcel_m = 1.0", "reach_m = 0.0", "orchard_share = 1.5"] {
        assert!(
            stage.params(&toml::from_str(text).unwrap()).is_err(),
            "{text}"
        );
    }
}
