use std::io::Cursor;

use theos_map_format::{Circle, DType, LayerData, LayerKey, Package};

use super::table::{ROADS_LEGEND, ROCK_LEGEND};
use super::{PackageError, RunRecord, TERRAIN_LAYERS, build};
use crate::features::output::build as build_features;
use crate::grid::Grid;
use crate::kind::IdScheme;
use crate::progress::CancelToken;
use crate::recipe::{LoadedRecipe, Plan, RecipeOrigin, parse, plan};
use crate::runner::{RunOptions, execute};
use crate::stage::{MapKind, Registry};
use crate::stages::terrain::grid::FrameValue;
use crate::stages::terrain::roads::RoadClass;
use crate::stages::terrain::rocks::Rock;
use crate::world::{Layer, MapFrame, World};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const WATER_SMALL: &str = include_str!("../../tests/fixtures/recipes/water-small.toml");

/// Runs the recipe and returns what `build` needs.
fn run(seed: u64) -> Result<(World, Plan, LoadedRecipe), Box<dyn std::error::Error>> {
    let loaded = parse(WATER_SMALL, RecipeOrigin::Builtin)?;
    let registry = Registry::builtin();
    let planned = plan(
        &loaded,
        &registry,
        &serde_json::Map::new(),
        crate::recipe::Planning::Standalone,
    )?;
    let done = execute(
        &planned,
        seed,
        &registry,
        &RunOptions::default(),
        None,
        &mut |_| {},
        &CancelToken::new(),
    )?;
    Ok((done.world, planned, loaded))
}

fn package_of(world: &World, plan: &Plan, loaded: &LoadedRecipe) -> Result<Package, PackageError> {
    let features = build_features(world, IdScheme::ByType)
        .map(|f| f.0)
        .unwrap_or_default();
    let inputs = serde_json::json!({"size": "small"})
        .as_object()
        .cloned()
        .unwrap_or_default();
    build(
        world,
        plan,
        RunRecord {
            raw_recipe: &loaded.raw,
            seed: 7,
            inputs: &inputs,
            results: serde_json::json!({"lakes": 2})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            summary: serde_json::json!({"k": 1}),
            features,
        },
    )
}

fn names(package: &Package) -> Vec<&str> {
    package
        .manifest
        .layers
        .iter()
        .map(|l| l.name.as_str())
        .collect()
}

fn key(name: &str) -> LayerKey {
    LayerKey {
        level: None,
        name: name.to_owned(),
    }
}

#[test]
fn the_package_holds_the_standard_terrain_layers_in_order() -> TestResult {
    let (world, planned, loaded) = run(1)?;
    let package = package_of(&world, &planned, &loaded)?;
    let mut expected: Vec<&str> = TERRAIN_LAYERS.iter().map(|l| l.name).collect();
    expected.push("omega");
    assert_eq!(names(&package), expected);
    assert_eq!(
        &expected[..8],
        [
            "height",
            "water_surface",
            "flow_dir",
            "drainage_area",
            "erosion",
            "deposition",
            "discharge",
            "precipitation"
        ]
    );
    assert_eq!(package.layers.len(), expected.len());
    // the legends agree with the enums they describe
    for rock in Rock::ALL {
        assert!(ROCK_LEGEND.contains(&(rock.code().to_string().as_str(), rock.name())));
    }
    for class in RoadClass::ALL {
        assert!(ROADS_LEGEND.contains(&(class.code().to_string().as_str(), class.name())));
    }
    // and hold nothing else (final review round 4, class K)
    assert_eq!(ROCK_LEGEND.len(), Rock::ALL.len());
    assert_eq!(ROADS_LEGEND.len(), RoadClass::ALL.len() + 1);
    assert_eq!(ROADS_LEGEND[0], ("0", "none"));
    Ok(())
}

/// Sets three cells of the world's `void` mask.
fn with_void_cells(world: &mut World) -> TestResult {
    let mut mask = world.mask("void").ok_or("no void mask")?.clone();
    for c in 0..3 {
        mask.set(0, c, true);
    }
    world.insert("void", Layer::Mask(mask))?;
    Ok(())
}

