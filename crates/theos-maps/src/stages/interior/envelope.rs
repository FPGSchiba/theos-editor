//! The `envelope` stage (spec §5.5, §5.7): the buildable outline of an interior and the lattice
//! over it.
//!
//! The outline is the frame minus `margin_m` (`rect`), the largest centred circle minus the
//! margin (`circle`), or that circle with its rim eroded by noise (`ragged_circle`, 0.3.0's
//! `envelope` erosion; module `super::outline`). The outline noise is one call of P08's
//! `spectral_noise` on `sub_rng("outline")` (β 2.4, kmin 1). The lattice of `pitch_m` covers the
//! frame, its staggered wall offsets drawn from the stage's stream, and enables the cells whose
//! block lies inside the outline.
//!
//! On a map with levels (P30 spec §5.5) the stage still runs once: every level shares the one
//! lattice, and each gets its own envelope and its own enabled cells. A level with a table
//! `[stage.level.<L>]` takes the stage's outline with that table's keys over it, its ragged noise
//! from `sub_rng("outline/<L>")`; a level without one takes the lowest level's outline (spec
//! §5.5).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use theos_map_format::Level;

use crate::grid::Grid;
use crate::kernels::noise::spectral_noise;
use crate::kernels::num::to_usize;
use crate::rooms::lattice::{Lattice, LatticeError, Stagger};
use crate::stage::{
    Check, LayerSpec, MapKind, ParamError, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::interior::outline;
use crate::stages::interior::support::cells;
use crate::stages::interior::units;
use crate::world::{Layer, MapFrame, ValueType};

/// The spectral exponent of the outline noise (0.3.0's `envelope`).
const OUTLINE_BETA: f64 = 2.4;

/// The outline of the buildable area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outline {
    /// The frame minus the margin.
    Rect,
    /// The largest centred circle minus the margin.
    Circle,
    /// The circle with its rim eroded where the noise exceeds `ragged_t`.
    RaggedCircle,
}

fn rect() -> Outline {
    Outline::Rect
}

fn rows() -> Stagger {
    Stagger::Rows
}

fn half() -> f64 {
    0.5
}

/// The parameters of `envelope`; lengths in metres, whole raster cells.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct EnvelopeParams {
    /// The outline; `rect` when left out.
    #[serde(default = "rect")]
    pub shape: Outline,
    /// The margin kept free inside the frame, m.
    #[serde(default)]
    pub margin_m: f64,
    /// The size of a one-cell room plus its wall, m; at least 6 raster cells.
    pub pitch_m: f64,
    /// The largest offset of a staggered wall line, m; at most a quarter of the pitch.
    #[serde(default)]
    pub jitter_m: f64,
    /// Which wall lines move; `rows` when left out.
    #[serde(default = "rows")]
    pub stagger: Stagger,
    /// The noise threshold above which a `ragged_circle` loses a rim cell.
    #[serde(default = "half")]
    pub ragged_t: f64,
    /// The outlines of single levels (`[stage.level.<L>]`), by level id; a level without one
    /// takes the lowest level's outline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub level: BTreeMap<String, OutlineParams>,
}

/// The outline of one level; a key left out takes the stage's value.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct OutlineParams {
    /// The outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Outline>,
    /// The margin kept free inside the frame, m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_m: Option<f64>,
    /// The noise threshold of a `ragged_circle`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ragged_t: Option<f64>,
}

/// An outline with every key settled.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LevelOutline {
    shape: Outline,
    margin_m: f64,
    ragged_t: f64,
}

impl EnvelopeParams {
    /// The stage's own outline.
    fn base(&self) -> LevelOutline {
        LevelOutline {
            shape: self.shape,
            margin_m: self.margin_m,
            ragged_t: self.ragged_t,
        }
    }

    /// The outline of a level table: its keys over the stage's.
    fn of(&self, o: &OutlineParams) -> LevelOutline {
        LevelOutline {
            shape: o.shape.unwrap_or(self.shape),
            margin_m: o.margin_m.unwrap_or(self.margin_m),
            ragged_t: o.ragged_t.unwrap_or(self.ragged_t),
        }
    }
}

/// The lengths of the parameters in raster cells.
struct Cells {
    margin: u32,
    pitch: u32,
    jitter: u32,
}

