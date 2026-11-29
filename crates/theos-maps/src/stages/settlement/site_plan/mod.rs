//! `site_plan` (spec P29 §5.6): where the settlement's market square lies, how interesting each
//! cell is to build on, and the zones around the centre.
//!
//! - **`interest`** (`interest`): flatness, dryness, closeness to water, to the entries'
//!   least-cost paths and to the site point.
//! - **`centre`** (`shapes`): the cell of the highest interest within `0.35·r_built` of the site
//!   point among the cells a least-cost path reaches from at least one entry (`reach`, each
//!   entry with its road class's grade limit; from the site's own cell when the window has no
//!   entry), ties in lattice order; its square is a
//!   polygon of `square_radius_m` around it (ruling P5: `main_streets` only reads it). No such
//!   cell fails the stage naming the site.
//! - **`zones`**: rings around the centre as the recipe lists them.

mod interest;
mod params;
mod reach;
mod shapes;
#[cfg(test)]
mod tests;

pub use params::{SitePlanParams, ZoneParams, ZoneReach};

use crate::kernels::geometry::lattice::point_m;
use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::route::{self, settlement_terrain};
use crate::stages::settlement::values::{Centre, Entries, Site, Zones};
use crate::stages::terrain::roads::StepCost;
use crate::world::{Layer, ValueType};

/// The site as an error message names it: its name, and its parent feature when it has one.
fn label(site: &Site) -> String {
    match &site.feature {
        Some(feature) => format!("`{}` ({feature})", site.name),
        None => format!("`{}`", site.name),
    }
}

/// The stage `site_plan`.
pub struct SitePlan;

impl TypedStage for SitePlan {
    type Params = SitePlanParams;
    const ID: &'static str = "site_plan";
    const SUMMARY: &'static str =
        "The settlement's centre and square, the interest of each cell and the zones.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &SitePlanParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::value("entries", Entries::NAME),
            LayerSpec::value("site", Site::NAME),
        ]
    }

    fn writes(&self, _: &SitePlanParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::f64("interest"),
            LayerSpec::value("zones", Zones::NAME),
        ]
    }

    fn validate(&self, params: &mut SitePlanParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &SitePlanParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let site = ctx.value::<Site>("site")?.clone();
        let entries = ctx.value::<Entries>("entries")?;
        let height = ctx.f64("height")?;
        let water = ctx.u8("water")?;
        let owned = settlement_terrain(height, water);
        let roads = route::roads(&params.route, params.bridge_max_m);
        let cost = StepCost::new(owned.terrain(), &roads, &frame);
        let token = ctx.cancel_token();
        let cancel = || token.is_cancelled();
        let reach = reach::reach(
            &cost,
            &frame,
            &entries.entries,
            &site,
            params.bridge_max_m,
            &cancel,
        )
        .map_err(|e| match e {
            reach::ReachError::Kernel(k) => ctx.kernel_failed(k),
            reach::ReachError::Lattice(l) => ctx.fail(l.to_string()),
            reach::ReachError::Class(message) => ctx.fail(message),
        })?;
        let ground = interest::Ground {
            frame: &frame,
            height,
            water,
            paths: &reach.paths,
            site_m: point_m(site.at),
            r_built_m: site.r_built_m,
        };
        let interest = interest::interest(params, &ground).map_err(|e| ctx.kernel_failed(e))?;
        let radius_m = interest::CENTRE_SHARE * site.r_built_m;
        let cell = shapes::centre_cell(
            &frame,
            &interest,
            &reach.reached,
            point_m(site.at),
            radius_m,
        )
        .ok_or_else(|| {
            ctx.fail(format!(
                "no cell within {radius_m:.1} m of the site {} is reachable from an entry",
                label(&site)
            ))
        })?;
        let at = route::centre(&frame, cell).map_err(|e| ctx.fail(e.to_string()))?;
        let square =
            shapes::square(at, params.square_radius_m).map_err(|e| ctx.fail(e.to_string()))?;
        let zones = shapes::zones(&params.zones, site.r_built_m).map_err(|name| {
            ctx.fail(format!("the zone `{name}` ends inside the zone before it"))
        })?;
        ctx.write("centre", Layer::Value(Box::new(Centre { at, square })))?;
        ctx.write("interest", Layer::F64(interest))?;
        ctx.write("zones", Layer::Value(Box::new(Zones { zones })))?;
        Ok(StageReport::default())
    }
}