// AC: CE-81.1
#[test]
fn a_package_with_void_requires_it() -> TestResult {
    let (mut world, planned, loaded) = run(1)?;
    with_void_cells(&mut world)?;
    let frame = *world.value::<FrameValue>("frame").ok_or("no frame value")?;
    let package = package_of(&world, &planned, &loaded)?;
    assert_eq!(package.manifest.requires, ["void"]);
    assert_eq!(package.manifest.frame.edges, Some(frame.sides));
    let entry = package
        .manifest
        .layers
        .iter()
        .find(|l| l.name == "void")
        .ok_or("no void entry")?;
    assert_eq!(entry.dtype, DType::U8);
    let mask = world.mask("void").ok_or("no void mask")?;
    let LayerData::U8(data) = &package.layers[&key("void")] else {
        return Err("void is not u8".into());
    };
    let expected: Vec<u8> = mask.as_slice().iter().map(|&on| u8::from(on)).collect();
    assert_eq!(*data, expected);
    assert_eq!(expected.iter().map(|&v| usize::from(v)).sum::<usize>(), 3);
    let mut bytes = Vec::new();
    theos_map_format::write(&package, Cursor::new(&mut bytes))?;
    let back = theos_map_format::read(Cursor::new(bytes))?;
    assert_eq!(back.manifest.requires, ["void"]);
    Ok(())
}

// AC: CE-81.2
#[test]
fn the_manifest_carries_the_declared_circles() -> TestResult {
    let (mut world, planned, loaded) = run(1)?;
    let none = package_of(&world, &planned, &loaded)?;
    assert!(none.manifest.frame.outline.is_none() && none.manifest.frame.hole.is_none());
    let outline = Circle {
        centre_m: [1280.5, 960.25],
        radius_m: 900.0,
    };
    let hole = Circle {
        centre_m: [640.0, 480.0],
        radius_m: 150.5,
    };
    let mut value = *world.value::<FrameValue>("frame").ok_or("no frame value")?;
    value.outline = Some(outline);
    value.hole = Some(hole);
    world.insert("frame", Layer::Value(Box::new(value)))?;
    let package = package_of(&world, &planned, &loaded)?;
    assert_eq!(package.manifest.frame.outline, Some(outline));
    assert_eq!(package.manifest.frame.hole, Some(hole));
    let json = serde_json::to_value(&package.manifest.frame)?;
    assert_eq!(
        json["outline"],
        serde_json::json!({"centre_m": [1280.5, 960.25], "radius_m": 900.0})
    );
    assert_eq!(
        json["hole"],
        serde_json::json!({"centre_m": [640.0, 480.0], "radius_m": 150.5})
    );
    Ok(())
}

#[test]
fn a_package_without_void_lists_no_capability() -> TestResult {
    let (world, planned, loaded) = run(1)?;
    let package = package_of(&world, &planned, &loaded)?;
    assert_eq!(package.manifest.requires, Vec::<String>::new());
    assert!(!names(&package).contains(&"void"));
    assert!(package.manifest.frame.edges.is_some());
    let mut bytes = Vec::new();
    theos_map_format::write(&package, Cursor::new(&mut bytes))?;
    theos_map_format::read(Cursor::new(bytes))?;
    Ok(())
}

#[test]
fn quantised_layers_round_trip_within_half_a_step() -> TestResult {
    let (mut world, planned, loaded) = run(1)?;
    let values: Vec<f64> = (0..64 * 64).map(|i| f64::from(i % 101) / 100.0).collect();
    world.insert("snow", Layer::F64(Grid::from_vec(64, 64, values.clone())?))?;
    let package = package_of(&world, &planned, &loaded)?;
    let mut bytes = Vec::new();
    theos_map_format::write(&package, Cursor::new(&mut bytes))?;
    let back = theos_map_format::read(Cursor::new(bytes))?;
    let LayerData::U8(raw) = &back.layers[&key("snow")] else {
        return Err("snow is not u8".into());
    };
    let scale = back
        .manifest
        .layers
        .iter()
        .find(|l| l.name == "snow")
        .and_then(|l| l.scale);
    let scale = scale.ok_or("no scale")?;
    for (&q, &v) in raw.iter().zip(&values) {
        assert!((f64::from(q) * scale - v).abs() <= 0.5 / 255.0 + 1e-12);
    }
    let height = world.f64("height").ok_or("height")?;
    let LayerData::F32(stored) = &back.layers[&key("height")] else {
        return Err("height is not f32".into());
    };
    for (&s, &h) in stored.iter().zip(height.as_slice()) {
        assert!((f64::from(s) - h).abs() <= h.abs() * 1.2e-7 + 1e-30);
    }
    Ok(())
}

