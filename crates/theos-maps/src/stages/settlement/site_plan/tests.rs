//! Tests of `site_plan` on synthetic windows of 4 m cells (`test_support::Town`).

use super::SitePlan;
use crate::kernels::geometry::lattice::{point_m, twice_area};
use crate::stages::settlement::test_support::{Town, run};
use crate::stages::settlement::values::{Centre, Zones};
use crate::world::World;

const N: usize = 100;
const CELL: f64 = 4.0;
const R_BUILT: f64 = 330.0;

fn planned(town: &Town, params: &str) -> World {
    let mut world = town.world();
    run(&SitePlan, &mut world, params).unwrap();
    world
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

#[test]
fn the_centre_lies_within_0_35_r_built() {
    // Sloping ground (0.06, within a main street's grade) everywhere but a flat, watered corner
    // far from the site: the best cell of the window lies there, the centre must not.
    let mut town = Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "track", "road-1");
    for r in 0..N {
        for c in 0..N {
            let [x, y] = town.frame.centre_m(r, c);
            let corner = x > 320.0 && y > 320.0;
            town.height.set(r, c, if corner { 100.0 } else { 0.06 * x });
        }
    }
    let town = town.water_where(1, |r, c| r == 95 && c > 80);
    let world = planned(
        &town,
        "w_site = 0.1
max_slope = 0.1",
    );
    let centre = world.value::<Centre>("centre").unwrap();
    let at = point_m(centre.at);
    assert!(distance(at, town.site_m) <= 0.35 * R_BUILT, "{at:?}");
    // It is the best cell within the radius.
    let interest = world.f64("interest").unwrap();
    let best = interest.as_slice()[town.frame.index_at_m(at)];
    for r in 0..N {
        for c in 0..N {
            if distance(town.frame.centre_m(r, c), town.site_m) <= 0.35 * R_BUILT {
                assert!(interest.get(r, c) <= best, "({r}, {c})");
            }
        }
    }
    // And the corner is better still, so the radius decided.
    assert!(interest.get(90, 90) > best);
}

#[test]
fn a_site_on_an_island_fails_naming_the_site() {
    // A river 160 m wide around a small island at the site: wider than the longest bridge.
    let site = [200.0, 200.0];
    let frame = Town::flat(N, CELL, R_BUILT).frame;
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 20.0], "track", "road-1")
        .water_where(2, |r, c| {
            let d = distance(frame.centre_m(r, c), site);
            d > 12.0 && d < 172.0
        });
    let mut world = town.world();
    let err = run(&SitePlan, &mut world, "").unwrap_err().to_string();
    assert!(err.contains("Testford") && err.contains("town-9"), "{err}");
    // With bridges long enough the island is reached.
    let mut world = town.world();
    run(&SitePlan, &mut world, "bridge_max_m = 400.0").unwrap();
}

#[test]
fn a_town_without_entries_still_gets_a_centre() {
    let town = Town::flat(N, CELL, R_BUILT);
    let world = planned(&town, "");
    let centre = world.value::<Centre>("centre").unwrap();
    assert!(distance(point_m(centre.at), town.site_m) <= 0.35 * R_BUILT);
}

#[test]
fn a_lake_on_the_site_point_moves_the_centre_to_land() {
    let town = Town::flat(N, CELL, R_BUILT)
        .entry([0.0, 200.0], "track", "road-1")
        .water_where(3, |r, c| (45..55).contains(&r) && (45..55).contains(&c));
    let world = planned(&town, "");
    let centre = world.value::<Centre>("centre").unwrap();
    let cell = town.frame.index_at_m(point_m(centre.at));
    assert_eq!(town.water.as_slice()[cell], 0);
    assert!(distance(point_m(centre.at), town.site_m) <= 0.35 * R_BUILT);
    // Water is excluded from the interest.
    assert!((world.f64("interest").unwrap().get(50, 50) + 1.0).abs() < 1e-12);
}

#[test]
fn the_square_is_a_disc_of_the_given_radius() {
    let town = Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "track", "road-1");
    let world = planned(&town, "square_radius_m = 24.0");
    let centre = world.value::<Centre>("centre").unwrap();
    assert!(twice_area(&centre.square.outer) > 0);
    assert_eq!(centre.square.holes.len(), 0);
    for p in &centre.square.outer {
        let d = distance(point_m(*p), point_m(centre.at));
        assert!((d - 24.0).abs() < 0.1, "{d}");
    }
}

#[test]
fn zones_follow_the_recipe() {
    let town = Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "track", "road-1");
    let world = planned(
        &town,
        "zones = [{ name = \"core\", outer = { metres = 60.0 } }, \
         { name = \"outer\", outer = { share = 1.0 } }, { name = \"fields\" }]",
    );
    let zones = &world.value::<Zones>("zones").unwrap().zones;
    let got: Vec<(&str, f64, Option<f64>)> = zones
        .iter()
        .map(|z| (z.name.as_str(), z.inner_m, z.outer_m))
        .collect();
    assert_eq!(
        got,
        [
            ("core", 0.0, Some(60.0)),
            ("outer", 60.0, Some(330.0)),
            ("fields", 330.0, None)
        ]
    );
}

#[test]
fn zones_and_routes_are_checked() {
    use crate::stage::Stage;
    let refuse = |text: &str| {
        let table: toml::Table = toml::from_str(text).unwrap();
        SitePlan.params(&table).unwrap_err()
    };
    let err =
        refuse("zones = [{ name = \"core\" }, { name = \"outer\", outer = { share = 1.0 } }]");
    assert_eq!(err.parameter.as_deref(), Some("zones[0]"), "{err}");
    let err = refuse("zones = [{ name = \"a\", outer = { share = 0.5 } }, { name = \"a\" }]");
    assert_eq!(err.parameter.as_deref(), Some("zones[1]"), "{err}");
    let err = refuse("zones = [{ name = \"a\", outer = { share = 0.5, metres = 9.0 } }]");
    assert_eq!(err.parameter.as_deref(), Some("zones[0].outer"), "{err}");
    let err = refuse("route = { max_bridge_span_m = 10.0 }");
    assert_eq!(
        err.parameter.as_deref(),
        Some("route.max_bridge_span_m"),
        "{err}"
    );
    let err = refuse("route = { comfort_grade = 0.0 }");
    assert_eq!(
        err.parameter.as_deref(),
        Some("route.comfort_grade"),
        "{err}"
    );
}

#[test]
fn zones_that_shrink_fail_the_run() {
    let town = Town::flat(N, CELL, R_BUILT).entry([0.0, 200.0], "track", "road-1");
    let mut world = town.world();
    let err = run(
        &SitePlan,
        &mut world,
        "zones = [{ name = \"core\", outer = { metres = 200.0 } }, \
         { name = \"outer\", outer = { share = 0.5 } }]",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("outer"), "{err}");
}
