//! Tests of the `pois` stage.

use crate::features::{Feature, FeatureSet, Geometry, Prop};
use crate::grid::Grid;
use crate::kernels::num::to_f64;
use crate::kernels::walk::{Direction, WalkModel};
use crate::stage::{Stage, StageError};
use crate::stages::terrain::pois::{Pois, PoisParams};
use crate::stages::terrain::support::{
    run_cancelled, run_stage, run_stage_with_walk, table, world,
};
use crate::stages::terrain::walk::Walk;
use crate::world::{Layer, World};

const N: usize = 64;
const GRANITE: u8 = 0;
const SHALE: u8 = 5;

fn bump(r: usize, c: usize, centre: (f64, f64)) -> f64 {
    let (dr, dc) = (to_f64(r) - centre.0, to_f64(c) - centre.1);
    300.0 * libm::exp(-(dr * dr + dc * dc) / 32.0)
}

/// A ramp over the columns with ripples, a granite hill at (16, 20) and a shale hill of the
/// same shape at (48, 20); flat ground only in columns 0 to 9.
fn setup() -> World {
    let mut w = world(N, N);
    w.insert("void", Layer::Mask(Grid::filled(N, N, false)))
        .unwrap();
    w.insert("big_river", Layer::Mask(Grid::filled(N, N, false)))
        .unwrap();
    let height = (0..N * N)
        .map(|i| {
            let (r, c) = (i / N, i % N);
            let ripple = 4.0 * libm::sin(0.9 * to_f64(r)) * libm::sin(0.7 * to_f64(c));
            100.0 + 0.5 * to_f64(c) + ripple + bump(r, c, (16.0, 20.0)) + bump(r, c, (48.0, 20.0))
        })
        .collect();
    w.insert("height", Layer::F64(Grid::from_vec(N, N, height).unwrap()))
        .unwrap();
    let slope = (0..N * N)
        .map(|i| if i % N < 10 { 0.02 } else { 0.1 })
        .collect();
    w.insert("slope", Layer::F64(Grid::from_vec(N, N, slope).unwrap()))
        .unwrap();
    w.insert("temperature", Layer::F64(Grid::filled(N, N, 10.0)))
        .unwrap();
    let rock = (0..N * N)
        .map(|i| if i / N < 32 { GRANITE } else { SHALE })
        .collect();
    w.insert("rock", Layer::U8(Grid::from_vec(N, N, rock).unwrap()))
        .unwrap();
    w.insert("river", Layer::Mask(Grid::filled(N, N, false)))
        .unwrap();
    w.insert("lake", Layer::Mask(Grid::filled(N, N, false)))
        .unwrap();
    w
}

fn with_settlement(w: &mut World, at: [f64; 2]) {
    let mut set = FeatureSet::default();
    set.add(Feature {
        kind: "settlement",
        ty: "hamlet".into(),
        geometry: Geometry::Point(at),
        props: std::collections::BTreeMap::new(),
    });
    w.insert("features", Layer::Value(Box::new(set))).unwrap();
}

fn points(w: &World, ty: &str) -> Vec<[f64; 2]> {
    w.value::<FeatureSet>("features")
        .unwrap()
        .of_kind("poi")
        .filter(|(_, f)| f.ty == ty)
        .map(|(_, f)| match f.geometry {
            Geometry::Point(p) => p,
            _ => panic!("a poi is a point"),
        })
        .collect()
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::sqrt((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]))
}

#[test]
fn ruins_sit_on_prominent_hard_ridges() {
    let mut w = setup();
    run_stage(&mut w, &Pois, "ruins = 1\nchimes = 0").unwrap();
    let ruins = points(&w, "ruin");
    assert_eq!(ruins.len(), 1);
    // The granite hill summit, (16, 20): both hills are as prominent, hard rock decides.
    let summit = [2050.0, 1650.0];
    assert!(dist(ruins[0], summit) < 500.0, "{:?}", ruins[0]);
}

