//! Tests of the interior features on stacked levels (P30 spec §5.11), on the run of
//! `hand_graph_levels` through the public run path.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::RunManifest;
use crate::stages::interior::hand_graph::levels::run_outputs;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The features of a finished run, as JSON.
fn features_of(
    dir: &Path,
    manifest: &RunManifest,
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let file = manifest
        .outputs
        .get("features")
        .ok_or("no features output")?;
    let json: Value = serde_json::from_slice(&std::fs::read(dir.join(file))?)?;
    Ok(json["features"].as_array().ok_or("no features")?.clone())
}

fn kind_of(f: &Value) -> &str {
    f["properties"]["kind"].as_str().unwrap_or("")
}

fn text<'a>(f: &'a Value, name: &str) -> &'a str {
    f["properties"][name].as_str().unwrap_or("")
}

fn id(f: &Value) -> &str {
    f["id"].as_str().unwrap_or("")
}

fn by_id(features: &[Value]) -> BTreeMap<&str, &Value> {
    features.iter().map(|f| (id(f), f)).collect()
}

// AC: CE-79.1
#[test]
fn every_feature_of_a_run_with_levels_has_its_level() -> TestResult {
    let (dir, manifest) = run_outputs("passes")?;
    let features = features_of(dir.path(), &manifest)?;
    assert!(features.len() > 10, "{} features", features.len());
    for f in &features {
        let level = text(f, "level");
        assert!(["ground", "upper"].contains(&level), "{}: {level}", id(f));
    }
    let all = by_id(&features);
    // A door and a same-level connection carry their rooms' level.
    for f in features.iter().filter(|f| kind_of(f) == "door") {
        let room = f["properties"]["rooms"][0].as_str().unwrap_or("");
        assert_eq!(text(f, "level"), text(all[room], "level"), "{}", id(f));
    }
    Ok(())
}

// AC: CE-79.1
#[test]
fn link_features_follow_the_format() -> TestResult {
    let (dir, manifest) = run_outputs("passes")?;
    let features = features_of(dir.path(), &manifest)?;
    let all = by_id(&features);
    let elevation = |level: &str| if level == "upper" { 6.0 } else { 0.0 };
    let mut types: Vec<&str> = Vec::new();
    for link in features.iter().filter(|f| kind_of(f) == "link") {
        let ty = text(link, "type");
        types.push(ty);
        let (from, to) = (text(link, "from_level"), text(link, "to_level"));
        let want = if ty == "drop" {
            ("upper", "ground")
        } else {
            ("ground", "upper")
        };
        assert_eq!((from, to), want, "{ty}");
        assert_eq!(text(link, "level"), from, "{ty}");
        // The first room lies on `from_level`.
        let rooms = link["properties"]["rooms"].as_array().ok_or("no rooms")?;
        assert_eq!(rooms.len(), 2);
        let first = rooms[0].as_str().unwrap_or("");
        assert_eq!(text(all[first], "level"), from, "{ty}: the first room");
        let second = rooms[1].as_str().unwrap_or("");
        assert_eq!(text(all[second], "level"), to, "{ty}: the second room");
        // A Point at the patch, at the height of `from_level`.
        assert_eq!(link["geometry"]["type"], "Point");
        let at = link["geometry"]["coordinates"]
            .as_array()
            .ok_or("no point")?;
        assert_eq!(at.len(), 3);
        assert_eq!(at[2].as_f64(), Some(elevation(from)), "{ty}");
        // The connection names it back and has no door.
        let connection = all[text(link, "connection")];
        assert_eq!(kind_of(connection), "connection");
        assert_eq!(text(connection, "link"), id(link));
        assert!(connection["properties"].get("door").is_none());
        let open = if ty == "drop" { "oneway" } else { "open" };
        assert_eq!(text(connection, "type"), open);
        // The connection's level is that of its `from` room (c.a for a two-way link).
        let origin = connection["properties"]["from"].as_str().unwrap_or("");
        assert_eq!(
            text(connection, "level"),
            text(all[origin], "level"),
            "{ty}"
        );
    }
    types.sort_unstable();
    assert_eq!(types, ["drop", "ladder", "lift", "stair"]);
    let ids: Vec<&str> = features
        .iter()
        .filter(|f| kind_of(f) == "link")
        .map(id)
        .collect();
    assert_eq!(ids, ["link-1", "link-2", "link-3", "link-4"]);
    Ok(())
}

// AC: CE-79.1
#[test]
fn a_stair_down_from_the_lower_room_id_keeps_its_levels_consistent() -> TestResult {
    let (dir, manifest) = run_outputs("stair_down")?;
    let features = features_of(dir.path(), &manifest)?;
    let all = by_id(&features);
    let link = features
        .iter()
        .find(|f| kind_of(f) == "link")
        .ok_or("no link")?;
    assert_eq!(text(link, "from_level"), "ground");
    let connection = all[text(link, "connection")];
    // Room 1 (the lower id) lies upstairs; the connection still carries the link's level.
    assert_eq!(text(connection, "level"), text(link, "level"));
    assert_eq!(text(connection, "level"), "ground");
    let from = connection["properties"]["from"].as_str().unwrap_or("");
    assert_eq!(text(all[from], "level"), "ground");
    assert_eq!(
        connection["properties"]["to"],
        link["properties"]["rooms"][1]
    );
    Ok(())
}

