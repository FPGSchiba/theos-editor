//! The built-in settlement recipes and child maps (spec P29 §5.16, §5.19): CE-78.1 and CE-78.2.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use theos_map_format::{
    DType, FORMAT, FORMAT_VERSION, Frame, LayerData, LayerEntry, LayerKey, Manifest, Package,
};
use theos_maps::kernels::num::round_half_even;
use theos_maps::{RunError, describe};

use crate::support::{TestResult, child_request, parent_package, request, run_into};

/// The built-in settlement recipes with the `fixture-small` seed 1 feature each runs on as a
/// child.
const SETTLEMENT_RECIPES: [(&str, &str); 3] = [
    ("village", "village-1"),
    ("market-town", "town-1"),
    ("grid-town", "town-1"),
];

/// The five layers of a settlement package (`docs/map-package.md` §4.4).
const LAYERS: [&str; 5] = ["height", "water", "streets", "buildings", "fields"];

/// The roof colour of `base` (`render/settlement/style.rs`, `ROOF`).
const ROOF: [u8; 3] = [0xb0, 0x5a, 0x3c];

/// The feature kinds of `package`.
fn kinds(package: &Package) -> BTreeSet<String> {
    package
        .features
        .features
        .iter()
        .filter_map(|f| f.properties.as_ref()?.get("kind")?.as_str())
        .map(str::to_owned)
        .collect()
}

/// Checks what CE-78.1 asks of one settlement run, whose outputs are in `dir`.
fn check_settlement(
    label: &str,
    recipe: &str,
    dir: &Path,
    manifest: &theos_maps::RunManifest,
    package: &Package,
) -> TestResult {
    assert_eq!(package.manifest.kind, "settlement", "{label}");
    let names: Vec<&str> = package
        .manifest
        .layers
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(names, LAYERS, "{label}");
    let kinds = kinds(package);
    let mut expected = vec!["street", "parcel", "building", "landmark"];
    if recipe == "market-town" {
        expected.extend(["wall", "gate"]);
    }
    for kind in expected {
        assert!(
            kinds.contains(kind),
            "{label}: no `{kind}` feature in {kinds:?}"
        );
    }
    for role in ["base", "plan"] {
        let file = manifest
            .outputs
            .get(role)
            .ok_or_else(|| format!("{label}: no `{role}`"))?;
        let len = std::fs::metadata(dir.join(file))?.len();
        assert!(len > 0, "{label}: `{role}` is empty");
    }
    Ok(())
}

// AC: CE-78.1
#[test]
fn slow_each_built_in_settlement_recipe_runs_standalone_and_as_a_child() -> TestResult {
    let parent_dir = tempfile::tempdir()?;
    let parent = parent_package(parent_dir.path())?;
    for (recipe, feature) in SETTLEMENT_RECIPES {
        let dir = tempfile::tempdir()?;
        let (manifest, package) = run_into(&request(recipe, 1), dir.path())?;
        check_settlement(
            &format!("{recipe} standalone"),
            recipe,
            dir.path(),
            &manifest,
            &package,
        )?;
        assert_eq!(package.manifest.frame.parent, None, "{recipe} standalone");
        let dir = tempfile::tempdir()?;
        let (manifest, package) =
            run_into(&child_request(recipe, 1, &parent, feature), dir.path())?;
        check_settlement(
            &format!("{recipe} child"),
            recipe,
            dir.path(),
            &manifest,
            &package,
        )?;
        let parent_of = package.manifest.frame.parent.as_ref().ok_or("no parent")?;
        assert_eq!(parent_of.feature, feature, "{recipe} child");
    }
    Ok(())
}

/// The decoded RGBA pixels of a PNG with its width and height.
fn decode(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), Box<dyn std::error::Error>> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("no buffer size")?];
    let info = reader.next_frame(&mut buf)?;
    if info.color_type != png::ColorType::Rgba {
        return Err(format!("base is {:?}, not RGBA", info.color_type).into());
    }
    buf.truncate(info.buffer_size());
    Ok((buf, info.width, info.height))
}

