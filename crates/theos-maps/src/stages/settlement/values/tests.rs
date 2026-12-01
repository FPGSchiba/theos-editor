use super::*;
use crate::stages::settlement::class::CLASSES;
use crate::world::{ValueType, WorldValue};
use serde_json::{Value, json};

#[test]
fn values_hash_as_canonical_json() {
    let site = |r| Site {
        at: Point::new(16, -32),
        class: SettlementClass::Town,
        name: "Ashford".into(),
        population: None,
        r_built_m: r,
        feature: None,
    };
    let neg = site(-0.0).canonical_json().expect("json");
    let pos = site(0.0).canonical_json().expect("json");
    assert_eq!(neg, pos);
    assert_eq!(neg["r_built_m"].to_string(), "0.0");
    assert_eq!(neg["class"], "town");
    assert_eq!(Site::NAME, "site");
}

#[test]
fn zones_name_metres_and_shares() {
    let zones = Zones {
        zones: vec![
            Zone {
                name: "core".into(),
                inner_m: 0.0,
                outer_m: Some(60.0),
            },
            Zone {
                name: "frame".into(),
                inner_m: 60.0,
                outer_m: None,
            },
        ],
    };
    let json = zones.canonical_json().expect("json");
    assert_eq!(json["zones"][1]["outer_m"], Value::Null);
    let m = serde_json::to_value(ZoneSpec::Metres(40.0)).expect("json");
    let s = serde_json::to_value(ZoneSpec::Share(0.5)).expect("json");
    assert_eq!(m, serde_json::json!({"metres": 40.0}));
    assert_eq!(s, serde_json::json!({"share": 0.5}));
    assert_eq!(Zones::NAME, "zones");
}

#[test]
fn every_class_resolves_in_the_class_table() {
    use SettlementClass::*;
    for class in [Hamlet, Village, Town, City] {
        assert!(CLASSES.iter().any(|(n, _)| *n == class.as_str()));
        assert_eq!(
            serde_json::to_value(class).expect("json"),
            json!(class.as_str())
        );
    }
    assert_eq!(CLASSES.len(), 4);
}

#[test]
fn field_names_later_stages_rely_on_are_pinned() {
    let rivers = Rivers {
        rivers: vec![RiverLine {
            line: vec![Point::new(0, 0), Point::new(16, 0)],
            width_m: vec![2.0, 3.0],
            discharge_m3s: vec![0.5, 0.6],
        }],
    };
    let j = rivers.canonical_json().expect("json");
    assert_eq!(j["rivers"][0]["width_m"], json!([2.0, 3.0]));
    assert_eq!(j["rivers"][0]["discharge_m3s"], json!([0.5, 0.6]));
    assert_eq!(j["rivers"][0]["line"][1], json!({"y": 0, "x": 16}));

    let square = Polygon {
        outer: vec![Point::new(0, 0), Point::new(16, 0), Point::new(16, 16)],
        holes: vec![],
    };
    let centre = Centre {
        at: Point::new(1, 2),
        square,
    };
    let j = centre.canonical_json().expect("json");
    assert_eq!(j["at"], json!({"y": 2, "x": 1}));
    assert_eq!(j["square"]["outer"][1], json!({"y": 0, "x": 16}));
    assert_eq!(j["square"]["holes"], json!([]));

    let entries = Entries {
        entries: vec![Entry {
            at: Point::new(0, 5),
            class: "road".into(),
            road: None,
            inward: [1, 0],
        }],
    };
    let j = entries.canonical_json().expect("json");
    assert_eq!(j["entries"][0]["inward"], json!([1, 0]));
    assert_eq!(j["entries"][0]["road"], Value::Null);
}