/// With the cells farther from the arrival than 0.6 of the diagonal levelled at 0 m (a step
/// down has no positive prominence on its low side), the ascent has no cell and only the
/// arrival is placed.
#[test]
fn the_ascent_needs_a_far_cell_with_prominence() {
    let mut first = setup();
    run_stage(
        &mut first,
        &Pois,
        "ruins = 0
chimes = 0
gates_down = 1",
    )
    .unwrap();
    let arrival = points(&first, "gate-down")[0];
    let far = 0.6 * dist([0.0, 0.0], [6400.0, 6400.0]);
    let mut w = setup();
    let mut height = w.f64("height").unwrap().clone();
    for i in 0..N * N {
        let at = [to_f64(i % N) * 100.0 + 50.0, to_f64(i / N) * 100.0 + 50.0];
        if dist(at, arrival) > far {
            height.as_mut_slice()[i] = 0.0;
        }
    }
    w.insert("height", Layer::F64(height)).unwrap();
    run_stage(
        &mut w,
        &Pois,
        "ruins = 0
chimes = 0
gates_down = 1
gates_up = 1",
    )
    .unwrap();
    assert_eq!(points(&w, "gate-down"), [arrival]);
    assert_eq!(points(&w, "gate-up").len(), 0);
}

#[test]
fn ruins_keep_their_spacing() {
    let mut w = setup();
    run_stage(
        &mut w,
        &Pois,
        "ruins = 4
chimes = 0",
    )
    .unwrap();
    let ruins = points(&w, "ruin");
    // With one ruin the spacing loop would check nothing.
    assert!(ruins.len() >= 2, "{ruins:?}");
    for (i, a) in ruins.iter().enumerate() {
        for b in &ruins[i + 1..] {
            assert!(dist(*a, *b) >= 5000.0, "{a:?} {b:?}");
        }
    }
}

/// A plateau of shale over the columns from 30 with a granite hill beside it, lower than the
/// plateau but far more prominent than anything on it.
#[test]
fn ruins_stand_above_the_55th_height_percentile() {
    let mut w = setup();
    let height = (0..N * N)
        .map(|i| {
            let (r, c) = (i / N, i % N);
            if c >= 30 {
                600.0 + 0.01 * to_f64(c)
            } else {
                100.0
                    + 450.0
                        * libm::exp(
                            -(libm::pow(to_f64(r) - 32.0, 2.0) + libm::pow(to_f64(c) - 10.0, 2.0))
                                / 32.0,
                        )
            }
        })
        .collect();
    w.insert("height", Layer::F64(Grid::from_vec(N, N, height).unwrap()))
        .unwrap();
    let rock = (0..N * N)
        .map(|i| if i % N < 30 { GRANITE } else { SHALE })
        .collect();
    w.insert("rock", Layer::U8(Grid::from_vec(N, N, rock).unwrap()))
        .unwrap();
    run_stage(
        &mut w,
        &Pois,
        "ruins = 1
chimes = 0",
    )
    .unwrap();
    let ruins = points(&w, "ruin");
    assert_eq!(ruins.len(), 1);
    // The hill peaks at 550 m, below the 55th percentile of the heights (on the plateau).
    assert!(ruins[0][0] >= 3000.0, "{:?}", ruins[0]);
}

/// Flat ground only on the high columns; the heights rise by 5 m per column.
#[test]
fn chimes_keep_to_the_low_ground() {
    let mut w = setup();
    let height = (0..N * N)
        .map(|i| {
            let (r, c) = (i / N, i % N);
            100.0 + 5.0 * to_f64(c) + libm::sin(0.9 * to_f64(r))
        })
        .collect();
    w.insert("height", Layer::F64(Grid::from_vec(N, N, height).unwrap()))
        .unwrap();
    let slope = (0..N * N)
        .map(|i| if i % N >= 50 { 0.0 } else { 0.1 })
        .collect();
    w.insert("slope", Layer::F64(Grid::from_vec(N, N, slope).unwrap()))
        .unwrap();
    run_stage(
        &mut w,
        &Pois,
        "ruins = 0
chimes = 2
min_chime_sep_km = 1.0",
    )
    .unwrap();
    let chimes = points(&w, "chime");
    assert_eq!(chimes.len(), 2);
    // The 75th height percentile lies at column 48.
    for c in chimes {
        assert!(c[0] < 4900.0, "{c:?}");
    }
}

