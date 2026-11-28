//! Tests of the settlement routing helpers; synthetic grids.

use super::*;
use crate::stages::terrain::roads::RoadClass;

const N: usize = 16;

fn frame() -> MapFrame {
    MapFrame {
        rows: N,
        cols: N,
        cell_m: 4.0,
    }
}

fn entry(x: f64, y: f64, inward: [i32; 2]) -> Entry {
    Entry {
        at: Point::new(snap(x).unwrap(), snap(y).unwrap()),
        class: "road".to_owned(),
        road: Some("road-1".to_owned()),
        inward,
    }
}

#[test]
fn every_water_class_is_crossed_only_by_a_bridge() {
    let height = Grid::filled(N, N, 10.0);
    let mut water = Grid::filled(N, N, 0_u8);
    water.set(5, 4, 1);
    water.set(5, 6, 2);
    water.set(5, 8, 3);
    let owned = settlement_terrain(&height, &water);
    let params = roads(&RoadsParams::default(), 40.0);
    let cost = StepCost::new(owned.terrain(), &params, &frame());
    let at = |r: usize, c: usize| r * N + c;
    for c in [4, 6, 8] {
        assert!(cost.is_water(at(5, c)), "{c}");
        assert_eq!(cost.step(at(4, c), at(5, c), RoadClass::Main), None);
        assert!(!cost.is_stream(at(5, c)));
    }
    assert!(!cost.is_water(at(5, 5)));
    // A bridge over one cell of each.
    assert!(cost.bridges(at(4, 4)).iter().any(|&(to, _)| to == at(6, 4)));
}

#[test]
fn a_set_max_bridge_span_is_refused_and_bridge_max_m_sets_it() {
    let set = RoadsParams {
        max_bridge_span_m: 10.0,
        ..RoadsParams::default()
    };
    let err = check("s", &set, 40.0).unwrap_err();
    assert_eq!(err.parameter.as_deref(), Some("route.max_bridge_span_m"));
    assert!(check("s", &RoadsParams::default(), 40.0).is_ok());
    assert!((roads(&RoadsParams::default(), 25.0).max_bridge_span_m - 25.0).abs() < 1e-12);
}

#[test]
fn an_entry_on_water_starts_across_a_bridge_within_reach() {
    let height = Grid::filled(N, N, 10.0);
    let water =
        Grid::from_vec(N, N, (0..N * N).map(|i| u8::from(i % N < 3) * 2).collect()).unwrap();
    let owned = settlement_terrain(&height, &water);
    let params = roads(&RoadsParams::default(), 40.0);
    let cost = StepCost::new(owned.terrain(), &params, &frame());
    let e = entry(0.0, 22.0, [1, 0]);
    let s = start(&e, &cost, &frame(), 40.0).unwrap().unwrap();
    assert_eq!(s.cell, 5 * N + 3);
    assert_eq!(s.bridge_to, Some(centre(&frame(), 5 * N + 3).unwrap()));
    // Beyond reach: none.
    assert_eq!(start(&e, &cost, &frame(), 10.0).unwrap(), None);
    // On land: its own cell.
    let dry = entry(30.0, 0.0, [0, 1]);
    let s = start(&dry, &cost, &frame(), 40.0).unwrap().unwrap();
    assert_eq!((s.cell, s.bridge_to), (7, None));
}

#[test]
fn lines_split_at_bridges_and_drop_collinear_points() {
    let height = Grid::filled(N, N, 10.0);
    let mut water = Grid::filled(N, N, 0_u8);
    water.set(2, 6, 2);
    let owned = settlement_terrain(&height, &water);
    let params = roads(&RoadsParams::default(), 40.0);
    let cost = StepCost::new(owned.terrain(), &params, &frame());
    let cells = [
        2 * N,
        2 * N + 1,
        2 * N + 2,
        2 * N + 3,
        2 * N + 4,
        2 * N + 5,
        2 * N + 7,
        2 * N + 8,
    ];
    let from = Point::new(0, snap(10.0).unwrap());
    let s = Start {
        cell: cells[0],
        bridge_to: None,
    };
    let got = lines(from, &s, &cells, &cost, &frame()).unwrap();
    let p = |x: f64| Point::new(snap(x).unwrap(), snap(10.0).unwrap());
    assert_eq!(
        got,
        [
            RouteLine {
                points: vec![p(0.0), p(22.0)],
                bridge: false
            },
            RouteLine {
                points: vec![p(22.0), p(30.0)],
                bridge: true
            },
            RouteLine {
                points: vec![p(30.0), p(34.0)],
                bridge: false
            },
        ]
    );
}

#[test]
fn an_end_extension_after_a_bridge_is_a_line_of_its_own() {
    let height = Grid::filled(N, N, 10.0);
    let mut water = Grid::filled(N, N, 0_u8);
    water.set(2, 6, 2);
    let owned = settlement_terrain(&height, &water);
    let params = roads(&RoadsParams::default(), 40.0);
    let cost = StepCost::new(owned.terrain(), &params, &frame());
    let p = |x: f64, y: f64| Point::new(snap(x).unwrap(), snap(y).unwrap());
    let s = Start {
        cell: 2 * N + 4,
        bridge_to: None,
    };
    // The way ends with the bridge over (2, 6): the extension to the street starts after it.
    let cells = [2 * N + 4, 2 * N + 5, 2 * N + 7];
    let to = p(30.0, 13.0);
    let got = lines_to(p(18.0, 10.0), &s, &cells, Some(to), &cost, &frame()).unwrap();
    assert_eq!(
        got,
        [
            RouteLine {
                points: vec![p(18.0, 10.0), p(22.0, 10.0)],
                bridge: false
            },
            RouteLine {
                points: vec![p(22.0, 10.0), p(30.0, 10.0)],
                bridge: true
            },
            RouteLine {
                points: vec![p(30.0, 10.0), to],
                bridge: false
            },
        ]
    );
    // Without a bridge at the end the extension continues the last line.
    let dry = [2 * N, 2 * N + 1];
    let s = Start {
        cell: 2 * N,
        bridge_to: None,
    };
    let got = lines_to(p(2.0, 10.0), &s, &dry, Some(p(6.0, 13.0)), &cost, &frame()).unwrap();
    assert_eq!(
        got,
        [RouteLine {
            points: vec![p(2.0, 10.0), p(6.0, 10.0), p(6.0, 13.0)],
            bridge: false
        }]
    );
}