#[test]
fn the_manifest_records_recipe_seed_frame_and_empty_requires() -> TestResult {
    let (world, planned, loaded) = run(1)?;
    let package = package_of(&world, &planned, &loaded)?;
    let m = &package.manifest;
    assert_eq!(m.generator, format!("theos-maps@{}", crate::VERSION));
    assert_eq!(m.requires.len(), 0);
    assert_eq!(m.kind, "terrain");
    assert_eq!(m.recipe_id, "water-small");
    assert_eq!(m.recipe["id"], "water-small");
    assert_eq!(m.seed, 7);
    assert_eq!(m.frame.grid, [64, 64]);
    assert_eq!(m.frame.size_m, [6400.0, 6400.0]);
    assert_eq!(m.frame.cell_m, 100.0);
    assert_eq!(m.inputs["size"], "small");
    assert_eq!(m.results["lakes"], 2);
    assert_eq!(m.summary["k"], 1);
    let water = m.layers.iter().find(|l| l.name == "water").ok_or("water")?;
    assert_eq!(water.dtype, DType::U8);
    assert_eq!(water.legend.as_ref().map(|l| l["3"].as_str()), Some("lake"));
    Ok(())
}

#[test]
fn omega_is_written_only_when_detuning_ran() -> TestResult {
    let (mut world, planned, loaded) = run(1)?;
    assert!(names(&package_of(&world, &planned, &loaded)?).contains(&"omega"));
    world.remove("omega");
    let package = package_of(&world, &planned, &loaded)?;
    assert!(!names(&package).contains(&"omega"));
    assert!(!package.layers.contains_key(&key("omega")));
    Ok(())
}

#[test]
fn the_package_reads_back_with_the_format_crate() -> TestResult {
    let (world, planned, loaded) = run(1)?;
    let package = package_of(&world, &planned, &loaded)?;
    let mut bytes = Vec::new();
    theos_map_format::write(&package, Cursor::new(&mut bytes))?;
    let back = theos_map_format::read(Cursor::new(bytes))?;
    let written = theos_map_format::written_manifest(&package)?;
    assert!(
        written
            .layers
            .iter()
            .all(|l| l.min.is_some() && l.max.is_some())
    );
    assert_eq!(back.manifest, written);
    assert_eq!(back.layers, package.layers);
    assert_eq!(
        back.features.features.len(),
        package.features.features.len()
    );
    let water = &back.layers[&key("water")];
    assert!(matches!(water, LayerData::U8(v) if v.iter().all(|&c| c <= 3)));
    Ok(())
}

#[test]
fn water_classes_let_a_lake_win_over_a_big_river_over_a_stream() -> TestResult {
    let mask = |v: [bool; 4]| -> Result<Layer, Box<dyn std::error::Error>> {
        Ok(Layer::Mask(Grid::from_vec(1, 4, v.to_vec())?))
    };
    let mut small = World::new(MapFrame {
        rows: 1,
        cols: 4,
        cell_m: 1.0,
    });
    let layer = TERRAIN_LAYERS
        .iter()
        .find(|l| l.name == "water")
        .ok_or("water")?;
    let err = super::encode::encode(&small, layer)
        .err()
        .ok_or("encoded")?;
    assert!(matches!(err, PackageError::MissingLayer { layer: "lake" }));
    small.insert("lake", mask([false, false, false, true])?)?;
    small.insert("big_river", mask([false, false, true, true])?)?;
    small.insert("river", mask([false, true, true, true])?)?;
    let data = super::encode::encode(&small, layer)?;
    assert_eq!(data, LayerData::U8(vec![0, 1, 2, 3]));
    Ok(())
}

#[test]
fn a_missing_layer_is_an_error_naming_it() -> TestResult {
    let (mut world, planned, loaded) = run(1)?;
    world.remove("height");
    let err = package_of(&world, &planned, &loaded).err().ok_or("built")?;
    assert!(matches!(
        err,
        PackageError::MissingLayer { layer: "height" }
    ));
    assert!(err.to_string().contains("height"));
    Ok(())
}

// Ledger ruling P3: `needs` lists exactly what `build` reads, with the kind it reads: a world
// holding only those layers builds, and without any one of them it does not.
#[test]
fn the_package_needs_exactly_the_layers_it_reads() -> TestResult {
    let (mut world, planned, loaded) = run(1)?;
    let needs = super::needs(MapKind::Terrain);
    let names: Vec<String> = world.names().map(str::to_owned).collect();
    for name in names {
        if needs.iter().all(|spec| spec.name != name) {
            world.remove(&name);
        }
    }
    package_of(&world, &planned, &loaded)?;
    for spec in &needs {
        let layer = world.remove(spec.name).ok_or(spec.name)?;
        assert_eq!(layer.kind(), spec.kind, "{}", spec.name);
        assert!(
            package_of(&world, &planned, &loaded).is_err(),
            "the package builds without `{}`",
            spec.name
        );
        world.insert(spec.name, layer)?;
    }
    Ok(())
}

