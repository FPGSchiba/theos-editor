//! Tests of the settlement renders `base` and `plan`. Every world here is synthetic (not canon);
//! the names are stand-ins for generated names.

use std::collections::BTreeSet;
use std::path::PathBuf;

use tiny_skia::Pixmap;

use super::plan::entries;
use super::style;
use crate::features::{Feature, FeatureSet, Prop};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::Polygon;
use crate::progress::CancelToken;
use crate::render::palette::Rgb;
use crate::render::test_support::{TestResult, decode};
use crate::render::truth::{TRUTH_BOTTOM_PX, TRUTH_TOP_PX};
use crate::render::{RenderError, RenderInput, encode_png, render};
use crate::stage::{MapKind, Stage};
use crate::stages::settlement::blocks::Blocks;
use crate::stages::settlement::buildings::Buildings;
use crate::stages::settlement::fields::Fields;
use crate::stages::settlement::main_streets::MainStreets;
use crate::stages::settlement::parcels::Parcels;
use crate::stages::settlement::planned::PlannedStreets;
use crate::stages::settlement::site_plan::SitePlan;
use crate::stages::settlement::test_support::{Town, lattice, run};
use crate::stages::settlement::values::{Gate, GateKind, Site, Wall};
use crate::world::{Layer, MapFrame, World};

/// The landmarks of a market-town, as stage parameters.
const LANDMARKS: &str = "landmarks = [{ type = \"market\", required = true }, \
    { type = \"well\" }, { type = \"shrine\", required = true }, { type = \"inn\" }, \
    { type = \"smithy\" }, { type = \"guardhouse\" }]";

/// A bare `n` x `n` settlement window of 4 m cells: flat, dry, no streets, no buildings.
fn bare(n: usize) -> World {
    let mut world = World::new(MapFrame {
        rows: n,
        cols: n,
        cell_m: 4.0,
    });
    world
        .insert("height", Layer::F64(Grid::filled(n, n, 100.0)))
        .unwrap();
    for name in ["water", "streets", "buildings", "fields"] {
        world
            .insert(name, Layer::U8(Grid::filled(n, n, 0)))
            .unwrap();
    }
    world
}

/// Sets the cells of `rows` x `cols` of the raster `name` to `code`.
fn paint(
    world: &mut World,
    name: &str,
    rows: std::ops::Range<usize>,
    cols: std::ops::Range<usize>,
    code: u8,
) {
    let mut grid = world.u8(name).unwrap().clone();
    for r in rows {
        for c in cols.clone() {
            grid.set(r, c, code);
        }
    }
    world.insert(name, Layer::U8(grid)).unwrap();
}

fn draw(
    kind: &str,
    world: &World,
    features: &FeatureSet,
    title: &str,
) -> Result<Pixmap, RenderError> {
    let cancel = CancelToken::new();
    let input = RenderInput {
        world,
        features,
        options: None,
        cancel: &cancel,
        title: title.to_owned(),
    };
    render(MapKind::Settlement, kind).unwrap()(&input)
}

fn rgb_at(pixmap: &Pixmap, x: u32, y: u32) -> Rgb {
    let px = pixmap.pixel(x, y).unwrap();
    [px.red(), px.green(), px.blue()]
}

/// A synthetic planned town (three main streets from the entries, planned streets, parcels) with
/// its buildings, landmarks and fields, and a wall around it made by hand.
fn town() -> World {
    let town = Town::flat(200, 4.0, 360.0)
        .entry([0.0, 380.0], "road", "road-w")
        .entry([800.0, 428.0], "road", "road-e")
        .entry([412.0, 0.0], "track", "road-n");
    let mut world = town.world();
    for stage in [
        &SitePlan as &dyn Stage,
        &MainStreets,
        &PlannedStreets,
        &Blocks,
        &Parcels,
    ] {
        run(stage, &mut world, "").unwrap();
    }
    run(&Buildings, &mut world, LANDMARKS).unwrap();
    run(&Fields, &mut world, "").unwrap();
    let rect = |a: f64, b: f64| vec![lattice(a, a), lattice(b, a), lattice(b, b), lattice(a, b)];
    let mut hole = rect(104.0, 696.0);
    hole.reverse();
    let wall = Wall {
        ring: rect(102.0, 698.0),
        band: Polygon {
            outer: rect(100.0, 700.0),
            holes: vec![hole],
        },
        thickness_m: 4.0,
        height_m: 6.0,
        gates: vec![
            Gate {
                at: lattice(100.0, 400.0),
                kind: GateKind::Gate,
                edge: None,
            },
            Gate {
                at: lattice(400.0, 700.0),
                kind: GateKind::WaterGate,
                edge: None,
            },
        ],
        towers: vec![lattice(100.0, 100.0), lattice(700.0, 700.0)],
    };
    world.insert("wall", Layer::Value(Box::new(wall))).unwrap();
    world
}