// AC: CE-78.1
#[test]
fn slow_settlement_base_is_frame_exact() -> TestResult {
    let parent_dir = tempfile::tempdir()?;
    let parent = parent_package(parent_dir.path())?;
    let dir = tempfile::tempdir()?;
    let (manifest, package) = run_into(
        &child_request("market-town", 1, &parent, "town-1"),
        dir.path(),
    )?;
    let [rows, cols] = package.manifest.frame.grid;
    let (pixels, width, height) =
        decode(&std::fs::read(dir.path().join(&manifest.outputs["base"]))?)?;
    assert_eq!((width, height), (2 * cols, 2 * rows));
    let key = LayerKey {
        level: None,
        name: "buildings".to_owned(),
    };
    let Some(LayerData::U8(buildings)) = package.layers.get(&key) else {
        return Err("no u8 buildings layer".into());
    };
    let cols = usize::try_from(cols)?;
    let cell = buildings
        .iter()
        .position(|&b| b != 0)
        .ok_or("no building cell")?;
    let (r, c) = (cell / cols, cell % cols);
    // the pixel at the cell's centre: the lower right of its 2 x 2 pixels
    let px = ((2 * r + 1) * 2 * cols + 2 * c + 1) * 4;
    assert_eq!(pixels[px..px + 3], ROOF, "cell ({r}, {c})");
    Ok(())
}

/// The point `[x, y]` m of the feature `id` of `package`.
fn point_of(package: &Package, id: &str) -> Result<[f64; 2], Box<dyn std::error::Error>> {
    let feature = package
        .features
        .features
        .iter()
        .find(|f| matches!(&f.id, Some(geojson::feature::Id::String(s)) if s == id))
        .ok_or_else(|| format!("the parent has no `{id}`"))?;
    let geometry = feature.geometry.as_ref().ok_or("no geometry")?;
    match &geometry.value {
        geojson::GeometryValue::Point { coordinates } => Ok([coordinates[0], coordinates[1]]),
        other => Err(format!("`{id}` is not a point: {other:?}").into()),
    }
}

/// The SHA-256 of the file at `path`, as lower-case hex.
fn sha256_of(path: &Path) -> Result<String, std::io::Error> {
    let digest = Sha256::digest(std::fs::read(path)?);
    Ok(digest.iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    }))
}

// AC: CE-78.2
#[test]
fn slow_a_child_carries_origin_and_parent() -> TestResult {
    let parent_dir = tempfile::tempdir()?;
    let parent = parent_package(parent_dir.path())?;
    let parent_package = theos_map_format::read(std::fs::File::open(&parent)?)?;
    let town = point_of(&parent_package, "town-1")?;
    let dir = tempfile::tempdir()?;
    let (manifest, package) = run_into(
        &child_request("market-town", 1, &parent, "town-1"),
        dir.path(),
    )?;
    // a town's window is 1,600 m of 4 m cells, centred on the feature and snapped to whole cells
    let corner = town.map(|p| round_half_even((p - 800.0) / 4.0) * 4.0);
    let frame = &package.manifest.frame;
    assert_eq!(frame.origin_m, Some(corner));
    let of = frame.parent.as_ref().ok_or("no parent")?;
    assert_eq!(of.package_sha256, sha256_of(&parent)?);
    assert_eq!(of.feature, "town-1");
    assert_eq!(manifest.frame.origin_m, Some(corner));
    Ok(())
}

/// The bytes of the package of `request` run into a new folder.
fn package_bytes(request: &theos_maps::RunRequest) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let (manifest, _) = run_into(request, dir.path())?;
    Ok(std::fs::read(
        dir.path().join(&manifest.outputs["package"]),
    )?)
}

// AC: CE-78.2
#[test]
fn slow_the_same_parent_feature_seed_and_inputs_give_the_same_child() -> TestResult {
    let parent_dir = tempfile::tempdir()?;
    let parent = parent_package(parent_dir.path())?;
    let first = package_bytes(&child_request("market-town", 1, &parent, "town-1"))?;
    let again = package_bytes(&child_request("market-town", 1, &parent, "town-1"))?;
    assert!(first == again, "two runs gave different package bytes");
    let seed_2 = package_bytes(&child_request("market-town", 2, &parent, "town-1"))?;
    assert!(first != seed_2, "seed 2 gave the same bytes");
    Ok(())
}

/// A child's package bytes with its frame's `origin_m`.
type BytesAndOrigin = (Vec<u8>, Option<[f64; 2]>);

/// The package bytes and origin of `market-town` seed 1 from `parent` on `feature`.
fn child_bytes_and_origin(
    parent: &Path,
    feature: &str,
) -> Result<BytesAndOrigin, Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let (manifest, package) = run_into(
        &child_request("market-town", 1, parent, feature),
        dir.path(),
    )?;
    let bytes = std::fs::read(dir.path().join(&manifest.outputs["package"]))?;
    Ok((bytes, package.manifest.frame.origin_m))
}

// AC: CE-78.2
#[test]
fn slow_another_feature_of_the_same_parent_gives_another_child() -> TestResult {
    let parent_dir = tempfile::tempdir()?;
    let parent = synthetic_parent(parent_dir.path())?;
    let run = |feature: &str| child_bytes_and_origin(&parent, feature);
    let (first, first_origin) = run("town-1")?;
    let (again, _) = run("town-1")?;
    assert!(
        first == again,
        "the same feature twice gave different bytes"
    );
    let (other, other_origin) = run("town-2")?;
    assert!(first != other, "town-2 gave the bytes of town-1");
    assert_ne!(first_origin, other_origin);
    Ok(())
}