#[test]
fn chimes_keep_their_separation_and_distance_from_settlements() {
    let mut w = setup();
    let hamlet = [550.0, 3250.0];
    with_settlement(&mut w, hamlet);
    let params =
        "ruins = 0\nchimes = 3\nmin_chime_sep_km = 1.5\nchime_min_km_from_settlement = 1.0";
    run_stage(&mut w, &Pois, params).unwrap();
    let chimes = points(&w, "chime");
    assert_eq!(chimes.len(), 3);
    for (i, a) in chimes.iter().enumerate() {
        assert!(dist(*a, hamlet) >= 1000.0, "{a:?}");
        for b in &chimes[i + 1..] {
            assert!(dist(*a, *b) >= 1500.0, "{a:?} {b:?}");
        }
    }
}

#[test]
fn gates_are_placed_as_asked() {
    let run = |down: u32, up: u32| {
        let mut w = setup();
        let params = format!("ruins = 0\nchimes = 0\ngates_down = {down}\ngates_up = {up}");
        run_stage(&mut w, &Pois, &params).unwrap();
        w
    };
    let none = run(0, 0);
    assert!(points(&none, "gate-down").is_empty() && points(&none, "gate-up").is_empty());
    let one = run(1, 0);
    assert_eq!(points(&one, "gate-down").len(), 1);
    assert_eq!(points(&one, "gate-up").len(), 0);
    let two = run(1, 1);
    let (down, up) = (points(&two, "gate-down"), points(&two, "gate-up"));
    assert_eq!((down.len(), up.len()), (1, 1));
    let diagonal = dist([0.0, 0.0], [6400.0, 6400.0]);
    assert!(dist(down[0], up[0]) > 0.6 * diagonal, "{down:?} {up:?}");
    // The arrival lies on the flat ground of the first columns.
    assert!(down[0][0] < 1000.0, "{down:?}");
    let features = two.value::<FeatureSet>("features").unwrap();
    assert_eq!(features.len(), 2);
    assert!(features.iter().all(|(_, f)| f.props.is_empty()));
}

#[test]
fn without_settlements_no_distance_applies() {
    let params =
        "ruins = 0\nchimes = 2\nmin_chime_sep_km = 0.5\nchime_min_km_from_settlement = 100.0";
    let mut bare = setup();
    run_stage(&mut bare, &Pois, params).unwrap();
    assert_eq!(points(&bare, "chime").len(), 2);
    let mut settled = setup();
    with_settlement(&mut settled, [3200.0, 3200.0]);
    run_stage(&mut settled, &Pois, params).unwrap();
    assert_eq!(points(&settled, "chime").len(), 0);
}

#[test]
fn places_stay_off_the_margin() {
    let mut w = setup();
    run_stage(
        &mut w,
        &Pois,
        "ruins = 2\nchimes = 3\ngates_down = 1\ngates_up = 1\nedge_margin = 0.1\nmin_chime_sep_km = 1.0",
    )
    .unwrap();
    let set = w.value::<FeatureSet>("features").unwrap();
    assert!(set.len() >= 5);
    for (_, f) in set.iter() {
        let Geometry::Point([x, y]) = f.geometry else {
            panic!("a poi is a point")
        };
        // 0.1 x 64 = 6.4, rounded to 6 cells of 100 m.
        for v in [x, y] {
            assert!((600.0..5800.0).contains(&v), "{:?} {v}", f.ty);
        }
    }
}

#[test]
fn the_same_inputs_give_the_same_pois() {
    const GATED: &str = "chimes = 2
gates_down = 1
gates_up = 1";
    let (mut a, mut b) = (setup(), setup());
    run_stage(&mut a, &Pois, GATED).unwrap();
    run_stage(&mut b, &Pois, GATED).unwrap();
    assert_eq!(
        a.value::<FeatureSet>("features"),
        b.value::<FeatureSet>("features")
    );
}

