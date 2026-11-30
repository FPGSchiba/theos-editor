//! The `space` stage (spec §5.5, §5.7): rooms, walls and doors on the raster.
//!
//! A thin wrapper over [`build_level`]. The ragged noise is one call of P08's `spectral_noise`
//! over the whole frame on `sub_rng("ragged")` (β 2.2, kmin 1); the door positions come from
//! `map_sub_rng("doors")` and the ties of link patch `a`–`b` from `map_sub_rng("links/<a>-<b>")`,
//! streams that every level's run shares (on a map without levels they are the stage's
//! `sub_rng` streams). Lengths are metres, whole raster cells.
//!
//! On a map with levels (P30 spec §5.5, §5.9) the stage runs once per level: the rooms, walls and
//! doors of that level, the link patches touching it in `links` (an optional write, written only
//! on a map with levels), and the metrics `rooms` and `footprint_used_pct` of the level. A map
//! without levels writes no `links` and reports no metrics, so its summary and package keep their
//! bytes.

use serde::{Deserialize, Serialize};

use crate::grid::Grid;
use crate::kernels::noise::spectral_noise;
use crate::kernels::num::to_f64;
use crate::rooms::RoomGraph;
use crate::rooms::lattice::Lattice;
use crate::stage::{
    Check, LayerSpec, LevelRuns, MapKind, ParamError, StageContext, StageError, StageReport,
    TypedStage,
};
use crate::stages::interior::links::LinkSizes;
use crate::stages::interior::space_core::{
    MAX_DOOR, OnLevel, SpaceParams as CoreParams, build_level, out_of_range,
};
use crate::stages::interior::support::{LINKS, ROOM_GRAPH, SPACE_LAYERS, cells};
use crate::stages::interior::units;
use crate::world::{Layer, MapFrame, ValueType};

/// The spectral exponent of the ragged noise (0.3.0's).
const RAGGED_BETA: f64 = 2.2;

fn one() -> f64 {
    1.0
}

fn two() -> f64 {
    2.0
}

fn half() -> f64 {
    0.5
}

/// The parameters of `space`; lengths in metres, whole raster cells.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SpaceParams {
    /// The wall thickness, m; at least one cell.
    #[serde(default = "one")]
    pub wall_m: f64,
    /// The door width, m; one or two cells.
    #[serde(default = "one")]
    pub door_m: f64,
    /// The strip width of a `passage` room, m; at least one cell.
    #[serde(default = "two")]
    pub passage_m: f64,
    /// The noise threshold above which a `ragged` room loses an outer cell.
    #[serde(default = "half")]
    pub ragged_t: f64,
    /// The width of a stair patch, m (its length is twice that); at least one cell.
    #[serde(default = "one")]
    pub stair_m: f64,
    /// The side of a lift patch, m; at least one cell.
    #[serde(default = "two")]
    pub lift_m: f64,
    /// The side of a drop's shaft, m; at least one cell.
    #[serde(default = "two")]
    pub shaft_m: f64,
}

/// The metric names, reported per level on a map with levels.
const METRICS: [&str; 2] = ["rooms", "footprint_used_pct"];

/// The stage `space`.
pub struct Space;

impl Space {
    /// The core's parameters in cells, with `cells` converting a parameter's metres.
    fn core<E>(
        p: &SpaceParams,
        cells: impl Fn(&str, f64) -> Result<u32, E>,
    ) -> Result<CoreParams, E> {
        Ok(CoreParams {
            wall: cells("wall_m", p.wall_m)?,
            door: cells("door_m", p.door_m)?,
            passage: cells("passage_m", p.passage_m)?,
            ragged_t: p.ragged_t,
        })
    }

    /// The patch sizes in cells, with `cells` converting a parameter's metres.
    pub(crate) fn sizes<E>(
        p: &SpaceParams,
        cells: impl Fn(&str, f64) -> Result<u32, E>,
    ) -> Result<LinkSizes, E> {
        Ok(LinkSizes {
            stair: cells("stair_m", p.stair_m)?,
            lift: cells("lift_m", p.lift_m)?,
            shaft: cells("shaft_m", p.shaft_m)?,
        })
    }
}

impl TypedStage for Space {
    type Params = SpaceParams;
    const ID: &'static str = "space";
    const SUMMARY: &'static str =
        "Rooms, walls and doors of an interior on the raster, from its room graph.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];
    const LEVELS: LevelRuns = LevelRuns::EachLevel;

    fn reads(&self, _: &SpaceParams) -> Vec<LayerSpec> {
        vec![
            ROOM_GRAPH,
            LayerSpec::value("lattice", Lattice::NAME),
            LayerSpec::mask("envelope").per_level(),
        ]
    }

    fn writes(&self, _: &SpaceParams) -> Vec<LayerSpec> {
        let mut writes = SPACE_LAYERS.to_vec();
        writes.push(LINKS);
        writes
    }

