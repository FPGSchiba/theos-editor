//! Test stages and recipes for the recipe tests: `a` writes `x`, `b` reads `x` and writes `y`,
//! `c` reads the optional `z`, `o` writes `x` only optionally, `ord` insists on `x` in
//! `check_order`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::{LoadedRecipe, RecipeOrigin, parse};
use crate::stage::{
    LayerSpec, LevelRuns, MapKind, ParamError, Registry, StageContext, StageError, StageReport,
    TypedStage,
};

/// Parameters of a stage that takes none.
#[derive(Debug, Default, Deserialize, Serialize)]
pub(crate) struct Knob {}

macro_rules! test_stage {
    ($name:ident, $id:literal, reads: $reads:expr, writes: $writes:expr) => {
        pub(crate) struct $name;
        impl TypedStage for $name {
            type Params = Knob;
            const ID: &'static str = $id;
            const SUMMARY: &'static str = "A test stage.";
            const KINDS: &'static [MapKind] = &[MapKind::Terrain];
            fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
                $reads
            }
            fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
                $writes
            }
            fn run(&self, _: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
                Ok(StageReport::default())
            }
        }
    };
}

test_stage!(A, "a", reads: vec![], writes: vec![LayerSpec::f64("x")]);
test_stage!(B, "b", reads: vec![LayerSpec::f64("x")], writes: vec![LayerSpec::f64("y")]);
test_stage!(C, "c", reads: vec![LayerSpec::f64("z").optional()], writes: vec![]);
test_stage!(U, "u", reads: vec![], writes: vec![LayerSpec::u8("x")]);
test_stage!(Travel, "travel", reads: vec![], writes: vec![]);
test_stage!(O, "o", reads: vec![], writes: vec![LayerSpec::f64("x").optional()]);

/// An interior test stage with its own level behaviour.
macro_rules! interior_stage {
    ($name:ident, $id:literal, $levels:expr, reads: $reads:expr, writes: $writes:expr) => {
        pub(crate) struct $name;
        impl TypedStage for $name {
            type Params = Knob;
            const ID: &'static str = $id;
            const SUMMARY: &'static str = "A test stage of an interior.";
            const KINDS: &'static [MapKind] = &[MapKind::Interior];
            const LEVELS: LevelRuns = $levels;
            fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
                $reads
            }
            fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
                $writes
            }
            fn metric_names(&self, _: &Knob) -> Vec<&'static str> {
                vec!["rooms"]
            }
            fn run(&self, _: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
                Ok(StageReport::default())
            }
        }
    };
}

// Writes `walkable` per level, once.
interior_stage!(LevelWriter, "lw", LevelRuns::Once, reads: vec![],
    writes: vec![LayerSpec::mask("walkable").per_level()]);
// Reads `walkable` as a map layer.
interior_stage!(MapReader, "mr", LevelRuns::Once,
    reads: vec![LayerSpec::mask("walkable")], writes: vec![]);
// Reads `walkable` per level.
interior_stage!(LevelReader, "lr", LevelRuns::Once,
    reads: vec![LayerSpec::mask("walkable").per_level()], writes: vec![]);
// Runs per level and writes a map layer: refused by the plan.
interior_stage!(EachMapWriter, "emw", LevelRuns::EachLevel, reads: vec![],
    writes: vec![LayerSpec::f64("m")]);
// Runs per level and writes `walkable` per level.
interior_stage!(Each, "each", LevelRuns::EachLevel, reads: vec![],
    writes: vec![LayerSpec::mask("walkable").per_level()]);

/// Reports one metric, `hits`.
pub(crate) struct M;

impl TypedStage for M {
    type Params = Knob;
    const ID: &'static str = "m";
    const SUMMARY: &'static str = "Reports a metric.";
    const KINDS: &'static [MapKind] = &[MapKind::Terrain];
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn metric_names(&self, _: &Knob) -> Vec<&'static str> {
        vec!["hits"]
    }
    fn run(&self, _: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        Ok(StageReport::default())
    }
}

