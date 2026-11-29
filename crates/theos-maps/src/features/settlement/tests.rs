//! The settlement features: properties, references and the end-to-end run. Everything here is
//! synthetic.

use std::collections::BTreeSet;

use geojson::{Feature as Gj, FeatureCollection, GeoJson};
use serde_json::{Value, json};

use super::*;
use crate::features::Geometry;
use crate::kernels::geometry::lattice::{Point, Polygon, snap};
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::values::{Gate, GateKind, Parcel, ParcelUse, Parcels, Wall};
use crate::world::{Layer, MapFrame, World};

fn at(x: f64, y: f64) -> Point {
    Point::new(snap(x).unwrap(), snap(y).unwrap())
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon {
    Polygon {
        outer: vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)],
        holes: Vec::new(),
    }
}

fn put<T: ValueType + crate::world::WorldValue + 'static>(world: &mut World, name: &str, v: T) {
    world.insert(name, Layer::Value(Box::new(v))).unwrap();
}

/// One of each kind: a main street cut by a lane (two parts), two parcels, a building and a
/// landmark on the first, a wall with a tower, a gate on the main street and a water gate.
fn world() -> World {
    let mut world = World::new(MapFrame {
        rows: 20,
        cols: 20,
        cell_m: 4.0,
    });
    let mut graph = StreetGraph::new();
    let main = graph
        .add_line(
            &[at(0.0, 40.0), at(80.0, 40.0)],
            StreetClass::MainStreet,
            6.0,
            false,
            "test",
            Some("road-7"),
        )
        .unwrap();
    graph
        .add_line(
            &[at(40.0, 0.0), at(40.0, 80.0)],
            StreetClass::Lane,
            3.0,
            true,
            "test",
            None,
        )
        .unwrap();
    put(&mut world, "street_graph", graph);
    let parcel = |use_, street, polygon| Parcel {
        polygon,
        use_,
        street,
        block: 0,
    };
    put(
        &mut world,
        "parcels",
        Parcels {
            parcels: vec![
                parcel(
                    ParcelUse::Landmark,
                    Some(main),
                    rect(44.0, 44.0, 60.0, 60.0),
                ),
                parcel(ParcelUse::Yard, None, rect(44.0, 62.0, 60.0, 70.0)),
            ],
        },
    );
    let mut set = FeatureSet::default();
    let building = set.add(Feature {
        kind: "building",
        ty: "building".to_owned(),
        geometry: Geometry::Polygon(vec![vec![[46.0, 46.0], [58.0, 46.0], [58.0, 58.0]]]),
        props: props([
            ("use", Prop::Text("inn".to_owned())),
            ("storeys", Prop::Int(2)),
            ("height_m", Prop::Num(8.0)),
            (
                "parcel",
                Prop::Item {
                    list: PARCELS,
                    index: 0,
                },
            ),
        ]),
    });
    set.add(Feature::point(
        "landmark",
        "inn",
        [52.0, 52.0],
        props([
            ("name", Prop::Text("Test Inn".to_owned())),
            ("building", Prop::Ref(building)),
        ]),
    ));
    put(&mut world, "features", set);
    put(
        &mut world,
        "wall",
        Wall {
            ring: rect(10.0, 10.0, 70.0, 70.0).outer,
            band: rect(9.0, 9.0, 71.0, 71.0),
            thickness_m: 2.0,
            height_m: 6.0,
            gates: vec![
                Gate {
                    at: at(70.0, 40.0),
                    kind: GateKind::Gate,
                    edge: Some(main),
                },
                Gate {
                    at: at(40.0, 10.0),
                    kind: GateKind::WaterGate,
                    edge: None,
                },
            ],
            towers: vec![at(10.0, 10.0)],
        },
    );
    world
}

fn built(world: &World) -> FeatureCollection {
    build(world, IdScheme::ByType).unwrap().0
}

fn of<'a>(fc: &'a FeatureCollection, kind: &str, ty: &str) -> Vec<&'a Gj> {
    fc.features
        .iter()
        .filter(|f| {
            let p = f.properties.as_ref().unwrap();
            p["kind"] == kind && p["type"] == ty
        })
        .collect()
}

fn props_of(f: &Gj) -> &serde_json::Map<String, Value> {
    f.properties.as_ref().unwrap()
}

fn id(f: &Gj) -> String {
    match f.id.as_ref().unwrap() {
        geojson::feature::Id::String(s) => s.clone(),
        geojson::feature::Id::Number(n) => n.to_string(),
    }
}

