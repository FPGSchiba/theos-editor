//! `local_terrain` (spec P29 §5.5, child runs): the terrain of a settlement's window, made from
//! the parent map: its height with fine relief, its rivers at their own width, its lakes, the
//! roads that enter the window and the site.
//!
//! - **`height`**: `parent.height` plus `relief`: spectral noise of `beta` and a deviation of
//!   `relief_m`, with no wave shorter than `relief_length_m`.
//! - **`water`**: the parent's `river` lines clipped to the window and drawn at their width per
//!   vertex (`rivers`); a river where the discharge at the vertex exceeds `big_river_q`, a
//!   stream below. Lakes are the parent's class 3, outlined, smoothed over `lake_smooth_m`
//!   and filled (`lakes`); they do not depend on the seed.
//! - **`entries`**: one for every crossing of the window's edge by a parent `road` (`entries`).
//!   A parent that has no road at all fails the stage; a parent whose roads all lie elsewhere,
//!   or inside the window, gives no entries and leaves the decision to the stages that need
//!   them.
//! - **`site`**: the parent feature in the child frame (`site`).
//! - **`rivers`**: the clipped river lines, which later stages read (L15).

mod entries;
mod lakes;
pub(in crate::stages::settlement) use lakes::LAKE;
mod rivers;
mod site;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::child::{ClassFrameValue, ParentFeatureValue, ParentFeatures};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::LatticeError;
use crate::stage::{
    Check, LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::values::{Entries, Rivers, Site};
use crate::stages::settlement::{relief, river_draw};
use crate::world::{Layer, ValueType};

/// The parameters of `local_terrain`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct LocalTerrainParams {
    /// The deviation of the fine relief added to the parent's height, m (0.3.0's 1.2).
    pub relief_m: f64,
    /// The shortest wavelength of the relief, m: its correlation length.
    pub relief_length_m: f64,
    /// The spectral exponent of the relief.
    pub beta: f64,
    /// The length the lake shores are smoothed over, m.
    pub lake_smooth_m: f64,
    /// The discharge above which a river vertex is a river and not a stream, m³/s; the
    /// parent's `big_river_q` is not carried with it (P4).
    pub big_river_q: f64,
}

impl Default for LocalTerrainParams {
    fn default() -> Self {
        Self {
            relief_m: 1.2,
            relief_length_m: 24.0,
            beta: 2.5,
            lake_smooth_m: 8.0,
            big_river_q: 2.0,
        }
    }
}

/// Why `local_terrain` refused its input; the stage fails with the message.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LocalTerrainError {
    /// The parent has no road, so no road can enter the window.
    #[error("no road enters the window of {0}")]
    NoRoad(String),
    /// A river lacks a per-vertex number or has the wrong count of them (L15).
    #[error(
        "river {id}: {property} {} for its {vertices} vertices",
        match .got { Some(n) => format!("has {n} values"), None => "is missing or not a list of numbers".to_owned() }
    )]
    RiverValues {
        /// The river feature.
        id: String,
        /// The property.
        property: &'static str,
        /// How many numbers it holds, `None` when it is not a list of numbers.
        got: Option<usize>,
        /// The vertices of the line.
        vertices: usize,
    },
    /// The parent feature cannot be the site.
    #[error("the feature {id} {what}")]
    Site {
        /// The feature.
        id: String,
        /// What is wrong with it.
        what: String,
    },
    /// A coordinate beyond the lattice.
    #[error(transparent)]
    Lattice(#[from] LatticeError),
}

/// The stage `local_terrain`.
pub struct LocalTerrain;

impl TypedStage for LocalTerrain {
    type Params = LocalTerrainParams;
    const ID: &'static str = "local_terrain";
    const SUMMARY: &'static str =
        "The terrain of a settlement's window from its parent map: height, water, entries, site.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Child;

    fn reads(&self, _: &LocalTerrainParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("parent.height"),
            LayerSpec::f64("parent.water"),
            LayerSpec::value("parent.features", ParentFeatures::NAME),
            LayerSpec::value("parent.feature", ParentFeatureValue::NAME),
            LayerSpec::value("class_frame", ClassFrameValue::NAME),
        ]
    }

    fn writes(&self, _: &LocalTerrainParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::value("entries", Entries::NAME),
            LayerSpec::value("site", Site::NAME),
            LayerSpec::value("rivers", Rivers::NAME),
        ]
    }

    fn validate(&self, params: &mut LocalTerrainParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        check.at_least("relief_m", params.relief_m, 0.0)?;
        check.positive("relief_length_m", params.relief_length_m)?;
        check.at_least("beta", params.beta, 0.0)?;
        check.at_least("lake_smooth_m", params.lake_smooth_m, 0.0)?;
        check.at_least("big_river_q", params.big_river_q, 0.0)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &LocalTerrainParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let size = frame.size_m();
        let mut rng = ctx.sub_rng("relief");
        let fine = relief::relief(
            frame.rows,
            frame.cols,
            // Windows are square, so one side gives the band of both axes.
            size[0],
            &mut rng,
            params.relief_m,
            params.relief_length_m,
            params.beta,
        );
        let mut height = ctx.f64("parent.height")?.clone();
        for (h, f) in height.as_mut_slice().iter_mut().zip(fine.as_slice()) {
            *h += f;
        }
        let refuse = |e: LocalTerrainError| ctx.fail(e.to_string());
        let parent = ctx.value::<ParentFeatures>("parent.features")?;
        let feature = ctx.value::<ParentFeatureValue>("parent.feature")?;
        let r_built_m = ctx.value::<ClassFrameValue>("class_frame")?.frame.r_built_m;
        let found = entries::entries(&parent.features, size).map_err(refuse)?;
        if parent.roads_in_parent == 0 {
            return Err(refuse(LocalTerrainError::NoRoad(feature.id.clone())));
        }
        let river_lines = rivers::clipped(&parent.features, size).map_err(refuse)?;
        let place = site::site(feature, r_built_m).map_err(refuse)?;

        let mut water = Grid::filled(frame.rows, frame.cols, 0_u8);
        river_draw::draw(&river_lines, params.big_river_q, frame.cell_m, &mut water);
        lakes::mark(
            ctx.f64("parent.water")?,
            params.lake_smooth_m,
            frame.cell_m,
            &mut water,
        );

        ctx.write("height", Layer::F64(height))?;
        ctx.write("water", Layer::U8(water))?;
        ctx.write(
            "entries",
            Layer::Value(Box::new(Entries { entries: found })),
        )?;
        ctx.write("site", Layer::Value(Box::new(place)))?;
        ctx.write("rivers", Layer::Value(Box::new(river_lines)))?;
        Ok(StageReport::default())
    }
}