#[test]
fn existing_features_stay() {
    let mut w = setup();
    with_settlement(&mut w, [3200.0, 3200.0]);
    run_stage(&mut w, &Pois, "ruins = 1\nchimes = 1").unwrap();
    let set = w.value::<FeatureSet>("features").unwrap();
    assert_eq!(set.len(), 3);
    assert_eq!(
        set.iter().next().map(|(_, f)| f.ty.as_str()),
        Some("hamlet")
    );
}

#[test]
fn parameters_have_defaults_and_are_checked() {
    let d = PoisParams::default();
    assert_eq!((d.ruins, d.chimes, d.gates_down, d.gates_up), (2, 0, 0, 0));
    assert_eq!(d.hub_chime_max_min, None);
    assert!((d.min_chime_sep_km - 8.0).abs() < 1e-12);
    assert!((d.chime_min_km_from_settlement - 3.0).abs() < 1e-12);
    assert!((d.edge_margin - 0.025).abs() < 1e-12);
    assert!(Pois.params(&table("")).is_ok());
    for bad in [
        "gates = 3",
        "min_chime_sep_km = 0.0",
        "min_chime_sep_km = nan",
        "chime_min_km_from_settlement = -1.0",
        "edge_margin = 0.5",
        "edge_margin = -0.1",
    ] {
        assert!(Pois.params(&table(bad)).is_err(), "{bad}");
    }
    let err = Pois.params(&table("gates_down = 2000000")).unwrap_err();
    assert_eq!(err.parameter.as_deref(), Some("gates_down"));
    let err = Pois.params(&table("extractions = 2")).unwrap_err();
    assert!(err.to_string().contains("extractions"), "{err}");
}

#[test]
fn the_stage_reports_its_counts_under_declared_names() {
    let mut w = setup();
    let params = "ruins = 1\nchimes = 2\ngates_down = 1\ngates_up = 1\nmin_chime_sep_km = 1.0";
    let report = run_stage(&mut w, &Pois, params).unwrap();
    let defaults = Pois.params(&table("")).unwrap();
    let metrics = Stage::metrics(&Pois, &w, defaults.as_ref(), &report);
    let mut names = Stage::metric_names(&Pois, defaults.as_ref());
    names.sort_unstable();
    let keys: Vec<&str> = metrics.0.keys().map(String::as_str).collect();
    assert_eq!(names, keys);
    assert_eq!(metrics.0.get("ruin"), Some(&1.0));
    assert_eq!(metrics.0.get("chime"), Some(&2.0));
    assert_eq!(metrics.0.get("gate_down"), Some(&1.0));
    assert_eq!(metrics.0.get("gate_up"), Some(&1.0));
}

// Final review round 4, class I: work a recipe count sizes reaches a cancel point (CE-28.4).
#[test]
fn a_cancel_stops_the_picking() {
    let mut w = setup();
    let result = run_cancelled(&mut w, &Pois, "");
    assert!(matches!(result, Err(StageError::Cancelled)), "{result:?}");
}

// Final review round 4, class K: the types a stage spells are the table's types of its kind,
// in both directions.
#[test]
fn the_poi_types_are_the_tables() {
    let mut placed = super::TYPES.to_vec();
    let mut table: Vec<&str> = crate::features::types_of("poi").collect();
    placed.sort_unstable();
    table.sort_unstable();
    assert_eq!(placed, table);
}

// Final review round 5, finding 2: each type has its metric, the type's name with `_` for
// `-`, in the same place.
#[test]
fn every_type_has_its_metric() {
    let derived: Vec<String> = super::TYPES.iter().map(|t| t.replace('-', "_")).collect();
    assert_eq!(super::METRICS.to_vec(), derived);
}

/// A settlement of `ty` at `at` (metres) that carries `hub: true` when `hub` is set.
fn settlement(ty: &str, at: [f64; 2], hub: bool) -> Feature {
    let mut props = std::collections::BTreeMap::new();
    if hub {
        props.insert("hub".to_owned(), Prop::Bool(true));
    }
    Feature::point("settlement", ty, at, props)
}