    fn metric_names(&self, _: &SpaceParams) -> Vec<&'static str> {
        METRICS.to_vec()
    }

    fn validate(&self, p: &mut SpaceParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        check.positive("wall_m", p.wall_m)?;
        check.positive("door_m", p.door_m)?;
        check.positive("passage_m", p.passage_m)?;
        check.finite("ragged_t", p.ragged_t)?;
        check.positive("stair_m", p.stair_m)?;
        check.positive("lift_m", p.lift_m)?;
        check.positive("shaft_m", p.shaft_m)
    }

    fn check_frame(&self, p: &SpaceParams, frame: &MapFrame) -> Result<(), ParamError> {
        let c = Self::core(p, |name, m| units::cells(Self::ID, name, m, frame))?;
        match out_of_range(&c) {
            Some(("door", _)) => Err(Check::of(Self::ID).refuse(
                "door_m",
                format!("must be from 1 to {MAX_DOOR} raster cells"),
            )),
            Some((name, _)) => Err(Check::of(Self::ID)
                .refuse(&format!("{name}_m"), "must be at least one raster cell")),
            None => {
                let sizes = Self::sizes(p, |name, m| units::cells(Self::ID, name, m, frame))?;
                for (name, n) in [
                    ("stair_m", sizes.stair),
                    ("lift_m", sizes.lift),
                    ("shaft_m", sizes.shaft),
                ] {
                    if n == 0 {
                        return Err(
                            Check::of(Self::ID).refuse(name, "must be at least one raster cell")
                        );
                    }
                }
                Ok(())
            }
        }
    }

    fn run(&self, ctx: &mut StageContext<'_>, p: &SpaceParams) -> Result<StageReport, StageError> {
        let core = Self::core(p, |name, m| cells(ctx, name, m))?;
        let sizes = Self::sizes(p, |name, m| cells(ctx, name, m))?;
        let frame = *ctx.frame();
        let level = level_index(ctx)?;
        let mut ragged = ctx.sub_rng("ragged");
        let noise = spectral_noise(frame.rows, frame.cols, &mut ragged, RAGGED_BETA, 1.0, None);
        let mut doors = ctx.map_sub_rng("doors");
        let (out, used_pct) = {
            let shared = |purpose: &str| ctx.map_sub_rng(purpose);
            let on = OnLevel {
                level,
                sizes,
                links_rng: &shared,
            };
            let graph = ctx.value::<RoomGraph>("room_graph")?;
            let lattice = ctx.value::<Lattice>("lattice")?;
            let envelope = ctx.mask("envelope")?;
            let out = build_level(graph, lattice, envelope, &core, &on, &noise, &mut doors)
                .map_err(|e| ctx.fail(e.to_string()))?;
            let used = percent(&out.walkable, envelope);
            (out, used)
        };
        let rooms = rooms_built(&out.rooms);
        let with_levels = !ctx.levels().is_empty();
        ctx.write("rooms", Layer::U32(out.rooms))?;
        ctx.write("walkable", Layer::Mask(out.walkable))?;
        ctx.write("walls", Layer::Mask(out.walls))?;
        ctx.write("corridors", Layer::Mask(out.corridors))?;
        ctx.write("doors", Layer::Value(Box::new(out.doors)))?;
        let mut report = StageReport::default();
        if with_levels {
            ctx.write(LINKS.name, Layer::U8(out.links))?;
            report.put("rooms", to_f64(rooms));
            report.put("footprint_used_pct", used_pct);
        }
        Ok(report)
    }
}

/// The index of the run's level among the map's levels; 0 on a map without levels.
///
/// # Errors
/// [`StageError::Failed`] for a run bound to a level the map does not list.
fn level_index(ctx: &StageContext<'_>) -> Result<u8, StageError> {
    let Some(id) = ctx.level() else {
        return Ok(0);
    };
    ctx.levels()
        .iter()
        .position(|l| l.id == id)
        .and_then(|i| u8::try_from(i).ok())
        .ok_or_else(|| ctx.fail(format!("level `{id}` is not a level of the map")))
}

/// The walkable cells as a share of the envelope's, in percent (0 for an empty envelope), as
/// `playability` reports it for the whole map.
fn percent(walkable: &Grid<bool>, envelope: &Grid<bool>) -> f64 {
    let count = |g: &Grid<bool>| g.as_slice().iter().filter(|&&b| b).count();
    let (used, all) = (count(walkable), count(envelope));
    if all == 0 {
        0.0
    } else {
        to_f64(used) * 100.0 / to_f64(all)
    }
}