/// The cells along each side of the synthetic parent.
const SIDE: u32 = 16;
/// The cell edge of the synthetic parent, m: 16 cells of 250 m make 4 km.
const PARENT_CELL_M: f64 = 250.0;

/// A layer entry of the synthetic parent: `SIDE` x `SIDE` cells, hashes filled in by the writer.
fn entry(name: &str, dtype: DType) -> LayerEntry {
    LayerEntry {
        name: name.to_owned(),
        file: String::new(),
        dtype,
        shape: [SIDE, SIDE],
        sha256: String::new(),
        description: "synthetic".to_owned(),
        units: None,
        scale: None,
        offset: None,
        legend: None,
        min: None,
        max: None,
        level: None,
    }
}

/// A point feature of the synthetic parent.
fn feature(id: &str, kind: &str, ty: &str, at: [f64; 2]) -> geojson::Feature {
    shaped(id, kind, ty, geojson::GeometryValue::new_point(at.to_vec()))
}

/// A feature of the synthetic parent with the geometry `value`.
fn shaped(id: &str, kind: &str, ty: &str, value: geojson::GeometryValue) -> geojson::Feature {
    let mut props = geojson::JsonObject::new();
    props.insert("kind".to_owned(), kind.into());
    props.insert("type".to_owned(), ty.into());
    geojson::Feature {
        bbox: None,
        geometry: Some(geojson::Geometry::new(value)),
        id: Some(geojson::feature::Id::String(id.to_owned())),
        properties: Some(props),
        foreign_members: None,
    }
}

/// A synthetic 4 km parent package (not canon), written into `dir`: dry ground rising gently
/// to the east, two towns `town-1` (x 1,100 m) and `town-2` (x 2,900 m) on one east-west road
/// `road-1` (y 2,000 m), and a ruin `ruin-1`. Both towns' windows lie inside the parent.
fn synthetic_parent(dir: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let layer = |name: &str| LayerKey {
        level: None,
        name: name.to_owned(),
    };
    let side = usize::try_from(SIDE)?;
    let cells = side * side;
    // 100 m at the west edge, rising 1 m per 250 m cell (0.4 %) to the east
    let height: Vec<f32> = (0..cells)
        .map(|i| 100.0 + f32::from(u16::try_from(i % side).unwrap_or(0)))
        .collect();
    let package = Package {
        manifest: Manifest {
            format: FORMAT.to_owned(),
            format_version: FORMAT_VERSION.to_owned(),
            generator: "test@0".to_owned(),
            requires: Vec::new(),
            kind: "terrain".to_owned(),
            recipe_id: "synthetic-parent".to_owned(),
            recipe: serde_json::json!({}),
            seed: 1,
            inputs: serde_json::Map::new(),
            frame: Frame {
                size_m: [4000.0, 4000.0],
                cell_m: PARENT_CELL_M,
                grid: [SIDE, SIDE],
                origin_m: None,
                parent: None,
                levels: None,
                edges: None,
                outline: None,
                hole: None,
            },
            layers: vec![entry("height", DType::F32), entry("water", DType::U8)],
            features: String::new(),
            results: serde_json::Map::new(),
            summary: serde_json::json!({}),
        },
        features: geojson::FeatureCollection {
            bbox: None,
            features: vec![
                feature("town-1", "settlement", "town", [1100.0, 2000.0]),
                feature("town-2", "settlement", "town", [2900.0, 2000.0]),
                feature("ruin-1", "poi", "ruin", [1000.0, 3000.0]),
                shaped(
                    "road-1",
                    "road",
                    "road",
                    geojson::GeometryValue::new_line_string(vec![
                        vec![0.0, 2000.0],
                        vec![4000.0, 2000.0],
                    ]),
                ),
            ],
            foreign_members: None,
        },
        layers: [
            (layer("height"), LayerData::F32(height)),
            (layer("water"), LayerData::U8(vec![0; cells])),
        ]
        .into(),
    };
    let path = dir.join("parent.theosmap");
    theos_map_format::write(&package, std::fs::File::create(&path)?)?;
    Ok(path)
}