/// Parameters of [`I`].
#[derive(Debug, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Range {
    lo: f64,
    hi: f64,
}

impl Default for Range {
    fn default() -> Self {
        Self { lo: 1.0, hi: 3.0 }
    }
}

/// Implies `stages.m.hits = [lo, hi]`.
pub(crate) struct I;

impl TypedStage for I {
    type Params = Range;
    const ID: &'static str = "i";
    const SUMMARY: &'static str = "Implies a constraint.";
    const KINDS: &'static [MapKind] = &[MapKind::Terrain];
    fn reads(&self, _: &Range) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Range) -> Vec<LayerSpec> {
        vec![]
    }
    fn implied_constraints(&self, params: &Range) -> Vec<(String, [f64; 2])> {
        vec![("stages.m.hits".to_owned(), [params.lo, params.hi])]
    }
    fn run(&self, _: &mut StageContext<'_>, _: &Range) -> Result<StageReport, StageError> {
        Ok(StageReport::default())
    }
}

pub(crate) struct Ord;

impl TypedStage for Ord {
    type Params = Knob;
    const ID: &'static str = "ord";
    const SUMMARY: &'static str = "Needs x before it.";
    const KINDS: &'static [MapKind] = &[MapKind::Terrain];
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn check_order(&self, _: &Knob, available: &BTreeSet<&str>) -> Result<(), ParamError> {
        if available.contains("x") {
            Ok(())
        } else {
            Err(ParamError {
                stage: "ord".to_owned(),
                parameter: Some("process[0]".to_owned()),
                message: "step needs `x`".to_owned(),
            })
        }
    }
    fn run(&self, _: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        Ok(StageReport::default())
    }
}

/// A registry of the test stages.
pub(crate) fn registry() -> Registry {
    let mut registry = Registry::empty();
    registry.add(Box::new(A));
    registry.add(Box::new(B));
    registry.add(Box::new(C));
    registry.add(Box::new(O));
    registry.add(Box::new(Ord));
    registry.add(Box::new(U));
    registry.add(Box::new(Travel));
    registry.add(Box::new(M));
    registry.add(Box::new(LevelWriter));
    registry.add(Box::new(MapReader));
    registry.add(Box::new(LevelReader));
    registry.add(Box::new(EachMapWriter));
    registry.add(Box::new(Each));
    registry.add(Box::new(I));
    registry
}

/// Recipe text of a 4 x 8 grid of 125 m cells (1 x 0.5 km) with `extra` lines before any table
/// and the stage ids as `[[stage]]` tables.
pub(crate) fn text(extra: &str, stages: &[&str]) -> String {
    let mut text = format!(
        "id = \"t\"\ntitle = \"T\"\nkind = \"terrain\"\ngrid = [4, 8]\nsize_km = [1.0, 0.5]\n{extra}\n"
    );
    for stage in stages {
        let _ = write!(text, "[[stage]]\nid = \"{stage}\"\n");
    }
    text
}

/// Parses [`text`].
pub(crate) fn recipe(extra: &str, stages: &[&str]) -> LoadedRecipe {
    parse(&text(extra, stages), RecipeOrigin::Builtin).unwrap()
}

/// Recipe text of an interior of 4 x 8 cells of 1/16 m, with `extra` lines before any table and
/// the stage ids as `[[stage]]` tables.
pub(crate) fn interior_text(extra: &str, stages: &[&str]) -> String {
    let mut text = format!(
        "id = \"t\"
title = \"T\"
kind = \"interior\"
grid = [4, 8]
size_km = [0.0005, 0.00025]
{extra}
"
    );
    for stage in stages {
        let _ = write!(
            text,
            "[[stage]]
id = \"{stage}\"
"
        );
    }
    text
}

/// The `[[levels]]` tables of `(id, elevation_m)` pairs.
pub(crate) fn levels_text(levels: &[(&str, &str)]) -> String {
    levels.iter().fold(String::new(), |mut text, (id, m)| {
        let _ = write!(
            text,
            "[[levels]]
id = \"{id}\"
elevation_m = {m}
"
        );
        text
    })
}