#[test]
fn a_grid_beyond_32_bits_is_refused() -> TestResult {
    let (_, planned, loaded) = run(1)?;
    let huge = World::new(MapFrame {
        rows: 1 << 33,
        cols: 1,
        cell_m: 1.0,
    });
    let err = package_of(&huge, &planned, &loaded).err().ok_or("built")?;
    assert!(matches!(err, PackageError::GridTooLarge { .. }));
    Ok(())
}

#[test]
fn roads_are_all_zero_when_the_recipe_has_no_roads_stage() -> TestResult {
    let (mut world, planned, loaded) = run(1)?;
    world.remove("roads");
    let package = package_of(&world, &planned, &loaded)?;
    match package.layers.get(&key("roads")) {
        Some(LayerData::U8(classes)) => {
            assert_eq!(classes.len(), 64 * 64);
            assert!(classes.iter().all(|&c| c == 0));
        }
        other => return Err(format!("expected a u8 roads layer, got {other:?}").into()),
    }
    Ok(())
}

// Spec §5.13: the manifest holds no NaN or infinity. A recipe number no check refuses (a render
// option, say) would otherwise reach the manifest's `recipe` as `null`.
#[test]
fn a_recipe_number_that_is_not_finite_is_refused() -> TestResult {
    let (world, planned, mut loaded) = run(1)?;
    for bad in [f64::NAN, f64::INFINITY] {
        loaded
            .raw
            .insert("probe".to_owned(), toml::Value::Float(bad));
        let err = package_of(&world, &planned, &loaded).err().ok_or("built")?;
        assert!(
            matches!(
                err,
                PackageError::Recipe(theos_map_format::FormatError::JsonNotFinite)
            ),
            "{bad}: {err:?}"
        );
        assert!(err.to_string().contains("recipe"), "{err}");
    }
    Ok(())
}

// Spec §5.3 and `docs/map-package.md` §4.4: the settlement layers in order, with their dtypes,
// units and legends.
#[test]
fn settlement_packages_hold_the_five_layers_with_legends() {
    use super::table::{Source, WATER_LEGEND};
    let layers = crate::kind::table(MapKind::Settlement).layers;
    let names: Vec<&str> = layers.iter().map(|l| l.name).collect();
    assert_eq!(names, ["height", "water", "streets", "buildings", "fields"]);
    let height = &layers[0];
    assert_eq!(height.dtype, DType::F32);
    assert_eq!(height.units, Some("m"));
    assert!(height.legend.is_none());
    assert_eq!(layers[1].legend, Some(WATER_LEGEND));
    let legend = |i: usize| -> Vec<(&str, &str)> { layers[i].legend.unwrap_or(&[]).to_vec() };
    assert_eq!(
        legend(2),
        [
            ("0", "none"),
            ("1", "lane"),
            ("2", "street"),
            ("3", "main-street")
        ]
    );
    assert_eq!(legend(3), [("0", "no"), ("1", "yes")]);
    assert_eq!(
        legend(4),
        [
            ("0", "none"),
            ("1", "field"),
            ("2", "orchard"),
            ("3", "pasture"),
            ("4", "garden"),
            ("5", "yard"),
            ("6", "open ground"),
            ("7", "plaza"),
        ]
    );
    for layer in &layers[1..] {
        assert_eq!(layer.dtype, DType::U8, "{}", layer.name);
        assert_eq!(layer.scale, None, "{}", layer.name);
    }
    assert!(layers.iter().all(|l| l.source == Source::Raster));
}

/// Slow: a `market-town` child of `fixture-small` seed 1 `town-1` run through
/// `theos_maps::run`: the package reads back with `theos_map_format::read` and holds exactly the
/// five settlement layers, with their legends.
#[test]
fn slow_town_1_package_holds_the_five_settlement_layers() -> TestResult {
    let run = crate::full_runs::child_run("market-town", "town-1", 1);
    let package = theos_map_format::read(std::fs::File::open(run.output("package"))?)?;
    assert_eq!(package.manifest.kind, "settlement");
    assert!(package.manifest.frame.edges.is_none() && package.manifest.requires.is_empty());
    let names: Vec<&str> = package
        .manifest
        .layers
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(names, ["height", "water", "streets", "buildings", "fields"]);
    assert_eq!(package.layers.len(), 5);
    for entry in &package.manifest.layers {
        let expected = crate::kind::table(MapKind::Settlement)
            .layers
            .iter()
            .find(|l| l.name == entry.name)
            .ok_or("layer not declared")?;
        assert_eq!(entry.dtype, expected.dtype, "{}", entry.name);
        assert_eq!(
            entry.legend.is_some(),
            expected.legend.is_some(),
            "{}",
            entry.name
        );
    }
    let water = package
        .manifest
        .layers
        .iter()
        .find(|l| l.name == "water")
        .ok_or("water")?;
    assert_eq!(
        water.legend.as_ref().map(|l| l["2"].as_str()),
        Some("river")
    );
    let fields = package
        .manifest
        .layers
        .iter()
        .find(|l| l.name == "fields")
        .ok_or("fields")?;
    assert_eq!(
        fields.legend.as_ref().map(|l| l["7"].as_str()),
        Some("plaza")
    );
    Ok(())
}