fn features_of(world: &World) -> FeatureSet {
    world.value::<FeatureSet>("features").unwrap().clone()
}

/// Where renders of these tests are saved for a look, when `THEOS_RENDER_OUT` names a folder.
fn save(name: &str, pixmap: &Pixmap) {
    if let Some(dir) = std::env::var_os("THEOS_RENDER_OUT") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), encode_png(pixmap).unwrap()).unwrap();
    }
}

// Spec §5.15: a 400 x 400 window is 800 x 800 pixels, and a footprint covers exactly
// the pixels of its cells.
#[test]
fn base_is_frame_exact() {
    let mut world = bare(400);
    paint(&mut world, "buildings", 100..103, 50..54, 1);
    paint(&mut world, "streets", 10..12, 10..20, 2);
    paint(&mut world, "water", 300..310, 300..310, 3);
    let pixmap = draw("base", &world, &FeatureSet::default(), "").unwrap();
    assert_eq!((pixmap.width(), pixmap.height()), (800, 800));
    // Rows 100..103 and columns 50..54 are pixels y 200..206 and x 100..108.
    for (x, y) in [(100, 200), (107, 205), (100, 205), (107, 200)] {
        assert_eq!(rgb_at(&pixmap, x, y), style::ROOF, "({x}, {y})");
    }
    for (x, y) in [(99, 200), (108, 200), (100, 199), (100, 206), (99, 199)] {
        assert_ne!(rgb_at(&pixmap, x, y), style::ROOF, "({x}, {y})");
    }
    let surface = style::surface(2).unwrap();
    assert_eq!(rgb_at(&pixmap, 20, 20), surface);
    assert_eq!(rgb_at(&pixmap, 39, 23), surface);
    assert_ne!(rgb_at(&pixmap, 40, 20), surface);
    assert_eq!(rgb_at(&pixmap, 600, 600), style::LAKE);
    assert_ne!(rgb_at(&pixmap, 620, 600), style::LAKE);
}

#[test]
fn base_colours_street_surfaces_by_class_and_fields_by_use() {
    let mut world = bare(20);
    paint(&mut world, "streets", 2..3, 2..6, 1);
    paint(&mut world, "streets", 4..5, 2..6, 2);
    paint(&mut world, "streets", 6..7, 2..6, 3);
    paint(&mut world, "fields", 10..12, 10..12, 1);
    paint(&mut world, "water", 15..16, 2..6, 1);
    let pixmap = draw("base", &world, &FeatureSet::default(), "").unwrap();
    let surfaces: Vec<Rgb> = [5, 9, 13]
        .into_iter()
        .map(|y| rgb_at(&pixmap, 6, y))
        .collect();
    assert_eq!(
        surfaces,
        [1, 2, 3].map(|class| style::surface(class).unwrap())
    );
    assert_eq!(rgb_at(&pixmap, 6, 31), style::STREAM);
    // Flat ground: the hillshade is one value, so a field is its colour times that.
    let field = rgb_at(&pixmap, 22, 22);
    let grass = rgb_at(&pixmap, 2, 2);
    assert_ne!(field, grass);
    assert!(field[0] > grass[0] && field[2] < grass[2] + 40);
}

