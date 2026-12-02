//! The `playability` stage (spec §5.5, §5.9): the analysis of an interior, which fails the run
//! when the interior is unplayable.
//!
//! A thin wrapper over [`analyse`]. It reads the room graph, every layer of `space`, `cover`
//! and `envelope` (for `footprint_used_pct`), writes the `analysis` value, reports §5.9's
//! metrics (the two exit distances only when the graph has a reachable exit room) and turns
//! every finding of the analysis into an error finding, whose message starts with its code.
//!
//! On a map with levels (P30 spec §5.10) it still runs once: it reads the layers of every level
//! with the `_at` accessors, analyses the whole graph across them, and adds the level metrics.

use serde::{Deserialize, Serialize};

use crate::rooms::RoomGraph;
use crate::stage::{
    Finding, LayerSpec, MapKind, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::interior::playability_core::{Analysis, Floor, analyse};
use crate::stages::interior::support::{LINKS, ROOM_GRAPH, SPACE_LAYERS, read_space_at};
use crate::world::{Layer, ValueType, World};

/// The metric names of §5.9, in its order.
const METRICS: [&str; 13] = [
    "rooms",
    "connections",
    "cycles",
    "locks",
    "one_way",
    "chokepoints",
    "dead_end_pct",
    "footprint_used_pct",
    "hall_share_pct",
    "critical_path_m",
    "longest_sightline_m",
    "start_to_exit_min_m",
    "goal_to_exit_min_m",
];

/// The metric names of a map with levels (P30 spec §5.10), after [`METRICS`].
const LEVEL_METRICS: [&str; 7] = [
    "levels_used",
    "links",
    "stairs",
    "ladders",
    "lifts",
    "level_drops",
    "cross_level_cycles",
];

/// The parameters of `playability`: none.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct PlayabilityParams {}

/// The metrics of `a` by name; an exit distance only when it is known.
fn metrics_of(a: &Analysis) -> Vec<(&'static str, f64)> {
    let mut out = vec![
        ("rooms", a.rooms),
        ("connections", a.connections),
        ("cycles", a.cycles),
        ("locks", a.locks),
        ("one_way", a.one_way),
        ("chokepoints", a.chokepoints),
        ("dead_end_pct", a.dead_end_pct),
        ("footprint_used_pct", a.footprint_used_pct),
        ("hall_share_pct", a.hall_share_pct),
        ("critical_path_m", a.critical_path_m),
        ("longest_sightline_m", a.longest_sightline_m),
    ];
    out.extend(a.start_to_exit_min_m.map(|m| ("start_to_exit_min_m", m)));
    out.extend(a.goal_to_exit_min_m.map(|m| ("goal_to_exit_min_m", m)));
    if let Some(l) = &a.levels {
        out.extend([
            ("levels_used", l.levels_used),
            ("links", l.links),
            ("stairs", l.stairs),
            ("ladders", l.ladders),
            ("lifts", l.lifts),
            ("level_drops", l.level_drops),
            ("cross_level_cycles", l.cross_level_cycles),
        ]);
    }
    out
}

/// The stage `playability`.
pub struct Playability;

impl TypedStage for Playability {
    type Params = PlayabilityParams;
    const ID: &'static str = "playability";
    const SUMMARY: &'static str =
        "The playability analysis of an interior; an unplayable interior fails the run.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];

    fn reads(&self, _: &PlayabilityParams) -> Vec<LayerSpec> {
        let mut reads = vec![ROOM_GRAPH];
        reads.extend(SPACE_LAYERS);
        reads.extend([
            LayerSpec::mask("cover").per_level(),
            LayerSpec::mask("envelope").per_level(),
            LINKS,
        ]);
        reads
    }

    fn writes(&self, _: &PlayabilityParams) -> Vec<LayerSpec> {
        vec![LayerSpec::value("analysis", Analysis::NAME)]
    }

    fn metric_names(&self, _: &PlayabilityParams) -> Vec<&'static str> {
        METRICS.iter().chain(&LEVEL_METRICS).copied().collect()
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        _: &PlayabilityParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let with_levels = !ctx.levels().is_empty();
        // The levels bottom first with their elevations; one unnamed level without levels.
        let levels: Vec<(Option<String>, f64)> = if with_levels {
            ctx.levels()
                .iter()
                .map(|l| (Some(l.id.clone()), l.elevation_m))
                .collect()
        } else {
            vec![(None, 0.0)]
        };
        let analysis = {
            let graph = ctx.value::<RoomGraph>("room_graph")?;
            let mut spaces = Vec::with_capacity(levels.len());
            for (id, _) in &levels {
                spaces.push(read_space_at(ctx, id.as_deref(), graph.rooms.len())?);
            }
            let mut floors = Vec::with_capacity(levels.len());
            for ((id, elevation_m), space) in levels.iter().zip(&spaces) {
                floors.push(Floor {
                    id: id.as_deref().unwrap_or(""),
                    space,
                    cover: ctx.mask_at(id.as_deref(), "cover")?,
                    envelope: ctx.mask_at(id.as_deref(), "envelope")?,
                    elevation_m: *elevation_m,
                });
            }
            analyse(
                graph,
                &floors,
                frame.cell_m,
                (frame.rows, frame.cols),
                with_levels,
            )
            .map_err(|e| ctx.kernel_failed(e))?
        };
        let mut report = StageReport::default();
        for (name, value) in metrics_of(&analysis) {
            report.put(name, value);
        }
        ctx.write("analysis", Layer::Value(Box::new(analysis)))?;
        Ok(report)
    }

    fn checks(&self, world: &World, _: &PlayabilityParams, _: &StageReport) -> Vec<Finding> {
        match world.value::<Analysis>("analysis") {
            Some(a) => a
                .findings
                .iter()
                .map(|(_, message)| Finding::error(message.clone()))
                .collect(),
            None => vec![Finding::error("the analysis is missing")],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC: CE-80.2
    #[test]
    fn the_metrics_follow_the_spec_and_skip_unknown_exit_distances() {
        let a = Analysis {
            rooms: 7.0,
            connections: 7.0,
            cycles: 1.0,
            locks: 1.0,
            one_way: 1.0,
            chokepoints: 0.0,
            dead_end_pct: 0.0,
            footprint_used_pct: 50.0,
            hall_share_pct: 20.0,
            critical_path_m: 30.0,
            longest_sightline_m: 12.0,
            start_to_exit_min_m: None,
            goal_to_exit_min_m: Some(4.0),
            route: Vec::new(),
            route_points: Vec::new(),
            route_stretches: Vec::new(),
            findings: Vec::new(),
            levels: None,
        };
        let names: Vec<&str> = metrics_of(&a).iter().map(|(n, _)| *n).collect();
        let mut want: Vec<&str> = METRICS.to_vec();
        want.retain(|&n| n != "start_to_exit_min_m");
        assert_eq!(names, want);
        let stage = Playability;
        let mut declared = METRICS.to_vec();
        declared.extend(LEVEL_METRICS);
        assert_eq!(stage.metric_names(&PlayabilityParams {}), declared);
        // With levels, the level metrics follow in their order.
        let with = Analysis {
            levels: Some(crate::stages::interior::playability_links::LevelMetrics {
                levels_used: 2.0,
                links: 3.0,
                stairs: 1.0,
                ladders: 1.0,
                lifts: 1.0,
                level_drops: 1.0,
                cross_level_cycles: 1.0,
            }),
            ..a
        };
        let names: Vec<&str> = metrics_of(&with).iter().map(|(n, _)| *n).collect();
        want.extend(LEVEL_METRICS);
        assert_eq!(names, want);
    }
}