#[test]
fn every_settlement_feature_has_its_properties() {
    let fc = built(&world());
    let main = of(&fc, "street", "main-street");
    assert_eq!(
        main.len(),
        1,
        "the two parts of the main street are one feature"
    );
    let p = props_of(main[0]);
    assert_eq!(p["entry"], "road-7");
    assert_eq!(p["width_m"], 6.0);
    assert_eq!(p["length_m"], 80.0);
    assert_eq!(p["bridge"], false);
    for key in ["from", "to"] {
        assert!(p[key].as_str().unwrap().starts_with("node-"), "{key}");
    }
    assert_ne!(p["from"], p["to"]);
    let lane = props_of(of(&fc, "street", "lane")[0]);
    assert_eq!(lane["bridge"], true);
    assert!(!lane.contains_key("entry"));

    let house = props_of(of(&fc, "parcel", "landmark")[0]);
    assert_eq!(house["area_m2"], 256.0);
    assert!(house.contains_key("street"));
    let yard = props_of(of(&fc, "parcel", "yard")[0]);
    assert_eq!(yard["area_m2"], 128.0);
    assert!(!yard.contains_key("street"));

    let building = props_of(of(&fc, "building", "building")[0]);
    for key in ["use", "storeys", "height_m", "parcel"] {
        assert!(building.contains_key(key), "{key}");
    }
    let landmark = props_of(of(&fc, "landmark", "inn")[0]);
    assert!(landmark.contains_key("name") && landmark.contains_key("building"));

    let wall = props_of(of(&fc, "wall", "wall")[0]);
    assert_eq!(
        (wall["height_m"].clone(), wall["thickness_m"].clone()),
        (json!(6.0), json!(2.0))
    );
    assert!(props_of(of(&fc, "wall", "tower")[0]).contains_key("wall"));
    let gate = props_of(of(&fc, "gate", "gate")[0]);
    assert!(gate.contains_key("wall") && gate.contains_key("street"));
    let water = props_of(of(&fc, "gate", "water-gate")[0]);
    assert!(water.contains_key("wall") && !water.contains_key("street"));
}

#[test]
fn references_resolve_to_ids() {
    let fc = built(&world());
    let ids: BTreeSet<String> = fc.features.iter().map(id).collect();
    assert_eq!(ids.len(), fc.features.len(), "ids are unique");
    let building = props_of(of(&fc, "building", "building")[0]);
    assert_eq!(building["parcel"], "landmark-1");
    assert_eq!(
        props_of(of(&fc, "landmark", "inn")[0])["building"],
        id(of(&fc, "building", "building")[0])
    );
    assert_eq!(
        props_of(of(&fc, "gate", "gate")[0])["street"],
        "main-street-1"
    );
    assert_eq!(
        props_of(of(&fc, "parcel", "landmark")[0])["street"],
        "main-street-1"
    );
    assert_eq!(props_of(of(&fc, "wall", "tower")[0])["wall"], "wall-1");
}

#[test]
fn no_block_feature_and_no_parent_settlement() {
    let fc = built(&world());
    assert!(fc.features.iter().all(|f| {
        let kind = props_of(f)["kind"].as_str().unwrap().to_owned();
        kind != "block" && kind != "settlement"
    }));
    for f in &fc.features {
        assert!(TYPES.contains(&(
            props_of(f)["kind"].as_str().unwrap(),
            props_of(f)["type"].as_str().unwrap()
        )));
    }
}

#[test]
fn a_gate_on_a_missing_street_is_an_error() {
    let mut world = world();
    let mut wall = world.value::<Wall>("wall").unwrap().clone();
    wall.gates[0].edge = Some(99);
    put(&mut world, "wall", wall);
    assert!(matches!(
        build(&world, IdScheme::ByType),
        Err(FeaturesError::UnknownStreet { line: 99, .. })
    ));
}

/// A town-1 child run end to end: the package's features parse, the kinds are there, every
/// reference names an existing id and ids are unique.
#[test]
fn slow_town_1_run_writes_resolved_features() {
    use crate::progress::CancelToken;
    use crate::runner::RunOptions;
    use crate::stages::settlement::buildings::tests::TOWN_RECIPE;
    let parent_dir = tempfile::tempdir().unwrap();
    let request = |recipe: &str, from: Option<std::path::PathBuf>, inputs| crate::RunRequest {
        recipe: recipe.to_owned(),
        seed: 1,
        inputs,
        from,
        notes: Vec::new(),
        options: RunOptions::default(),
    };
    let parent = crate::run(
        &request("fixture-small", None, serde_json::Map::new()),
        &[],
        parent_dir.path(),
        &mut |_| {},
        &CancelToken::new(),
    )
    .unwrap();
    let parent_path = parent_dir.path().join(&parent.outputs["package"]);
    let recipes = tempfile::tempdir().unwrap();
    // the package needs the settlement layers, so the probe runs the fields stage too (P29 Task 29)
    let recipe = format!(
        "{TOWN_RECIPE}
[[stage]]
id = \"fields\"
"
    );
    std::fs::write(recipes.path().join("buildings-probe.toml"), recipe).unwrap();
    let out = tempfile::tempdir().unwrap();
    let mut inputs = serde_json::Map::new();
    inputs.insert("feature".to_owned(), "town-1".into());
    let manifest = crate::run(
        &request("buildings-probe", Some(parent_path), inputs),
        &[recipes.path().to_path_buf()],
        out.path(),
        &mut |_| {},
        &CancelToken::new(),
    )
    .unwrap();
    let text = std::fs::read_to_string(out.path().join(&manifest.outputs["features"])).unwrap();
    let GeoJson::FeatureCollection(fc) = text.parse::<GeoJson>().unwrap() else {
        panic!("features.geojson is not a feature collection");
    };
    let ids: BTreeSet<String> = fc.features.iter().map(id).collect();
    assert_eq!(ids.len(), fc.features.len(), "ids are unique");
    for kind in ["street", "parcel", "building", "landmark", "gate"] {
        assert!(
            fc.features.iter().any(|f| props_of(f)["kind"] == kind),
            "no {kind} feature"
        );
    }
    for f in &fc.features {
        for key in ["street", "parcel", "building", "wall"] {
            if let Some(r) = props_of(f).get(key) {
                assert!(ids.contains(r.as_str().unwrap()), "{} {key}: {r}", id(f));
            }
        }
    }
}
