//! `organic_streets` (spec P29 §5.7, after Emilien 2012): streets that grow from the graph into
//! a zone, one candidate point at a time.
//!
//! 1. **Candidates** (`candidates`): `attempts` cells drawn from the stage's random stream in a
//!    fixed order, each kept with probability `interest` (clamped to [0, 1]) when it lies in the
//!    zone, outside the wall's cells, and at least `spacing_m` from every street.
//! 2. **Connect** (`connect`): each kept point takes its least-cost way to the nearest street
//!    cell (P08's `Router` with the merge discount, searched only up to the first street cell,
//!    plan ruling L16) and its end joins the street there. The class is `street` while the
//!    graph's street length is below `street_km`, then `lane`.
//! 3. **Loops** (`loops`): from the new free end, the nearest node ahead in the cone
//!    (`loop_angle`, `loop_reach_m`) that is not on the street's own access path is joined with
//!    probability `loop_p`, by a way without the merge discount searched within twice the reach.
//! 4. **Snap** (Parish & Müller 2001): a free end within `snap_m` of a node or street extends to
//!    it; crossings are made by the graph's noding.
//! 5. **Barriers**: no way or extension enters a wall cell outside a street gate (`barrier`);
//!    lakes are never crossed and rivers only by bridges (the settlement's step costs).
//!
//! The loop draws come from the sub-stream `loops`, one per laid street, so the candidate
//! stream stays exactly `attempts` cells long.

mod candidates;
mod connect;
mod loops;
mod params;
#[cfg(test)]
mod tests;

pub use params::{OrganicStreetsParams, OrganicWidths};

use crate::kernels::geometry::lattice::{LatticeError, Point};
use crate::rng::StageRng;
use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::barrier::Barrier;
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph, rasterise};
use crate::stages::settlement::planned::stubs;
use crate::stages::settlement::route::{self, Start, centre, settlement_terrain};
use crate::stages::settlement::values::{Centre, Wall, Zones};
use crate::stages::settlement::zone::zone_area;
use crate::stages::terrain::roads::StepCost;
use crate::world::{Layer, MapFrame, ValueType};
use candidates::Spacing;
use connect::Network;

/// The stage `organic_streets`.
pub struct OrganicStreets;

impl TypedStage for OrganicStreets {
    type Params = OrganicStreetsParams;
    const ID: &'static str = "organic_streets";
    const SUMMARY: &'static str = "Streets that grow organically from the graph into a zone.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &OrganicStreetsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::f64("interest"),
            LayerSpec::value("zones", Zones::NAME),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::value("wall", Wall::NAME).optional(),
        ]
    }

    fn writes(&self, _: &OrganicStreetsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::u8("streets"),
        ]
    }

    fn validate(&self, params: &mut OrganicStreetsParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &OrganicStreetsParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let area = zone_area(ctx, params.zone.as_deref())?;
        let barrier = Barrier::new(ctx.value_opt::<Wall>("wall")?, &frame);
        let interest = ctx.f64("interest")?.clone();
        let owned = settlement_terrain(ctx.f64("height")?, ctx.u8("water")?);
        let draws = candidates::draw(ctx.rng(), params.attempts, frame.rows * frame.cols);
        let mut loop_rng = ctx.sub_rng("loops");
        let mut graph = *ctx.take_value::<StreetGraph>("street_graph")?;
        let base = graph.clone();
        let roads_params = route::roads(&params.route, params.bridge_max_m);
        let cost = StepCost::new(owned.terrain(), &roads_params, &frame);
        let streets = rasterise(&graph, &frame);
        let mut grow = Grow {
            params,
            frame,
            spacing: Spacing::new(&streets.map(|s| s > 0), &frame, params.spacing_m)
                .map_err(|e| ctx.kernel_failed(e))?,
            network: Network::new(&cost, &frame, &barrier, &streets),
            loop_rng: &mut loop_rng,
            laid: 0,
            lines: Vec::new(),
            ids: Vec::new(),
        };
        let token = ctx.cancel_token();
        let cancel = || token.is_cancelled();
        for d in draws {
            if !(area.holds(&frame, d.cell)
                && !barrier.blocks(d.cell)
                && grow.spacing.clear(d.cell)
                && candidates::kept(d, &interest))
            {
                continue;
            }
            grow.candidate(&mut graph, d.cell, &cancel)
                .map_err(|e| match e {
                    GrowError::Kernel(k) => ctx.kernel_failed(k),
                    GrowError::Other(message) => ctx.fail(message),
                })?;
        }
        // A laid street that never joined the graph is removed (the class of a join dropped
        // quietly): the stage's streets all hang off what it started from.
        let (graph, islands) =
            stubs::remove_islands(&base, graph, &grow.lines, &grow.ids, OrganicStreets::ID)
                .map_err(|e| ctx.fail(e.to_string()))?;
        let mut report = StageReport::default();
        report.put("streets_laid", crate::kernels::num::to_f64(grow.laid));
        report.put("islands_removed", crate::kernels::num::to_f64(islands));
        let streets = rasterise(&graph, &frame);
        ctx.write("street_graph", Layer::Value(Box::new(graph)))?;
        ctx.write("streets", Layer::U8(streets))?;
        Ok(report)
    }
}

