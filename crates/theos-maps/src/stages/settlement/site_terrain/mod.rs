//! `site_terrain` (spec P29 §5.5, standalone): the terrain of a settlement map that has no
//! parent, for fixtures and for a town without a region. Everything comes from the recipe:
//!
//! - **`height`**: a tilted plane plus the fine relief of `local_terrain` (`relief`).
//! - **`water`** and **`rivers`**: the optional river, a polyline of frame fractions drawn at its
//!   width (`river_draw`); `big_river_q` decides river or stream from its discharge.
//! - **`entries`**: the listed edge points with their road classes and the step inwards.
//! - **`site`**: the frame's centre, with the class of the `class` parameter, which the frame
//!   rule reads from the raw stage table (L8).

mod params;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

pub use params::{EntryParams, RiverParams, SiteTerrainParams};

use crate::child::ClassFrameValue;
use crate::features::generated_name;
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{LatticeError, Point, snap};
use crate::kernels::num::to_f64;
use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::clip::inward;
use crate::stages::settlement::values::{Entries, Entry, RiverLine, Rivers, SettlementClass, Site};
use crate::stages::settlement::{relief, river_draw};
use crate::world::{Layer, ValueType};

/// The stage `site_terrain`.
pub struct SiteTerrain;

/// A point of frame fractions on the lattice of a window of extent `size` (metres).
fn lattice(f: [f64; 2], size: [f64; 2]) -> Result<Point, LatticeError> {
    Ok(Point::new(snap(f[0] * size[0])?, snap(f[1] * size[1])?))
}

impl TypedStage for SiteTerrain {
    type Params = SiteTerrainParams;
    const ID: &'static str = "site_terrain";
    const SUMMARY: &'static str =
        "The terrain of a settlement map without a parent: tilted plane, river, entries, site.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Standalone;

    fn reads(&self, _: &SiteTerrainParams) -> Vec<LayerSpec> {
        vec![LayerSpec::value("class_frame", ClassFrameValue::NAME)]
    }

    fn writes(&self, _: &SiteTerrainParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::value("entries", Entries::NAME),
            LayerSpec::value("site", Site::NAME),
            LayerSpec::value("rivers", Rivers::NAME),
        ]
    }

    fn validate(&self, params: &mut SiteTerrainParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &SiteTerrainParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let size = frame.size_m();
        let class_frame = ctx.value::<ClassFrameValue>("class_frame")?.clone();
        let mut rng = ctx.sub_rng("relief");
        let mut height = relief::relief(
            frame.rows,
            frame.cols,
            size[0],
            &mut rng,
            params.relief_m,
            params.relief_length_m,
            params.beta,
        );
        for r in 0..frame.rows {
            for c in 0..frame.cols {
                let x = (to_f64(c) + 0.5) * frame.cell_m;
                let y = (to_f64(r) + 0.5) * frame.cell_m;
                let plane = params.tilt[0] * x + params.tilt[1] * y;
                height.set(r, c, height.get(r, c) + plane);
            }
        }

        let refuse = |e: LatticeError| ctx.fail(e.to_string());
        let mut river_lines = Rivers { rivers: Vec::new() };
        if let Some(river) = &params.river {
            let line = river
                .path
                .iter()
                .map(|f| lattice(*f, size))
                .collect::<Result<Vec<_>, _>>()
                .map_err(refuse)?;
            let n = line.len();
            river_lines.rivers.push(RiverLine {
                line,
                width_m: vec![river.width_m; n],
                discharge_m3s: vec![river.discharge_m3s; n],
            });
        }
        let mut water = Grid::filled(frame.rows, frame.cols, 0_u8);
        river_draw::draw(&river_lines, params.big_river_q, frame.cell_m, &mut water);

        let far = lattice([1.0, 1.0], size).map_err(refuse)?;
        let mut found = Vec::with_capacity(params.entries.len());
        for entry in &params.entries {
            let at = lattice(entry.at, size).map_err(refuse)?;
            let Some(step) = inward(at, far) else {
                return Err(ctx.fail("an entry does not lie on the frame edge"));
            };
            found.push(Entry {
                at,
                class: entry.class.clone(),
                road: None,
                inward: step,
            });
        }

        let name = params.name.clone().unwrap_or_else(|| {
            let mut rng = ctx.sub_rng("name");
            generated_name(&mut rng, &mut BTreeSet::new(), None)
        });
        let class = SettlementClass::from_name(&class_frame.class)
            .ok_or_else(|| ctx.fail(format!("`{}` is no settlement class", class_frame.class)))?;
        let place = Site {
            at: lattice([0.5, 0.5], size).map_err(refuse)?,
            class,
            name,
            population: params.population,
            r_built_m: class_frame.frame.r_built_m,
            feature: None,
        };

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
