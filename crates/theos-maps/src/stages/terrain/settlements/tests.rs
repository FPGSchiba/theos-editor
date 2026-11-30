//! Tests of the `settlements` stage.

use super::*;
use crate::features::{Feature, Geometry, Prop};
use crate::kernels::num::to_f64;
use crate::stage::{Stage, StageError};
use crate::stages::terrain::support::{run_cancelled, run_stage, table, world};
use crate::world::{Layer, World};

const N: usize = 64;

fn masked(f: impl Fn(usize, usize) -> bool) -> Layer {
    Layer::Mask(Grid::from_vec(N, N, (0..N * N).map(|i| f(i / N, i % N)).collect()).unwrap())
}

fn flat(v: f64) -> Layer {
    Layer::F64(Grid::filled(N, N, v))
}

/// A warm plain on alluvium with a river along column 3, a lake, a big river along column 50.
fn setup() -> World {
    let mut w = world(N, N);
    let height = (0..N * N).map(|i| 100.0 + 0.25 * to_f64(i % N)).collect();
    w.insert("height", Layer::F64(Grid::from_vec(N, N, height).unwrap()))
        .unwrap();
    w.insert("slope", flat(0.02)).unwrap();
    w.insert("temperature", flat(12.0)).unwrap();
    w.insert("river", masked(|_, c| c == 3 || c == 50)).unwrap();
    let in_lake = |r: usize, c: usize| (30..36).contains(&r) && (40..46).contains(&c);
    w.insert("lake", masked(in_lake)).unwrap();
    w.insert("big_river", masked(|_, c| c == 50)).unwrap();
    w.insert("discharge", flat(2.0)).unwrap();
    w.insert("rock", Layer::U8(Grid::filled(N, N, 6))).unwrap();
    w.insert("void", masked(|_, _| false)).unwrap();
    w
}

fn cell_of(w: &World, f: &Feature) -> (usize, usize) {
    let Geometry::Point([x, y]) = f.geometry else {
        panic!("a settlement is a point")
    };
    w.frame().cell_at_m(x, y)
}

fn settlements_of(w: &World) -> Vec<Feature> {
    w.value::<FeatureSet>("features")
        .unwrap()
        .of_kind("settlement")
        .map(|(_, f)| f.clone())
        .collect()
}

const SMALL: &str = "spacing_km = { city = 2.0, town = 1.0, village = 0.6, hamlet = 0.3 }\n";

fn run(w: &mut World, extra: &str) -> crate::stage::StageReport {
    run_stage(w, &Settlements, &format!("{SMALL}{extra}")).unwrap()
}

#[test]
fn settlements_avoid_lakes_big_rivers_and_the_margin() {
    let mut w = setup();
    run(
        &mut w,
        "counts = { town = 3, village = 5, hamlet = 5 }\nedge_margin = 0.05\n",
    );
    let found = settlements_of(&w);
    assert_eq!(found.len(), 13);
    let lake = w.mask("lake").unwrap().clone();
    let big = w.mask("big_river").unwrap().clone();
    for f in &found {
        let (r, c) = cell_of(&w, f);
        assert!(!lake.get(r, c) && !big.get(r, c), "{r},{c}");
        // 0.05 * 64 = 3.2, rounded to 3 cells.
        assert!(
            (3..N - 3).contains(&r) && (3..N - 3).contains(&c),
            "{r},{c}"
        );
    }
    let quality = w.f64("site_quality").unwrap();
    assert!(quality.get(32, 42) == 0.0 && quality.get(10, 50) == 0.0);
    assert!(quality.get(0, 10) == 0.0 && quality.get(10, 63) == 0.0);
    assert!(quality.get(10, 5) > 0.0);
    // The river on column 3 lies at the margin (3 cells): the cells beside it are open.
    assert!(quality.get(10, 2) == 0.0 && quality.get(10, 3) > 0.0);
}