/// A folder holding `settle-child-only`: the built-in `village` without `site_terrain`, so it
/// runs only as a child (synthetic, not canon). Derived in the test, so it never drifts from
/// `village` and the sweeps over the fixture folder plan no recipe without a frame.
fn child_only_village() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("recipes");
    let mut table: toml::Table = std::fs::read_to_string(folder.join("village.toml"))?.parse()?;
    table.insert("id".to_owned(), "settle-child-only".into());
    table.insert("title".to_owned(), "Child-only village (synthetic)".into());
    let stages = table
        .get_mut("stage")
        .and_then(toml::Value::as_array_mut)
        .ok_or("village has no stages")?;
    let before = stages.len();
    stages.retain(|s| s.get("id").and_then(toml::Value::as_str) != Some("site_terrain"));
    assert_eq!(stages.len(), before - 1, "village has one site_terrain");
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("settle-child-only.toml"),
        toml::to_string(&table)?,
    )?;
    Ok(dir)
}

/// The message of a run of `request` that must be refused before any stage runs.
fn refusal(
    request: &theos_maps::RunRequest,
    recipe_dirs: &[PathBuf],
) -> Result<String, Box<dyn std::error::Error>> {
    let out = tempfile::tempdir()?;
    let mut called = false;
    let result = theos_maps::run(
        request,
        recipe_dirs,
        out.path(),
        &mut |_| called = true,
        &theos_maps::CancelToken::new(),
    );
    assert!(!called, "a stage ran");
    match result {
        Err(error @ (RunError::Recipe(_) | RunError::Child(_))) => Ok(error.to_string()),
        Err(other) => Err(format!("expected a refusal, got {other}").into()),
        Ok(_) => Err("the run was not refused".into()),
    }
}

// AC: CE-78.2
#[test]
fn child_runs_are_refused_before_the_run() -> TestResult {
    let parent_dir = tempfile::tempdir()?;
    let parent = synthetic_parent(parent_dir.path())?;

    let child_only = child_only_village()?;
    let mut no_from = request("settle-child-only", 1);
    no_from
        .inputs
        .insert("feature".to_owned(), "village-1".into());
    let message = refusal(&no_from, &[child_only.path().to_owned()])?;
    assert!(message.contains("`from`"), "{message}");

    let message = refusal(&child_request("market-town", 1, &parent, "ruin-1"), &[])?;
    assert!(message.contains("`ruin`"), "{message}");
    assert!(message.contains("town, city"), "{message}");

    let message = refusal(&child_request("market-town", 1, &parent, "town-9"), &[])?;
    assert!(message.contains("`town-9`"), "{message}");
    Ok(())
}

#[test]
fn describe_lists_the_settlement_recipes_with_their_feature_input() -> TestResult {
    let d = describe(&[])?;
    for (id, types) in [
        ("village", &["village", "hamlet"][..]),
        ("market-town", &["town", "city"][..]),
        ("grid-town", &["town", "city"][..]),
    ] {
        let info = d
            .recipes
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| format!("{id} is not described"))?;
        let feature = info.inputs.get("feature").ok_or("no feature input")?;
        assert_eq!(feature["type"], "feature", "{id}");
        assert_eq!(feature["parent_types"], serde_json::json!(types), "{id}");
        let stages: Vec<&str> = info.stages.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(stages.first(), Some(&"local_terrain"), "{id}");
        assert!(stages.contains(&"site_terrain"), "{id}");
        assert_eq!(stages.last(), Some(&"settlement_metrics"), "{id}");
        assert_eq!(stages.contains(&"wall"), id == "market-town", "{id}");
        assert_eq!(
            stages.contains(&"planned_streets"),
            id == "grid-town",
            "{id}"
        );
    }
    Ok(())
}

// Spec P29 §5.16: the recipes declare the constraint set of §5.17.
#[test]
fn the_settlement_recipes_carry_the_market_town_constraints() -> TestResult {
    let expected = [
        ("buildings", [100, 5000]),
        ("street_access_pct", [100, 100]),
        ("street_components", [1, 1]),
        ("entries_connected", [1, 1]),
        ("buildings_on_water", [0, 0]),
        ("buildings_on_street", [0, 0]),
        ("building_overlap_cells", [0, 0]),
        ("buildings_steep", [0, 0]),
        ("landmarks_missing_required", [0, 0]),
    ];
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("recipes");
    for (id, _) in SETTLEMENT_RECIPES {
        let table: toml::Table =
            std::fs::read_to_string(folder.join(format!("{id}.toml")))?.parse()?;
        let constraints = table
            .get("constraints")
            .and_then(toml::Value::as_table)
            .ok_or("no constraints")?;
        assert_eq!(constraints.len(), expected.len(), "{id}");
        for (name, range) in expected {
            let path = format!("stages.settlement_metrics.{name}");
            let got = constraints
                .get(&path)
                .ok_or_else(|| format!("{id}: no constraint {path}"))?;
            assert_eq!(got, &toml::Value::try_from(range)?, "{id} {path}");
        }
    }
    Ok(())
}