/// The number of rooms with a cell in the `rooms` raster.
fn rooms_built(rooms: &Grid<u32>) -> usize {
    rooms
        .as_slice()
        .iter()
        .filter(|&&v| v > 0)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Grid;
    use crate::stage::Stage;

    fn refusal(text: &str, cell_m: f64) -> Option<String> {
        let frame = MapFrame {
            rows: 40,
            cols: 40,
            cell_m,
        };
        let stage: &dyn Stage = &Space;
        match stage.params(&toml::from_str(text).unwrap()) {
            Err(e) => e.parameter,
            Ok(p) => stage
                .check_frame(p.as_ref(), &frame)
                .err()
                .and_then(|e| e.parameter),
        }
    }

    #[test]
    fn lengths_must_be_whole_cells_in_range() {
        assert_eq!(refusal("", 1.0), None);
        assert_eq!(
            refusal("door_m = 1.0\nwall_m = 0.5\npassage_m = 0.5", 0.5),
            None
        );
        for (text, cell_m, parameter) in [
            ("wall_m = 1.5", 1.0, "wall_m"),
            ("wall_m = 0.0", 1.0, "wall_m"),
            ("door_m = 3.0", 1.0, "door_m"),
            ("door_m = 1.0\nwall_m = 2.0", 2.0, "door_m"),
            ("passage_m = 2.5", 1.0, "passage_m"),
        ] {
            assert_eq!(
                refusal(text, cell_m).as_deref(),
                Some(parameter),
                "{text} at {cell_m}"
            );
        }
    }

    /// The package of a finished run of `text`, with no features and an empty summary.
    fn package(text: &str) -> (crate::runner::Execution, theos_map_format::Package) {
        use crate::recipe::{RecipeOrigin, parse};
        use crate::stages::interior::support::{execute_recipe, plan_recipe};
        let loaded = parse(text, RecipeOrigin::Builtin).unwrap();
        let planned = plan_recipe(text).unwrap();
        let done = execute_recipe(text, &crate::stage::Registry::builtin(), 1).unwrap();
        let package = crate::package::build(
            &done.world,
            &planned,
            crate::package::RunRecord {
                raw_recipe: &loaded.raw,
                seed: 1,
                inputs: &serde_json::Map::new(),
                results: serde_json::Map::new(),
                summary: serde_json::json!({}),
                features: geojson::FeatureCollection {
                    bbox: None,
                    features: Vec::new(),
                    foreign_members: None,
                },
            },
        )
        .unwrap();
        (done, package)
    }

    /// The layer names of the golden stage `space#0`.
    fn space_golden(done: &crate::runner::Execution) -> Vec<String> {
        done.golden
            .stages
            .iter()
            .find(|s| s.key == "space#0")
            .unwrap()
            .layers
            .keys()
            .cloned()
            .collect()
    }

    // AC: CE-79.1
    #[test]
    fn one_level_interior_writes_no_links_layer() {
        let text = include_str!("../../../tests/fixtures/recipes/fixture-interior.toml");
        let (done, package) = package(text);
        assert!(package.manifest.layers.iter().all(|l| l.name != "links"));
        assert!(package.layers.keys().all(|k| k.name != "links"));
        assert_eq!(
            space_golden(&done),
            ["corridors", "doors", "rooms", "walkable", "walls"]
        );
        let space = done
            .stage_metrics
            .iter()
            .find(|(l, _)| l == "space")
            .unwrap();
        assert!(
            space.1.0.is_empty(),
            "no metrics: the summary keeps its bytes"
        );
    }

    // AC: CE-79.1
    #[test]
    fn space_metrics_per_level() {
        use crate::stages::interior::support::{plan_recipe, two_level_fixture};
        let text = two_level_fixture("");
        let (done, package) = package(&text);
        let planned = plan_recipe(&text).unwrap();
        let summary = crate::summary::summary(
            planned.kind,
            &planned.stages,
            serde_json::json!({}),
            &std::collections::BTreeMap::new(),
            true,
            &done.stage_metrics,
            &[],
        )
        .unwrap();
        for level in ["ground", "upper"] {
            let rooms = &summary["stages"]["space"][level]["rooms"];
            assert!(
                rooms.as_f64().is_some_and(|n| n >= 1.0),
                "{level}: {summary}"
            );
            let used = &summary["stages"]["space"][level]["footprint_used_pct"];
            assert!(
                used.as_f64().is_some_and(|p| p > 0.0 && p <= 100.0),
                "{level}"
            );
            let key = theos_map_format::LayerKey {
                level: Some(level.to_owned()),
                name: "links".to_owned(),
            };
            assert!(
                package.layers.contains_key(&key),
                "{level}: links is packaged"
            );
        }
        let golden = space_golden(&done);
        assert!(golden.contains(&"ground/links".to_owned()), "{golden:?}");
        assert!(golden.contains(&"upper/links".to_owned()), "{golden:?}");
        // The stair up from the ground floor has its patch on both levels at the same cells.
        let links = |level| done.world.at(Some(level)).u8("links").unwrap().clone();
        let (ground, upper) = (links("ground"), links("upper"));
        let stair = |g: &Grid<u8>| -> Vec<usize> {
            (0..g.len()).filter(|&i| g.as_slice()[i] == 1).collect()
        };
        assert_ne!(stair(&ground), Vec::<usize>::new());
        assert_eq!(stair(&ground), stair(&upper));
    }
}