// Spec §5.15: `base` has no text. Names and the site's name change no pixel of it.
#[test]
fn base_has_no_text() {
    let mut world = town();
    let named = features_of(&world);
    let with_names = draw("base", &world, &named, "a title").unwrap();
    let mut bare_set = FeatureSet::default();
    for (_, f) in named.iter() {
        let mut f: Feature = f.clone();
        f.props.remove("name");
        bare_set.add(f);
    }
    let without = draw("base", &world, &bare_set, "").unwrap();
    assert_eq!(
        encode_png(&with_names).unwrap(),
        encode_png(&without).unwrap()
    );
    world.remove("site");
    let no_site = draw("base", &world, &bare_set, "").unwrap();
    assert_eq!(encode_png(&no_site).unwrap(), encode_png(&without).unwrap());
    assert!(
        named
            .of_kind("landmark")
            .any(|(_, f)| matches!(f.props.get("name"), Some(Prop::Text(_)))),
        "the world has landmark names to leave out"
    );
}

#[test]
fn plan_has_a_title_and_legend() -> TestResult {
    let world = town();
    let features = features_of(&world);
    let title = "market-town \u{b7} seed 1 \u{b7} 120 buildings \u{b7} population 600";
    let plan = draw("plan", &world, &features, title)?;
    let base = draw("base", &world, &features, "")?;
    assert_eq!(plan.width(), base.width());
    assert_eq!(
        plan.height(),
        base.height() + TRUTH_TOP_PX + TRUTH_BOTTOM_PX
    );
    save("synthetic-grid-plan.png", &plan);
    // The title is ink in the top margin; without it the margin is empty.
    let untitled = draw("plan", &world, &features, "")?;
    let margin = |p: &Pixmap| {
        (0..p.width())
            .flat_map(|x| (0..TRUTH_TOP_PX).map(move |y| (x, y)))
            .filter(|&(x, y)| rgb_at(p, x, y) != crate::render::truth::MARGIN)
            .count()
    };
    assert!(margin(&plan) > 100, "the title is drawn");
    // The first rows of the margin carry no map: only the town's name may reach into the map.
    assert!(margin(&untitled) < margin(&plan));
    // The legend names what the town has.
    let cancel = CancelToken::new();
    let input = RenderInput {
        world: &world,
        features: &features,
        options: None,
        cancel: &cancel,
        title: String::new(),
    };
    let labels: BTreeSet<String> = entries(&input).into_iter().map(|e| e.label).collect();
    for want in [
        "main street",
        "building",
        "wall",
        "tower",
        "gate",
        "water gate",
        "market",
    ] {
        assert!(labels.contains(want), "{want} in {labels:?}");
    }
    // The legend's panel lies in the lower right corner: that pixel differs from `base` under it.
    let (w, h) = (plan.width() - 8, plan.height() - TRUTH_BOTTOM_PX - 8);
    assert_ne!(rgb_at(&plan, w, h), rgb_at(&base, w, h - TRUTH_TOP_PX));
    Ok(())
}

#[test]
fn plan_draws_a_town_without_a_wall_or_streets() -> TestResult {
    let mut world = bare(40);
    paint(&mut world, "buildings", 10..12, 10..13, 1);
    let plan = draw("plan", &world, &FeatureSet::default(), "t")?;
    assert_eq!(
        (plan.width(), plan.height()),
        (80, 80 + TRUTH_TOP_PX + TRUTH_BOTTOM_PX)
    );
    Ok(())
}

#[test]
fn the_town_name_is_drawn_from_the_site() -> TestResult {
    let mut world = town();
    let features = features_of(&world);
    let named = draw("plan", &world, &features, "")?;
    let mut site = world.value::<Site>("site").unwrap().clone();
    site.name = String::new();
    world.insert("site", Layer::Value(Box::new(site)))?;
    let blank = draw("plan", &world, &features, "")?;
    assert_ne!(named.data(), blank.data());
    Ok(())
}

#[test]
fn every_landmark_type_has_its_own_mark() {
    let mut seen = BTreeSet::new();
    for (kind, ty) in crate::features::settlement::TYPES {
        if *kind == "landmark" {
            let mark = style::landmark_mark(ty);
            assert!(
                seen.insert((format!("{:?}", mark.shape), mark.face)),
                "{ty} repeats a mark"
            );
        }
    }
    assert_eq!(seen.len(), 12);
}