/// A mask that holds where `f(row, col)` does.
fn cells(f: impl Fn(usize, usize) -> bool) -> Grid<bool> {
    Grid::from_vec(N, N, (0..N * N).map(|i| f(i / N, i % N)).collect()).unwrap()
}

/// Puts a hub hamlet at `at` into the world's features.
fn with_hub(w: &mut World, at: [f64; 2]) {
    let mut set = FeatureSet::default();
    set.add(settlement("hamlet", at, true));
    w.insert("features", Layer::Value(Box::new(set))).unwrap();
}

/// The walking time in minutes from every cell to the hub at `at`, off road.
fn walk_to(w: &World, at: [f64; 2]) -> Vec<f64> {
    let frame = *w.frame();
    let model = WalkModel::default();
    let walk = Walk::new(
        w.f64("height").unwrap(),
        [w.mask("river").unwrap(), w.mask("big_river").unwrap()],
        w.mask("lake").unwrap(),
        Some(w.mask("void").unwrap()),
        None,
        &model,
        frame,
    );
    let tree = walk
        .tree(&[frame.index_at_m(at)], Direction::ToTargets, &|| false)
        .unwrap();
    tree.dist.iter().map(|d| d / 60.0).collect()
}

const HUB: [f64; 2] = [550.0, 3250.0];

#[test]
fn one_gate_of_each_type_equals_p08s_two_gates() {
    let run = |down: u32, up: u32| {
        let mut w = setup();
        let params = format!("ruins = 0\nchimes = 2\ngates_down = {down}\ngates_up = {up}");
        run_stage(&mut w, &Pois, &params).unwrap();
        w
    };
    let both = run(1, 1);
    let arrival = run(1, 0);
    assert_eq!(points(&both, "gate-down"), points(&arrival, "gate-down"));
    assert_eq!(points(&both, "chime"), points(&arrival, "chime"));
    let (down, up) = (points(&both, "gate-down"), points(&both, "gate-up"));
    assert_eq!((down.len(), up.len()), (1, 1));
    // P08's expectations for `gates = 2`: the arrival on the flat ground, the ascent far away.
    assert!(down[0][0] < 1000.0, "{down:?}");
    assert!(dist(down[0], up[0]) > 0.6 * dist([0.0, 0.0], [6400.0, 6400.0]));
    // The order of the features: Chimes, then `gate-down`, then `gate-up`.
    let types: Vec<String> = both
        .value::<FeatureSet>("features")
        .unwrap()
        .iter()
        .map(|(_, f)| f.ty.clone())
        .collect();
    assert_eq!(types, ["chime", "gate-down", "gate-up"]);
}

#[test]
fn further_gates_keep_the_chime_spacing() {
    let mut w = setup();
    with_settlement(&mut w, HUB);
    run_stage(
        &mut w,
        &Pois,
        "ruins = 0\nchimes = 0\ngates_down = 3\nmin_chime_sep_km = 1.0",
    )
    .unwrap();
    let downs = points(&w, "gate-down");
    assert_eq!(downs.len(), 3, "{downs:?}");
    for (i, a) in downs.iter().enumerate() {
        assert!(dist(*a, HUB) >= 2000.0, "{a:?}");
        for b in &downs[i + 1..] {
            assert!(dist(*a, *b) >= 1000.0, "{a:?} {b:?}");
        }
    }
}

#[test]
fn a_gate_up_without_gates_down_has_no_far_rule() {
    let mut w = setup();
    let params = "ruins = 0\nchimes = 0\ngates_up = 2\nmin_chime_sep_km = 1.0";
    run_stage(&mut w, &Pois, params).unwrap();
    assert_eq!(points(&w, "gate-down"), Vec::<[f64; 2]>::new());
    let ups = points(&w, "gate-up");
    assert_eq!(ups.len(), 2, "{ups:?}");
    assert!(dist(ups[0], ups[1]) >= 1000.0, "{ups:?}");
    // With a gate-down the first ascent must lie far from it; without, the best cell may not.
    let mut with = setup();
    let both = "ruins = 0\nchimes = 0\ngates_down = 1\ngates_up = 1\nmin_chime_sep_km = 1.0";
    run_stage(&mut with, &Pois, both).unwrap();
    assert_ne!(points(&with, "gate-up")[0], ups[0]);
}