#[test]
fn cities_take_the_best_sites_first() {
    let only = |counts: &str| {
        let mut w = setup();
        run(&mut w, counts);
        settlements_of(&w)
            .iter()
            .map(|f| (f.ty.clone(), cell_of(&w, f), f.props.clone()))
            .collect::<Vec<_>>()
    };
    let city = only("counts = { city = 1, town = 0, village = 0, hamlet = 0 }");
    let town = only("counts = { town = 1, village = 0, hamlet = 0 }");
    let both = only("counts = { city = 1, town = 1, village = 0, hamlet = 0 }");
    assert_eq!((city.len(), town.len(), both.len()), (1, 1, 2));
    // Cities and towns score alike, so the first pick of each run is the best site.
    assert_eq!(city[0].1, town[0].1);
    assert_eq!((both[0].0.as_str(), both[0].1), ("city", city[0].1));
    assert_eq!(both[1].0, "town");
    let (a, b) = (both[0].1, both[1].1);
    let d = |x: usize, y: usize| to_f64(x.abs_diff(y)) * 100.0;
    let sep = libm::sqrt(d(a.0, b.0) * d(a.0, b.0) + d(a.1, b.1) * d(a.1, b.1));
    assert!(
        sep >= 600.0,
        "the town keeps 0.6 x its spacing from the city: {sep}"
    );
    let Some(Prop::Int(city_pop)) = both[0].2.get("population") else {
        panic!("population")
    };
    let Some(Prop::Int(town_pop)) = both[1].2.get("population") else {
        panic!("population")
    };
    assert!(city_pop > town_pop);
}

#[test]
fn properties_describe_the_site() {
    let mut w = setup();
    run(&mut w, "counts = { town = 0, village = 0, hamlet = 6 }");
    let found = settlements_of(&w);
    assert_eq!(found.len(), 6);
    for f in &found {
        assert_eq!((f.kind, f.ty.as_str()), ("settlement", "hamlet"));
        let (r, c) = cell_of(&w, f);
        let Some(Prop::Num(e)) = f.props.get("elevation_m") else {
            panic!("elevation")
        };
        let want = 100.0 + 0.25 * to_f64(c);
        assert!((e - want).abs() < 0.051, "{e} {want} at {r},{c}");
        let Some(Prop::Int(pop)) = f.props.get("population") else {
            panic!("population")
        };
        assert!((42..=78).contains(pop), "{pop}");
        let Some(Prop::Text(water)) = f.props.get("water") else {
            panic!("water")
        };
        assert!(["lake", "river", "well"].contains(&water.as_str()));
        assert_eq!(f.props.get("generated_name"), Some(&Prop::Bool(true)));
        assert!(matches!(f.props.get("name"), Some(Prop::Text(_))));
    }
}

