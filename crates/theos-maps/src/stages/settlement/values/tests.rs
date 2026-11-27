use super::*;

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