#[test]
fn no_gate_up_when_no_gate_down_was_placed() {
    let mut w = setup();
    // No prominence anywhere: the arrival has no cell.
    w.insert("height", Layer::F64(Grid::filled(N, N, 100.0)))
        .unwrap();
    let params = "ruins = 0\nchimes = 0\ngates_down = 1\ngates_up = 1";
    run_stage(&mut w, &Pois, params).unwrap();
    assert_eq!(points(&w, "gate-down"), Vec::<[f64; 2]>::new());
    assert_eq!(points(&w, "gate-up"), Vec::<[f64; 2]>::new());
}

#[test]
fn pois_imply_a_constraint_per_asked_type() {
    let implied = |toml: &str| {
        let params = Pois.params(&table(toml)).unwrap();
        Stage::implied_constraints(&Pois, params.as_ref())
    };
    let chime = ("features.chime".to_owned(), [2.0, 2.0]);
    let down = ("features.gate-down".to_owned(), [1.0, 1.0]);
    assert_eq!(
        implied("chimes = 2\ngates_down = 1"),
        [chime.clone(), down.clone()]
    );
    assert_eq!(implied(""), []);
    assert_eq!(
        implied("chimes = 2\ngates_down = 1\nhub_chime_max_min = 45.0"),
        [
            chime,
            down,
            ("stages.travel.hub_chime_min".to_owned(), [0.0, 45.0])
        ]
    );
    let up = ("features.gate-up".to_owned(), [3.0, 3.0]);
    assert_eq!(implied("gates_up = 3"), [up]);
}

/// The hub at `HUB`, its own cell without a Chime score, so the pick cannot be the hub's cell.
fn hub_world() -> World {
    let mut w = setup();
    let mut temperature = Grid::filled(N, N, 10.0);
    let (row, col) = w.frame().cell_at_m(HUB[0], HUB[1]);
    temperature.set(row, col, -1.0);
    w.insert("temperature", Layer::F64(temperature)).unwrap();
    with_hub(&mut w, HUB);
    w
}

#[test]
fn the_hub_chime_is_the_best_cell_within_the_walk() {
    let mut w = hub_world();
    let model = WalkModel::default();
    let params = "ruins = 0
chimes = 2
hub_chime_max_min = 10.0
min_chime_sep_km = 2.0";
    let report = run_stage_with_walk(&mut w, &Pois, params, &model).unwrap();
    let chimes = points(&w, "chime");
    assert_eq!(chimes.len(), 2, "{chimes:?}");
    let to_hub = walk_to(&w, HUB);
    let first = to_hub[w.frame().index_at_m(chimes[0])];
    assert!(first <= 10.0, "{first} min");
    assert_eq!(report.values.get("hub_chime_walk_min"), Some(&first));
    assert!(dist(chimes[0], chimes[1]) >= 2000.0, "{chimes:?}");
    // The hub Chime ignores `chime_min_km_from_settlement` (3 km): it lies nearer than that.
    assert!(dist(chimes[0], HUB) < 3000.0, "{chimes:?}");
    // The later Chime keeps the rule.
    assert!(dist(chimes[1], HUB) >= 3000.0, "{chimes:?}");
    // It is not the hub's own cell, and it is the best-scoring cell within reach: with every
    // cell out of reach (and the hub's cell) unscored, the best cell of the whole map is the same.
    let hub_cell = w.frame().index_at_m(HUB);
    assert_ne!(w.frame().index_at_m(chimes[0]), hub_cell);
    let mut only_reach = hub_world();
    let reach: Vec<bool> = to_hub.iter().map(|&m| m <= 10.0).collect();
    let mut temperature = Grid::filled(N, N, 10.0);
    for (i, t) in temperature.as_mut_slice().iter_mut().enumerate() {
        if !reach[i] || i == hub_cell {
            *t = -1.0;
        }
    }
    only_reach
        .insert("temperature", Layer::F64(temperature))
        .unwrap();
    let plain = "ruins = 0
chimes = 1
chime_min_km_from_settlement = 0.0";
    run_stage(&mut only_reach, &Pois, plain).unwrap();
    assert_eq!(points(&only_reach, "chime"), [chimes[0]]);
}