fn level(id: &str, elevation_m: f64) -> theos_map_format::Level {
    theos_map_format::Level {
        id: id.to_owned(),
        elevation_m,
        name: None,
    }
}

// AC: CE-79.1
#[test]
fn package_with_levels_writes_each_layer_per_level() -> TestResult {
    let loaded = parse(
        include_str!("../../tests/fixtures/recipes/fixture-interior.toml"),
        RecipeOrigin::Builtin,
    )?;
    let mut planned = plan(
        &loaded,
        &Registry::builtin(),
        &serde_json::Map::new(),
        crate::recipe::Planning::Standalone,
    )?;
    planned.levels = vec![level("ground", 0.0), level("upper", 3.0)];
    let frame = MapFrame {
        rows: 2,
        cols: 3,
        cell_m: 1.0,
    };
    let mut world = World::with_levels(frame, planned.levels.clone());
    for (n, id) in ["ground", "upper"].into_iter().enumerate() {
        let on = n == 1;
        for name in ["walkable", "corridors", "cover", "walls"] {
            world.insert_at(Some(id), name, Layer::Mask(Grid::filled(2, 3, on)))?;
        }
        world.insert_at(
            Some(id),
            "rooms",
            Layer::U32(Grid::filled(2, 3, if on { 2 } else { 1 })),
        )?;
        world.insert_at(Some(id), "links", Layer::U8(Grid::filled(2, 3, 1)))?;
    }
    let package = package_of(&world, &planned, &loaded)?;
    let levels = package
        .manifest
        .frame
        .levels
        .clone()
        .ok_or("no frame.levels")?;
    assert_eq!(levels, planned.levels);
    // every layer once per level, each entry carrying its level
    let listed: Vec<(Option<&str>, &str)> = package
        .manifest
        .layers
        .iter()
        .map(|l| (l.level.as_deref(), l.name.as_str()))
        .collect();
    // `links` exists only on maps with levels and follows the kind's layers
    let per_level = ["walkable", "rooms", "corridors", "cover", "walls", "links"];
    assert_eq!(listed.len(), 2 * per_level.len());
    for id in ["ground", "upper"] {
        for name in per_level {
            assert!(listed.contains(&(Some(id), name)), "{id}/{name}");
        }
    }
    // the format writes the files under `layers/<level>/` and reads them back
    let mut bytes = Vec::new();
    theos_map_format::write(&package, Cursor::new(&mut bytes))?;
    let back = theos_map_format::read(Cursor::new(bytes))?;
    assert_eq!(back.manifest.frame.levels, Some(planned.levels.clone()));
    assert!(back.manifest.layers.iter().all(|l| {
        l.file
            .starts_with(&format!("layers/{}/", l.level.clone().unwrap_or_default()))
    }));
    let key = |id: &str, name: &str| LayerKey {
        level: Some(id.to_owned()),
        name: name.to_owned(),
    };
    assert_eq!(
        back.layers.get(&key("ground", "walkable")),
        Some(&LayerData::U8(vec![0; 6]))
    );
    assert_eq!(
        back.layers.get(&key("upper", "walkable")),
        Some(&LayerData::U8(vec![1; 6]))
    );
    assert_eq!(
        back.layers.get(&key("upper", "rooms")),
        Some(&LayerData::U16(vec![2; 6]))
    );
    let links = back
        .manifest
        .layers
        .iter()
        .find(|l| l.name == "links")
        .ok_or("no links entry")?;
    assert_eq!(
        links
            .legend
            .as_ref()
            .and_then(|l| l.get("5"))
            .map(String::as_str),
        Some("drop landing")
    );
    assert_eq!(
        back.layers.get(&key("ground", "links")),
        Some(&LayerData::U8(vec![1; 6]))
    );
    Ok(())
}