#[test]
fn recipe_names_are_used_first_and_only_generated_ones_are_marked() {
    let mut w = setup();
    run(
        &mut w,
        "counts = { town = 3, village = 0, hamlet = 0 }\nnames = [\"Alder\", \"Birch\"]",
    );
    let found = settlements_of(&w);
    let names: Vec<String> = found
        .iter()
        .map(|f| match f.props.get("name") {
            Some(Prop::Text(t)) => t.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    let from_list = names.iter().filter(|n| *n == "Alder" || *n == "Birch");
    assert_eq!(from_list.count(), 2);
    let generated = found
        .iter()
        .filter(|f| f.props.contains_key("generated_name"))
        .count();
    assert_eq!(generated, 1);
    let unique: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(unique.len(), 3);
}

#[test]
fn existing_features_stay_and_new_ones_follow() {
    let mut w = setup();
    let mut set = FeatureSet::default();
    set.add(Feature {
        kind: "poi",
        ty: "ruin".into(),
        geometry: Geometry::Point([10.0, 10.0]),
        props: std::collections::BTreeMap::new(),
    });
    w.insert("features", Layer::Value(Box::new(set))).unwrap();
    run(&mut w, "counts = { town = 1, village = 0, hamlet = 0 }");
    let all = w.value::<FeatureSet>("features").unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all.iter().next().map(|(_, f)| f.ty.as_str()), Some("ruin"));
    assert_eq!(all.count_type("town"), 1);
}

#[test]
fn a_map_without_water_has_no_sites() {
    let mut w = setup();
    w.remove("river");
    w.insert("river", masked(|_, _| false)).unwrap();
    w.remove("lake");
    w.insert("lake", masked(|_, _| false)).unwrap();
    let report = run(&mut w, "");
    assert_eq!(settlements_of(&w), []);
    assert_eq!(report.values.get("settlements"), Some(&0.0));
    let quality = w.f64("site_quality").unwrap();
    assert!(quality.as_slice().iter().all(|q| *q == 0.0));
}

// AC: CE-81.4
#[test]
fn exactly_one_settlement_is_the_hub() {
    let counts = "counts = { town = 2, village = 2, hamlet = 0 }
";
    let mut w = setup();
    let report = run(
        &mut w,
        &format!(
            "{counts}hub = true
"
        ),
    );
    let found = settlements_of(&w);
    let hubs: Vec<usize> = (0..found.len())
        .filter(|&i| found[i].props.get("hub") == Some(&Prop::Bool(true)))
        .collect();
    assert_eq!(found.len(), 4);
    assert_eq!(hubs, [0]);
    assert_eq!(found[0].ty, "town");
    assert_eq!(report.values.get("hub"), Some(&1.0));
    let params = Settlements.params(&table("hub = true")).unwrap();
    let metrics = Stage::metrics(&Settlements, &w, params.as_ref(), &report);
    assert_eq!(metrics.0.get("hub"), Some(&1.0));
    assert!(Stage::metric_names(&Settlements, params.as_ref()).contains(&"hub"));
    assert_eq!(
        Stage::implied_constraints(&Settlements, params.as_ref()),
        [("stages.settlements.hub".to_owned(), [1.0, 1.0])]
    );

    let mut w = setup();
    let report = run(&mut w, counts);
    assert!(
        settlements_of(&w)
            .iter()
            .all(|f| !f.props.contains_key("hub"))
    );
    assert!(!report.values.contains_key("hub"));
    let plain = Settlements.params(&table("")).unwrap();
    assert!(!Stage::metric_names(&Settlements, plain.as_ref()).contains(&"hub"));
    assert_eq!(
        Stage::implied_constraints(&Settlements, plain.as_ref()).len(),
        0
    );
}

#[test]
fn a_hub_without_a_site_reports_zero() {
    let mut w = setup();
    w.remove("river");
    w.insert("river", masked(|_, _| false)).unwrap();
    w.remove("lake");
    w.insert("lake", masked(|_, _| false)).unwrap();
    let report = run(
        &mut w,
        "hub = true
",
    );
    assert_eq!(settlements_of(&w), []);
    assert_eq!(report.values.get("hub"), Some(&0.0));
}

#[test]
fn settlements_avoid_void() {
    let counts = "counts = { town = 1, village = 0, hamlet = 0 }
";
    let mut w = setup();
    run(&mut w, counts);
    let (r0, c0) = cell_of(&w, &settlements_of(&w)[0]);
    let in_block = move |r: usize, c: usize| r.abs_diff(r0) <= 2 && c.abs_diff(c0) <= 2;
    let mut w = setup();
    w.remove("void");
    w.insert("void", masked(in_block)).unwrap();
    run(&mut w, counts);
    let found = settlements_of(&w);
    assert_eq!(found.len(), 1);
    // The margin is 0.025 of the 6400 m side: 160 m from every void cell centre.
    let (r, c) = cell_of(&w, &found[0]);
    let nearest = (0..N * N)
        .filter(|&i| in_block(i / N, i % N))
        .map(|i| {
            let (dr, dc) = (to_f64((i / N).abs_diff(r)), to_f64((i % N).abs_diff(c)));
            libm::sqrt(dr * dr + dc * dc) * 100.0
        })
        .fold(f64::INFINITY, f64::min);
    assert!(nearest >= 160.0, "{nearest} m from the void block");
}

#[test]
fn site_quality_follows_the_formula() {
    let mut w = setup();
    w.insert("river", masked(|_, c| c == 20)).unwrap();
    w.insert("lake", masked(|_, _| false)).unwrap();
    w.insert("big_river", masked(|_, _| false)).unwrap();
    w.insert("slope", flat(0.03)).unwrap();
    let rock = (0..N * N).map(|i| if i % N < 19 { 0 } else { 6 }).collect();
    w.insert("rock", Layer::U8(Grid::from_vec(N, N, rock).unwrap()))
        .unwrap();
    let cold = (0..N * N)
        .map(|i| if i / N == 10 { 2.9 } else { 12.0 })
        .collect();
    w.insert(
        "temperature",
        Layer::F64(Grid::from_vec(N, N, cold).unwrap()),
    )
    .unwrap();
    run(&mut w, "");
    // The noise factor 1 + 0.1 u of the stage's stream, one draw per cell.
    let mut rng = crate::rng::StageRng::for_key(11, "settlements#0/siting");
    let noise: Vec<f64> = (0..N * N).map(|_| 1.0 + 0.1 * rng.uniform()).collect();
    let quality = w.f64("site_quality").unwrap();
    let flat = libm::exp(-0.03 / 0.06);
    let water = |km: f64| libm::exp(-((km - 0.2) / 0.45) * ((km - 0.2) / 0.45));
    // (row, col, distance to the river in km, confluence, soil)
    let cells = [
        (32, 23, 0.3, 1.0, 1.0),
        (32, 17, 0.3, 1.0, 0.0),
        (32, 40, 2.0, 0.0, 1.0),
    ];
    for (r, c, km, confluence, soil) in cells {
        let want =
            flat * water(km) * (0.6 + 0.4 * confluence) * (0.7 + 0.3 * soil) * noise[r * N + c];
        let got = quality.get(r, c);
        assert!((got - want).abs() < 1e-9 * want, "{r},{c}: {got} vs {want}");
    }
    // Too cold: 2.9 degrees is not above 3.
    assert_eq!(quality.get(10, 23), 0.0);
    assert!(quality.get(11, 23) > 0.0);
}

#[test]
fn the_same_inputs_give_the_same_settlements() {
    let (mut a, mut b) = (setup(), setup());
    run(&mut a, "");
    run(&mut b, "");
    assert_eq!(
        a.value::<FeatureSet>("features"),
        b.value::<FeatureSet>("features")
    );
    assert_eq!(a.f64("site_quality"), b.f64("site_quality"));
}

#[test]
fn parameters_have_defaults_and_are_checked() {
    assert!(Settlements.params(&table("")).is_ok());
    let defaults = SettlementsParams::default();
    let counts = Counts {
        city: 0,
        town: 2,
        village: 4,
        hamlet: 4,
    };
    assert_eq!(defaults.counts, counts);
    assert!((defaults.spacing_km.village - 2.5).abs() < 1e-12);
    assert!((defaults.edge_margin - 0.025).abs() < 1e-12);
    assert!(defaults.names.is_none());
    // A counts table replaces the defaults whole, as 0.3.0's dict did.
    let parsed: SettlementsParams = table("counts = { city = 1 }").try_into().unwrap();
    let only_city = Counts {
        city: 1,
        town: 0,
        village: 0,
        hamlet: 0,
    };
    assert_eq!(parsed.counts, only_city);
    let spacing: SettlementsParams = table("spacing_km = { town = 5.0 }").try_into().unwrap();
    assert!((spacing.spacing_km.town - 5.0).abs() < 1e-12);
    assert!((spacing.spacing_km.city - 7.0).abs() < 1e-12);

    for bad in [
        "spacing_km = { city = 0.0 }",
        "spacing_km = { hamlet = -1.0 }",
        "spacing_km = { town = nan }",
        "edge_margin = -0.1",
        "edge_margin = 0.5",
        "edge_margin = nan",
        "names = [\"\"]",
    ] {
        assert!(Settlements.params(&table(bad)).is_err(), "{bad}");
    }
    let err = Settlements.params(&table("edge_margin = 0.7")).unwrap_err();
    assert_eq!(err.parameter.as_deref(), Some("edge_margin"));
}

#[test]
fn unknown_keys_are_refused_also_inside_tables() {
    let err = Settlements.params(&table("spacing = 1.0")).unwrap_err();
    assert!(err.to_string().contains("spacing"), "{err}");
    let err = Settlements
        .params(&table("counts = { cities = 1 }"))
        .unwrap_err();
    assert!(err.to_string().contains("cities"), "{err}");
    let err = Settlements
        .params(&table("spacing_km = { tow = 1.0 }"))
        .unwrap_err();
    assert!(err.to_string().contains("tow"), "{err}");
}

#[test]
fn the_stage_reports_its_counts_under_declared_names() {
    let mut w = setup();
    let report = run(&mut w, "counts = { town = 2, village = 1, hamlet = 0 }");
    let params = Settlements.params(&table("")).unwrap();
    let metrics = Stage::metrics(&Settlements, &w, params.as_ref(), &report);
    let mut names = Stage::metric_names(&Settlements, params.as_ref());
    names.sort_unstable();
    let keys: Vec<&str> = metrics.0.keys().map(String::as_str).collect();
    assert_eq!(names, keys);
    assert_eq!(metrics.0.get("town"), Some(&2.0));
    assert_eq!(metrics.0.get("settlements"), Some(&3.0));
}

// Final review round 4, class I: work a recipe count sizes reaches a cancel point (CE-28.4).
#[test]
fn a_cancel_stops_the_picking() {
    let mut w = setup();
    let result = run_cancelled(&mut w, &Settlements, "");
    assert!(matches!(result, Err(StageError::Cancelled)), "{result:?}");
}

// Final review round 4, class K: the types a stage spells are the table's types of its kind,
// in both directions.
#[test]
fn the_settlement_classes_are_the_tables() {
    let classes: Vec<&str> = CLASSES.iter().map(|c| c.ty).collect();
    let table: Vec<&str> = crate::features::types_of("settlement").collect();
    assert_eq!(classes, table);
}

// Final review round 5, finding 2: `counts` and `spacing_km` have a field for every class
// and no other, by serde's names, `of` reads each class's own field, and the metrics are
// `settlements` and then the classes.
#[test]
fn every_class_has_its_own_count_spacing_and_metric() {
    let classes: Vec<&str> = CLASSES.iter().map(|c| c.ty).collect();
    let mut sorted = classes.clone();
    sorted.sort_unstable();
    let counts = Counts {
        city: 1,
        town: 2,
        village: 3,
        hamlet: 4,
    };
    let spacing = SpacingKm {
        city: 1.5,
        town: 2.5,
        village: 3.5,
        hamlet: 4.5,
    };
    let counts_table = toml::Table::try_from(counts).unwrap();
    let spacing_table = toml::Table::try_from(spacing).unwrap();
    for table in [&counts_table, &spacing_table] {
        assert_eq!(table.keys().map(String::as_str).collect::<Vec<_>>(), sorted);
    }
    for ty in &classes {
        let count = i64::try_from(counts.of(ty)).unwrap();
        assert_eq!(counts_table[*ty].as_integer(), Some(count), "{ty}");
        assert_eq!(spacing_table[*ty].as_float(), Some(spacing.of(ty)), "{ty}");
    }
    assert_eq!(METRICS[1..], classes[..]);
    assert_eq!(METRICS[0], "settlements");
}