/// Why growing one street failed.
enum GrowError {
    /// A kernel failed (cancelled).
    Kernel(crate::kernels::KernelError),
    /// Anything else, as a message.
    Other(String),
}

impl From<crate::kernels::KernelError> for GrowError {
    fn from(e: crate::kernels::KernelError) -> Self {
        Self::Kernel(e)
    }
}

impl From<LatticeError> for GrowError {
    fn from(e: LatticeError) -> Self {
        Self::Other(e.to_string())
    }
}

impl From<crate::stages::settlement::graph::GraphError> for GrowError {
    fn from(e: crate::stages::settlement::graph::GraphError) -> Self {
        Self::Other(e.to_string())
    }
}

/// The state of the growth between candidates.
struct Grow<'a, 'c> {
    params: &'a OrganicStreetsParams,
    frame: MapFrame,
    spacing: Spacing,
    network: Network<'c>,
    loop_rng: &'a mut StageRng,
    laid: usize,
    /// The lines laid so far and their ids in the graph.
    lines: Vec<Line>,
    ids: Vec<u32>,
}

impl Grow<'_, '_> {
    /// Connects the kept candidate `cell` to the nearest street, then perhaps closes a loop
    /// from it. A candidate no way joins, or whose join would cross the wall, lays nothing.
    fn candidate(
        &mut self,
        graph: &mut StreetGraph,
        cell: usize,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), GrowError> {
        let class = if graph.length_m(StreetClass::Street) < self.params.street_km * 1000.0 {
            StreetClass::Street
        } else {
            StreetClass::Lane
        };
        let network = &self.network;
        let Some(cells) =
            network.route(cell, class, true, &|c| network.is_street(c), None, cancel)?
        else {
            return Ok(());
        };
        let Some(&last) = cells.last() else {
            return Ok(());
        };
        let end = centre(&self.frame, cell)?;
        let reached = centre(&self.frame, last)?;
        let Some(join) = connect::join(graph, &self.frame, reached, self.params.snap_m) else {
            return Ok(());
        };
        if !self.network.clear(reached, join) {
            return Ok(());
        }
        // Step 4: the free end extends to a node or street within `snap_m`.
        let from = match connect::snap(graph, end, self.params.snap_m) {
            Some(p) if p != end && self.network.clear(p, end) => p,
            _ => end,
        };
        let ids = self.lay(graph, from, cell, &cells, join, class)?;
        self.network.mark(&cells);
        self.spacing
            .mark(&cells, self.params.width_m.of(class) / 2.0);
        self.laid += 1;
        // Step 3: one draw per laid street, whatever it decides.
        let u = self.loop_rng.uniform();
        if u < self.params.loop_p && cells.len() >= 2 && from == end {
            self.close_loop(graph, &cells, &ids, class, cancel)?;
        }
        Ok(())
    }

    /// Lays the way `cells` from `from` (the free end, or where it snapped) to `join` as lines
    /// of `class`, split at bridges; returns their ids.
    fn lay(
        &mut self,
        graph: &mut StreetGraph,
        from: Point,
        first: usize,
        cells: &[usize],
        join: Point,
        class: StreetClass,
    ) -> Result<Vec<u32>, GrowError> {
        let start = Start {
            cell: first,
            bridge_to: None,
        };
        let pieces = route::lines_to(
            from,
            &start,
            cells,
            Some(join),
            self.network.cost(),
            &self.frame,
        )?;
        let lines: Vec<Line> = pieces
            .into_iter()
            .map(|piece| Line {
                points: piece.points,
                class,
                width_m: self.params.width_m.of(class),
                bridge: piece.bridge,
                stage: OrganicStreets::ID.to_owned(),
                entry: None,
            })
            .collect();
        let ids = graph.add_lines(&lines)?;
        self.lines.extend(lines);
        self.ids.extend(&ids);
        Ok(ids)
    }

    /// From the free end `cells[0]`, joins the nearest node ahead in the cone that is not on the
    /// lines `own`; nothing when there is none or no way reaches it within twice the reach.
    fn close_loop(
        &mut self,
        graph: &mut StreetGraph,
        cells: &[usize],
        own: &[u32],
        class: StreetClass,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), GrowError> {
        let end = centre(&self.frame, cells[0])?;
        let [ex, ey] = self.frame.index_centre_m(cells[0]);
        let [bx, by] = self.frame.index_centre_m(cells[1]);
        let cone = loops::Cone {
            end,
            ahead: [ex - bx, ey - by],
            angle_deg: self.params.loop_angle,
            reach_m: self.params.loop_reach_m,
        };
        let own_nodes = loops::own_nodes(graph, own);
        let Some(node) = loops::target(graph, &cone, &own_nodes) else {
            return Ok(());
        };
        let target = route::cell_of(&self.frame, node);
        let within = 2.0 * self.params.loop_reach_m;
        let network = &self.network;
        let Some(way) = network.route(
            cells[0],
            class,
            false,
            &|c| c == target,
            Some(within),
            cancel,
        )?
        else {
            return Ok(());
        };
        let Some(&last) = way.last() else {
            return Ok(());
        };
        if !self.network.clear(centre(&self.frame, last)?, node) {
            return Ok(());
        }
        self.lay(graph, end, cells[0], &way, node, class)?;
        self.network.mark(&way);
        self.spacing.mark(&way, self.params.width_m.of(class) / 2.0);
        Ok(())
    }
}
