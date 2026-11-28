//! The checks of `wall` (spec P29 §5.8), all errors: the ring is closed and simple, encloses the
//! centre, crosses no lake cell, crosses a river only at a `water-gate`, and every main street
//! crosses it exactly once, at a gate.
//!
//! A crossing is "at" a gate when the gate lies within [`GATE_OPEN_CELLS`] cells of the crossing
//! point or of one of the ring cells it passes, the reach within which the barrier of the later
//! street stages opens.

use crate::kernels::geometry::lattice::{Point, Polygon, point_m};
use crate::kernels::geometry::predicates::{Containment, Crossing, contains, segments};
use crate::stage::Finding;
use crate::stages::settlement::barrier::{GATE_OPEN_CELLS, walk};
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::{Centre, Gate, GateKind, Wall};
use crate::world::{MapFrame, World};

use super::ring::{is_lake, is_river};
use super::sides::Sides;

/// The findings of the checks on `world`; none without a `wall`.
pub(super) fn check(world: &World) -> Vec<Finding> {
    let (Some(wall), Some(centre), Some(water)) = (
        world.value::<Wall>("wall"),
        world.value::<Centre>("centre"),
        world.u8("water"),
    ) else {
        return Vec::new();
    };
    let frame = world.frame();
    let mut found = Vec::new();
    if !simple(&wall.ring) {
        found.push(Finding::error("the wall ring is not closed and simple"));
        return found;
    }
    let polygon = Polygon {
        outer: wall.ring.clone(),
        holes: Vec::new(),
    };
    if contains(&polygon, centre.at) != Containment::Inside {
        found.push(Finding::error("the wall ring does not enclose the centre"));
    }
    let cells = ring_cells(frame, &wall.ring);
    let water_gates: Vec<&Gate> = wall
        .gates
        .iter()
        .filter(|g| g.kind == GateKind::WaterGate)
        .collect();
    if let Some(&lake) = cells.iter().find(|&&i| is_lake(water.as_slice()[i])) {
        found.push(Finding::error(format!(
            "the wall ring crosses a lake at {}",
            place(frame.index_centre_m(lake))
        )));
    }
    for run in river_runs(&cells, water.as_slice()) {
        if !run
            .iter()
            .any(|&i| near_gate(frame, &water_gates, frame.index_centre_m(i)))
        {
            found.push(Finding::error(format!(
                "the wall ring crosses a river at {} without a water-gate",
                place(frame.index_centre_m(run[run.len() / 2]))
            )));
        }
    }
    if let (Some(graph), Some(sides)) = (
        world.value::<StreetGraph>("street_graph"),
        Sides::new(frame, &wall.ring, centre.at),
    ) {
        let gates: Vec<&Gate> = wall
            .gates
            .iter()
            .filter(|g| g.kind == GateKind::Gate)
            .collect();
        for (street, crossings) in sides.crossings(graph, |_| true) {
            if crossings.len() > 1 {
                found.push(Finding::error(format!(
                    "{street} crosses the wall {} times, not once",
                    crossings.len()
                )));
            }
            for crossing in &crossings {
                let at_gate = near_gate(frame, &gates, point_m(crossing.at))
                    || crossing
                        .cells
                        .iter()
                        .any(|&i| near_gate(frame, &gates, frame.index_centre_m(i)));
                if !at_gate {
                    found.push(Finding::error(format!(
                        "{street} crosses the wall at {} without a gate",
                        place(point_m(crossing.at))
                    )));
                }
            }
        }
    }
    found
}

/// `[x, y]` m as text.
fn place([x, y]: [f64; 2]) -> String {
    format!("({x}, {y}) m")
}

/// Whether one of `gates` lies within [`GATE_OPEN_CELLS`] cells of `at` m.
fn near_gate(frame: &MapFrame, gates: &[&Gate], at: [f64; 2]) -> bool {
    let reach = GATE_OPEN_CELLS * frame.cell_m;
    gates.iter().any(|g| {
        let [gx, gy] = point_m(g.at);
        libm::hypot(gx - at[0], gy - at[1]) <= reach
    })
}

/// Whether the closed `ring` has at least three points and no two of its segments meet except
/// two in a row at their shared point.
pub(super) fn simple(ring: &[Point]) -> bool {
    let count = ring.len();
    if count < 3 {
        return false;
    }
    let seg = |k: usize| (ring[k], ring[(k + 1) % count]);
    for first in 0..count {
        let (from, to) = seg(first);
        if from == to {
            return false;
        }
        for second in first + 1..count {
            let (other_from, other_to) = seg(second);
            let adjacent = second == first + 1 || (first == 0 && second == count - 1);
            match segments(from, to, other_from, other_to) {
                Crossing::None => {}
                Crossing::Touch(_) if adjacent => {}
                _ => return false,
            }
        }
    }
    true
}

/// The cells the closed `ring` passes, in order, without repeats in a row.
fn ring_cells(frame: &MapFrame, ring: &[Point]) -> Vec<usize> {
    let mut cells: Vec<usize> = Vec::new();
    for (k, &a) in ring.iter().enumerate() {
        walk(frame, a, ring[(k + 1) % ring.len()], &mut |i| {
            if cells.last() != Some(&i) {
                cells.push(i);
            }
        });
    }
    cells
}

/// The runs of river cells along the closed walk `cells`.
fn river_runs(cells: &[usize], water: &[u8]) -> Vec<Vec<usize>> {
    let river = |k: usize| is_river(water[cells[k % cells.len()]]);
    let Some(start) = (0..cells.len()).find(|&k| !river(k)) else {
        return if cells.is_empty() {
            Vec::new()
        } else {
            vec![cells.to_vec()]
        };
    };
    let mut runs = Vec::new();
    let mut run = Vec::new();
    for k in 1..=cells.len() {
        if river(start + k) {
            run.push(cells[(start + k) % cells.len()]);
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    runs
}