#[test]
fn a_hub_chime_limit_without_a_walk_model_fails_naming_travel() {
    let mut w = hub_world();
    let params = "ruins = 0
chimes = 1
hub_chime_max_min = 10.0";
    let err = run_stage(&mut w, &Pois, params).unwrap_err();
    assert!(err.to_string().contains("travel"), "{err}");
}

#[test]
fn the_hub_is_the_settlement_that_carries_it() {
    let far = [4050.0, 3250.0];
    let run = |first_hub: bool, second_hub: bool| {
        let mut w = hub_world();
        let mut set = FeatureSet::default();
        set.add(settlement("hamlet", HUB, first_hub));
        set.add(settlement("hamlet", far, second_hub));
        w.remove("features");
        w.insert("features", Layer::Value(Box::new(set))).unwrap();
        let params = "ruins = 0
chimes = 1
hub_chime_max_min = 10.0";
        run_stage_with_walk(&mut w, &Pois, params, &WalkModel::default()).unwrap();
        let chimes = points(&w, "chime");
        assert_eq!(chimes.len(), 1, "{chimes:?}");
        (
            walk_to(&w, HUB)[w.frame().index_at_m(chimes[0])],
            walk_to(&w, far)[w.frame().index_at_m(chimes[0])],
        )
    };
    // Only the second settlement is the hub: the Chime is within reach of it, not of the first.
    let (to_first, to_second) = run(false, true);
    assert!(
        to_second <= 10.0 && to_first > 10.0,
        "{to_first} {to_second}"
    );
    // Two hubs: the first one counts.
    let (to_first, to_second) = run(true, true);
    assert!(
        to_first <= 10.0 && to_second > 10.0,
        "{to_first} {to_second}"
    );
}

#[test]
fn the_hub_chime_picks_the_highest_score_within_reach() {
    let frame = crate::world::MapFrame {
        rows: 20,
        cols: 20,
        cell_m: 100.0,
    };
    let height = Grid::filled(20, 20, 0.0);
    let dry = Grid::filled(20, 20, false);
    let model = WalkModel::default();
    let walk = Walk::new(&height, [&dry, &dry], &dry, None, None, &model, frame);
    let mut base = Grid::filled(20, 20, 0.0);
    base.set(10, 12, 5.0);
    base.set(10, 11, 1.0);
    // Out of reach and off the placeable cells: never picked.
    base.set(10, 19, 9.0);
    base.set(10, 9, 20.0);
    let mut placeable = Grid::filled(20, 20, true);
    placeable.set(10, 9, false);
    let hub = frame.centre_m(10, 10);
    let pick = |limit: f64| {
        super::hub::hub_chime(&walk, hub, &base, &placeable, limit, &frame, &|| false).unwrap()
    };
    let found = pick(5.0).unwrap();
    assert_eq!(frame.cell_at_m(found.at[0], found.at[1]), (10, 12));
    assert!(found.walk_min > 0.0 && found.walk_min <= 5.0);
    assert!(pick(0.1).is_none());
}

/// The hub at (32, 5) alone on a one-cell island in a ring of lake; the island has no Chime score.
fn island() -> (World, [f64; 2]) {
    let mut w = setup();
    w.insert(
        "lake",
        Layer::Mask(cells(|r, c| in_ring(r, c) && (r, c) != (32, 5))),
    )
    .unwrap();
    let mut temperature = Grid::filled(N, N, 10.0);
    temperature.set(32, 5, -1.0);
    w.insert("temperature", Layer::F64(temperature)).unwrap();
    let at = w.frame().centre_m(32, 5);
    with_hub(&mut w, at);
    (w, at)
}

fn in_ring(r: usize, c: usize) -> bool {
    r.abs_diff(32) <= 1 && c.abs_diff(5) <= 1
}