/// The parameter a lattice error is about.
fn lattice_parameter(err: &LatticeError) -> &'static str {
    match err {
        LatticeError::JitterTooLarge { .. } => "jitter_m",
        LatticeError::PitchTooSmall(_) | LatticeError::TooSmall { .. } => "pitch_m",
    }
}

/// The stage `envelope`.
pub struct Envelope;

impl TypedStage for Envelope {
    type Params = EnvelopeParams;
    const ID: &'static str = "envelope";
    const SUMMARY: &'static str =
        "The buildable outline of an interior and the lattice of rooms over it.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];

    fn reads(&self, _: &EnvelopeParams) -> Vec<LayerSpec> {
        Vec::new()
    }

    fn writes(&self, _: &EnvelopeParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::mask("envelope").per_level(),
            LayerSpec::value("lattice", Lattice::NAME),
        ]
    }

    fn validate(&self, p: &mut EnvelopeParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        check.at_least("margin_m", p.margin_m, 0.0)?;
        check.positive("pitch_m", p.pitch_m)?;
        check.at_least("jitter_m", p.jitter_m, 0.0)?;
        check.finite("ragged_t", p.ragged_t)?;
        for (id, o) in &p.level {
            if let Some(m) = o.margin_m {
                check.at_least(&format!("level.{id}.margin_m"), m, 0.0)?;
            }
            if let Some(t) = o.ragged_t {
                check.finite(&format!("level.{id}.ragged_t"), t)?;
            }
        }
        Ok(())
    }

    /// Every `[stage.level.<L>]` names a level of the map, which has levels.
    fn check_levels(&self, p: &EnvelopeParams, levels: &[Level]) -> Result<(), ParamError> {
        match p
            .level
            .keys()
            .find(|id| !levels.iter().any(|l| &l.id == *id))
        {
            Some(id) if levels.is_empty() => Err(Check::of(Self::ID).refuse(
                &format!("level.{id}"),
                "the map has no levels to choose from",
            )),
            Some(id) => {
                Err(Check::of(Self::ID)
                    .refuse(&format!("level.{id}"), format!("unknown level `{id}`")))
            }
            None => Ok(()),
        }
    }

    fn check_frame(&self, p: &EnvelopeParams, frame: &MapFrame) -> Result<(), ParamError> {
        let c = Cells {
            margin: units::cells(Self::ID, "margin_m", p.margin_m, frame)?,
            pitch: units::cells(Self::ID, "pitch_m", p.pitch_m, frame)?,
            jitter: units::cells(Self::ID, "jitter_m", p.jitter_m, frame)?,
        };
        Lattice::size(frame.rows, frame.cols, c.pitch, c.jitter)
            .map_err(|e| ParamError::at(Self::ID, lattice_parameter(&e), e.to_string()))?;
        check_margin("margin_m", c.margin, frame)?;
        for (id, o) in &p.level {
            if let Some(m) = o.margin_m {
                let name = format!("level.{id}.margin_m");
                check_margin(&name, units::cells(Self::ID, &name, m, frame)?, frame)?;
            }
        }
        Ok(())
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        p: &EnvelopeParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let pitch = cells(ctx, "pitch_m", p.pitch_m)?;
        let jitter = cells(ctx, "jitter_m", p.jitter_m)?;
        let lowest = ctx.levels().first().map(|l| l.id.clone());
        // The lowest level's outline, which every level without a table of its own takes.
        let base = match lowest.as_ref().and_then(|id| Some((id, p.level.get(id)?))) {
            Some((id, o)) => outline_of(ctx, p.of(o), &format!("outline/{id}"))?,
            None => outline_of(ctx, p.base(), "outline")?,
        };
        let mut lattice = Lattice::new(frame.rows, frame.cols, pitch, jitter, p.stagger, ctx.rng())
            .map_err(|e| ctx.fail(e.to_string()))?;
        let levels: Vec<String> = ctx.levels().iter().map(|l| l.id.clone()).collect();
        if let Some(id) = p.level.keys().find(|id| !levels.contains(id)) {
            // The plan refuses this (`check_levels`); kept as a safety net.
            return Err(ctx.fail(format!("`[stage.level.{id}]` names no level of the map")));
        }
        if levels.is_empty() {
            lattice.enable_inside(0, &base);
            ctx.write("envelope", Layer::Mask(base))?;
        } else {
            for (i, id) in levels.iter().enumerate() {
                let envelope = match p.level.get(id) {
                    Some(o) if i > 0 => outline_of(ctx, p.of(o), &format!("outline/{id}"))?,
                    _ => base.clone(),
                };
                lattice.enable_inside(u8::try_from(i).unwrap_or(u8::MAX), &envelope);
                ctx.write_at(Some(id), "envelope", Layer::Mask(envelope))?;
            }
        }
        ctx.write("lattice", Layer::Value(Box::new(lattice)))?;
        Ok(StageReport::default())
    }
}