// AC: CE-79.1
#[test]
fn route_parts_per_level() -> TestResult {
    let (dir, manifest) = run_outputs("passes")?;
    let features = features_of(dir.path(), &manifest)?;
    let routes: Vec<&Value> = features.iter().filter(|f| kind_of(f) == "route").collect();
    // Up the stair, down the ladder, into the goal: ground, upper, ground.
    let levels: Vec<&str> = routes.iter().map(|r| text(r, "level")).collect();
    assert_eq!(levels, ["ground", "upper", "ground"]);
    let parts: Vec<i64> = routes
        .iter()
        .map(|r| r["properties"]["part"].as_i64().unwrap_or(0))
        .collect();
    assert_eq!(parts, [1, 2, 3]);
    let all = by_id(&features);
    for r in &routes {
        assert_eq!(text(r, "type"), "critical");
        let z = if text(r, "level") == "upper" {
            6.0
        } else {
            0.0
        };
        let line = r["geometry"]["coordinates"].as_array().ok_or("no line")?;
        assert!(line.len() >= 2);
        assert!(line.iter().all(|p| p[2].as_f64() == Some(z)));
        assert!(r["properties"]["length_m"].as_f64().unwrap_or(0.0) > 0.0);
        for room in r["properties"]["rooms"].as_array().ok_or("no rooms")? {
            assert_eq!(
                text(all[room.as_str().unwrap_or("")], "level"),
                text(r, "level")
            );
        }
    }
    // Consecutive parts meet at a link: their last and first rooms are the link's two rooms.
    let links: Vec<Vec<&str>> = features
        .iter()
        .filter(|f| kind_of(f) == "link")
        .map(|l| {
            l["properties"]["rooms"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default()
        })
        .collect();
    for pair in routes.windows(2) {
        let end = |r: &Value, last: bool| {
            let rooms = r["properties"]["rooms"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let room = if last { rooms.last() } else { rooms.first() };
            room.and_then(Value::as_str).unwrap_or("").to_owned()
        };
        let (a, b) = (end(pair[0], true), end(pair[1], false));
        assert!(
            links
                .iter()
                .any(|l| l.contains(&a.as_str()) && l.contains(&b.as_str())),
            "{a} and {b} are not the two rooms of a link"
        );
    }
    Ok(())
}

// AC: CE-79.1
#[test]
fn one_level_route_has_no_part() -> TestResult {
    let recipes = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/recipes")];
    let dir = tempfile::tempdir()?;
    let request = crate::RunRequest {
        recipe: "fixture-interior".to_owned(),
        seed: 1,
        inputs: serde_json::Map::new(),
        from: None,
        notes: Vec::new(),
        options: crate::RunOptions::default(),
    };
    let manifest = crate::run(
        &request,
        &recipes,
        dir.path(),
        &mut |_: &crate::Progress| {},
        &crate::CancelToken::new(),
    )?;
    let features = features_of(dir.path(), &manifest)?;
    let routes: Vec<&Value> = features.iter().filter(|f| kind_of(f) == "route").collect();
    assert_eq!(routes.len(), 1);
    assert!(routes[0]["properties"].get("part").is_none());
    assert!(routes[0]["properties"].get("level").is_none());
    assert!(
        features
            .iter()
            .all(|f| f["properties"].get("level").is_none())
    );
    assert!(features.iter().all(|f| kind_of(f) != "link"));
    Ok(())
}

// AC: CE-79.1
#[test]
fn the_summary_counts_the_link_types() -> TestResult {
    let (dir, manifest) = run_outputs("passes")?;
    let file = manifest.outputs.get("package").ok_or("no package")?;
    let package = theos_map_format::read(std::io::BufReader::new(std::fs::File::open(
        dir.path().join(file),
    )?))?;
    let counts = &package.manifest.summary["features"];
    // The summary counts by type name, whatever the kind: the hand graph's two `lift` rooms
    // count with its lift link.
    let features = features_of(dir.path(), &manifest)?;
    let of = |ty: &str| features.iter().filter(|f| text(f, "type") == ty).count();
    for (ty, links) in [("stair", 1), ("ladder", 1), ("lift", 1), ("drop", 1)] {
        let at_least = u64::try_from(of(ty))?;
        assert!(at_least >= links, "{ty}");
        assert_eq!(
            counts[ty].as_u64(),
            Some(at_least),
            "features.{ty}: {counts}"
        );
    }
    assert_eq!(counts["stair"].as_u64(), Some(1));
    Ok(())
}