#[test]
fn the_renders_stop_on_the_token_and_name_a_missing_layer() {
    let mut world = town();
    let features = features_of(&world);
    for name in ["base", "plan"] {
        let cancel = CancelToken::new();
        cancel.cancel();
        let input = RenderInput {
            world: &world,
            features: &features,
            options: None,
            cancel: &cancel,
            title: String::new(),
        };
        let draw = render(MapKind::Settlement, name).unwrap();
        assert!(
            matches!(draw(&input), Err(RenderError::Cancelled)),
            "{name}"
        );
    }
    world.remove("fields");
    for name in ["base", "plan"] {
        let missing = draw(name, &world, &features, "").err();
        assert!(
            matches!(missing, Some(RenderError::MissingLayer { layer: "fields" })),
            "{name}: {missing:?}"
        );
    }
}

#[test]
fn the_kind_table_lists_base_and_plan_as_standard_renders() {
    use crate::render::{Role, names};
    let standard: Vec<&str> = names(MapKind::Settlement, Role::Standard).collect();
    assert_eq!(standard, ["base", "plan"]);
    assert_eq!(names(MapKind::Settlement, Role::Extra).count(), 0);
    for name in ["base", "plan"] {
        let needs = crate::render::needs(MapKind::Settlement, name).unwrap();
        let layers: Vec<&str> = needs.iter().map(|s| s.name).collect();
        assert_eq!(
            layers,
            ["height", "water", "streets", "buildings", "fields"]
        );
    }
}

/// Slow: a town-1 child of `fixture-small` seed 1 run through `theos_maps::run` writes
/// `s1-base.png` and `s1-plan.png`: the base is 2·cols x 2·rows and the plan has the margins.
/// `THEOS_RENDER_OUT` names a folder to copy both PNGs into.
#[test]
fn slow_town_1_run_writes_base_and_plan() -> TestResult {
    use crate::runner::RunOptions;
    use crate::stages::settlement::buildings::tests::TOWN_RECIPE;
    let request = |recipe: &str, from: Option<PathBuf>, inputs| crate::RunRequest {
        recipe: recipe.to_owned(),
        seed: 1,
        inputs,
        from,
        notes: Vec::new(),
        options: RunOptions::default(),
    };
    let parent_dir = tempfile::tempdir()?;
    let parent = crate::run(
        &request("fixture-small", None, serde_json::Map::new()),
        &[],
        parent_dir.path(),
        &mut |_| {},
        &CancelToken::new(),
    )?;
    let recipes = tempfile::tempdir()?;
    let recipe = format!(
        "{TOWN_RECIPE}
[[stage]]
id = \"fields\"
"
    );
    std::fs::write(recipes.path().join("town-probe.toml"), recipe)?;
    let out = tempfile::tempdir()?;
    let mut inputs = serde_json::Map::new();
    inputs.insert("feature".to_owned(), "town-1".into());
    let manifest = crate::run(
        &request(
            "buildings-probe",
            Some(parent_dir.path().join(&parent.outputs["package"])),
            inputs,
        ),
        &[recipes.path().to_path_buf()],
        out.path(),
        &mut |_| {},
        &CancelToken::new(),
    )?;
    let read = |role: &str| std::fs::read(out.path().join(&manifest.outputs[role]));
    let (base, plan) = (decode(&read("base")?), decode(&read("plan")?));
    assert_eq!((base.width, base.height), (800, 800));
    assert_eq!(plan.width, 800);
    assert_eq!(plan.height, 800 + TRUTH_TOP_PX + TRUTH_BOTTOM_PX);
    if let Some(dir) = std::env::var_os("THEOS_RENDER_OUT") {
        std::fs::create_dir_all(&dir)?;
        for role in ["base", "plan"] {
            std::fs::write(
                PathBuf::from(&dir).join(format!("town-1-s1-{role}.png")),
                read(role)?,
            )?;
        }
    }
    Ok(())
}