/// Refuses a margin of `margin` cells that leaves no buildable cell inside the frame.
fn check_margin(parameter: &str, margin: u32, frame: &MapFrame) -> Result<(), ParamError> {
    if 2 * to_usize(margin) >= frame.rows.min(frame.cols) {
        return Err(
            Check::of(Envelope::ID).refuse(parameter, "leaves no buildable cell inside the frame")
        );
    }
    Ok(())
}

/// The outline `o` on the frame; a `ragged_circle` draws its noise from `sub_rng(purpose)`.
///
/// # Errors
/// [`StageError::Failed`] when the margin is not a whole number of cells.
fn outline_of(
    ctx: &StageContext<'_>,
    o: LevelOutline,
    purpose: &str,
) -> Result<Grid<bool>, StageError> {
    let frame = *ctx.frame();
    let margin = to_usize(cells(ctx, "margin_m", o.margin_m)?);
    let (rows, cols) = (frame.rows, frame.cols);
    Ok(match o.shape {
        Outline::Rect => outline::rect(rows, cols, margin),
        Outline::Circle => outline::circle(rows, cols, margin),
        Outline::RaggedCircle => {
            let mut stream = ctx.sub_rng(purpose);
            let noise = spectral_noise(rows, cols, &mut stream, OUTLINE_BETA, 1.0, None);
            outline::ragged_circle(rows, cols, margin, &noise, o.ragged_t)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Stage;

    fn frame(n: usize, cell_m: f64) -> MapFrame {
        MapFrame {
            rows: n,
            cols: n,
            cell_m,
        }
    }

    fn refusal(text: &str, f: &MapFrame) -> Option<String> {
        let stage: &dyn Stage = &Envelope;
        match stage.params(&toml::from_str(text).unwrap()) {
            Err(e) => e.parameter,
            Ok(p) => stage
                .check_frame(p.as_ref(), f)
                .err()
                .and_then(|e| e.parameter),
        }
    }

    #[test]
    fn the_frame_check_refuses_what_the_lattice_cannot_build() {
        let f = frame(40, 1.0);
        assert_eq!(refusal("pitch_m = 8.0", &f), None);
        assert_eq!(
            refusal("pitch_m = 8.0\njitter_m = 2.0\nmargin_m = 3.0", &f),
            None
        );
        for (text, parameter) in [
            ("pitch_m = 15.5", "pitch_m"),
            ("pitch_m = 5.0", "pitch_m"),
            ("pitch_m = 41.0", "pitch_m"),
            ("pitch_m = 8.0\njitter_m = 3.0", "jitter_m"),
            ("pitch_m = 8.0\njitter_m = 0.5", "jitter_m"),
            ("pitch_m = 8.0\nmargin_m = 20.0", "margin_m"),
            ("pitch_m = 8.0\nmargin_m = 1.5", "margin_m"),
            ("pitch_m = 8.0\nmargin_m = -1.0", "margin_m"),
        ] {
            assert_eq!(refusal(text, &f).as_deref(), Some(parameter), "{text}");
        }
        // At 0.5 m cells, 8 m is 16 cells and 15.5 m is 31.
        assert_eq!(refusal("pitch_m = 15.5", &frame(80, 0.5)), None);
        // A level's outline keeps the same rules, named under its table.
        for (text, parameter) in [
            (
                "pitch_m = 8.0\n[level.upper]\nmargin_m = 1.5",
                "level.upper.margin_m",
            ),
            (
                "pitch_m = 8.0\n[level.upper]\nmargin_m = 20.0",
                "level.upper.margin_m",
            ),
            (
                "pitch_m = 8.0\n[level.upper]\nmargin_m = -1.0",
                "level.upper.margin_m",
            ),
        ] {
            assert_eq!(refusal(text, &f).as_deref(), Some(parameter), "{text}");
        }
    }

    /// The fixture interior on two levels with `table` (TOML) after the `envelope` stage's keys.
    fn levels_recipe(table: &str) -> String {
        use crate::stages::interior::support::two_level_fixture;
        two_level_fixture("").replace("pitch_m  = 8.0\n", &format!("pitch_m  = 8.0\n{table}"))
    }

    fn plan_refusal(text: &str) -> (Option<String>, Option<String>) {
        use crate::recipe::RecipeError;
        use crate::stages::interior::support::plan_recipe;
        match plan_recipe(text) {
            Ok(_) => panic!("the plan is made"),
            Err(crate::RunError::Recipe(RecipeError::Invalid {
                stage, parameter, ..
            })) => (stage, parameter),
            Err(other) => panic!("{other}"),
        }
    }

    // AC: CE-79.1
    #[test]
    fn a_level_table_is_refused_when_the_recipe_is_planned() {
        use crate::stages::interior::support::plan_recipe;
        let ok = levels_recipe("[stage.level.upper]\nmargin_m = 8.0\n");
        assert!(plan_recipe(&ok).is_ok(), "a known level plans");
        let unknown = levels_recipe("[stage.level.attic]\nmargin_m = 8.0\n");
        let at = |p: &str| (Some("envelope".to_owned()), Some(p.to_owned()));
        assert_eq!(plan_refusal(&unknown), at("level.attic"));
        let flat = include_str!("../../../tests/fixtures/recipes/fixture-interior.toml").replace(
            "pitch_m  = 8.0\n",
            "pitch_m  = 8.0\n[stage.level.ground]\nmargin_m = 8.0\n",
        );
        assert_eq!(plan_refusal(&flat), at("level.ground"));
    }

    // AC: CE-79.1
    #[test]
    fn an_unknown_key_in_a_level_table_is_refused_when_planned() {
        let text = levels_recipe("[stage.level.upper]\noutline = \"circle\"\n");
        let at = (
            Some("envelope".to_owned()),
            Some("level.upper.outline".to_owned()),
        );
        assert_eq!(plan_refusal(&text), at);
    }

    // AC: CE-79.1
    #[test]
    fn a_level_without_a_table_takes_the_lowest_levels_outline() {
        use crate::stages::interior::support::execute_recipe;
        let text = levels_recipe("[stage.level.ground]\nmargin_m = 8.0\n");
        let done = execute_recipe(&text, &crate::stage::Registry::builtin(), 1).unwrap();
        let w = &done.world;
        let ground = w.at(Some("ground")).mask("envelope").unwrap();
        let upper = w.at(Some("upper")).mask("envelope").unwrap();
        assert!(
            !ground.get(0, 0) && ground.get(20, 20),
            "the lowest keeps 8 m free"
        );
        assert_eq!(
            upper, ground,
            "the upper level takes the lowest level's outline"
        );
    }

    // AC: CE-79.1
    #[test]
    fn every_level_has_its_envelope_and_its_lattice_cells() {
        use crate::rooms::Cell;
        use crate::stages::interior::support::execute_recipe;
        let text = levels_recipe("[stage.level.upper]\nmargin_m = 8.0\n");
        let done = execute_recipe(&text, &crate::stage::Registry::builtin(), 1).unwrap();
        let w = &done.world;
        let ground = w.at(Some("ground")).mask("envelope").unwrap();
        let upper = w.at(Some("upper")).mask("envelope").unwrap();
        assert!(
            ground.as_slice().iter().all(|&b| b),
            "the lowest outline is the frame"
        );
        assert!(
            !upper.get(0, 0) && upper.get(20, 20),
            "the upper outline keeps 8 m free"
        );
        let lattice = w.value::<Lattice>(Lattice::NAME).unwrap();
        assert_eq!(lattice.level_count(), 2);
        let cell = |level, row, col| Cell { level, row, col };
        assert!(lattice.is_enabled(cell(0, 0, 0)) && lattice.is_enabled(cell(1, 2, 2)));
        assert!(
            !lattice.is_enabled(cell(1, 0, 0)),
            "the upper rim lies outside"
        );
        assert!(
            w.mask("envelope").is_none(),
            "no envelope for the whole map"
        );
    }
}