#[test]
fn the_hub_chime_on_an_island_counts_the_lake() {
    let (w, at) = island();
    let model = WalkModel::default();
    let walk = walk_to(&w, at);
    let least = (0..N * N)
        .filter(|&i| !in_ring(i / N, i % N))
        .map(|i| walk[i])
        .fold(f64::INFINITY, f64::min);
    assert!(least * 60.0 >= model.lake_penalty_s, "{least} min");
    let under = model.lake_penalty_s / 60.0 - 1.0;
    let params = format!("ruins = 0\nchimes = 1\nhub_chime_max_min = {under}");
    let mut short = island().0;
    let report = run_stage_with_walk(&mut short, &Pois, &params, &model).unwrap();
    assert_eq!(points(&short, "chime"), Vec::<[f64; 2]>::new());
    assert!(!report.values.contains_key("hub_chime_walk_min"));
    let params = format!(
        "ruins = 0\nchimes = 1\nhub_chime_max_min = {}",
        under + 400.0
    );
    let mut long = island().0;
    run_stage_with_walk(&mut long, &Pois, &params, &model).unwrap();
    assert_eq!(points(&long, "chime").len(), 1);
}

#[test]
fn a_hub_chime_limit_needs_a_chime() {
    let err = Pois.params(&table("hub_chime_max_min = 30.0")).unwrap_err();
    assert_eq!(err.parameter.as_deref(), Some("hub_chime_max_min"));
    let err = Pois
        .params(&table("chimes = 1\nhub_chime_max_min = 0.0"))
        .unwrap_err();
    assert_eq!(err.parameter.as_deref(), Some("hub_chime_max_min"));
    assert!(
        Pois.params(&table("chimes = 1\nhub_chime_max_min = 30.0"))
            .is_ok()
    );
}

// AC: CE-81.4
#[test]
fn a_hub_without_reach_fails_its_constraints() {
    let mut w = setup();
    let wet = cells(|r, c| r.abs_diff(32) <= 2 && c.abs_diff(5) <= 2);
    w.insert("river", Layer::Mask(wet)).unwrap();
    with_hub(&mut w, HUB);
    let params = "ruins = 0\nchimes = 1\nhub_chime_max_min = 1.0";
    let report = run_stage_with_walk(&mut w, &Pois, params, &WalkModel::default()).unwrap();
    assert_eq!(points(&w, "chime"), Vec::<[f64; 2]>::new());
    assert!(!report.values.contains_key("hub_chime_walk_min"));
    let parsed = Pois.params(&table(params)).unwrap();
    let implied: std::collections::BTreeMap<String, [f64; 2]> =
        Stage::implied_constraints(&Pois, parsed.as_ref())
            .into_iter()
            .collect();
    let summary = serde_json::json!({"features": {"chime": 0.0}});
    let results = crate::constraints::evaluate(&implied, &summary);
    assert_eq!(results["features_chime_ok"], serde_json::json!(false));
    assert_eq!(
        results["stages_travel_hub_chime_min_ok"],
        serde_json::json!(false)
    );
    assert_eq!(results["pass"], serde_json::json!(false));
}

#[test]
fn pois_avoid_void() {
    let block = |r: usize, c: usize| (20..44).contains(&r) && c < 12;
    let mut w = setup();
    w.insert("void", Layer::Mask(cells(block))).unwrap();
    let params = "ruins = 2\nchimes = 2\ngates_down = 1\ngates_up = 1\nmin_chime_sep_km = 1.0";
    run_stage(&mut w, &Pois, params).unwrap();
    let set = w.value::<FeatureSet>("features").unwrap();
    assert!(set.len() >= 4, "{}", set.len());
    for (_, f) in set.iter() {
        let Geometry::Point(at) = f.geometry else {
            panic!("a poi is a point")
        };
        // The margin is 0.025 of the 6400 m side: 160 m from every void cell centre.
        for i in (0..N * N).filter(|&i| block(i / N, i % N)) {
            let centre = w.frame().index_centre_m(i);
            assert!(dist(at, centre) >= 160.0, "{} {at:?}", f.ty);
        }
    }
}
