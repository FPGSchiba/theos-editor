//! The checks of `wall` (spec P29 §5.8), all errors: the ring is closed and simple, encloses the
//! centre, crosses no lake cell, crosses a river only at a `water-gate`, and every main street
//! crosses it exactly once, at a gate.
//!
//! Each main street is followed along its way to the centre (`routes`), merges with other main
//! streets included: a way from outside the ring that does not cross it, or crosses it more than
//! once, fails, and so does one that does not reach the centre. A crossing is "at" a gate when
//! every ring cell it passes lies within [`GATE_OPEN_CELLS`] cells of a gate, the reach within
//! which the barrier of the later street stages opens, so a later street can pass where the main
//! street does.

use crate::kernels::geometry::lattice::{Point, Polygon, point_m};
use crate::kernels::geometry::predicates::{Containment, Crossing, contains, segments};
use crate::stage::Finding;
use crate::stages::settlement::barrier::{GATE_OPEN_CELLS, walk};
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::values::{Centre, Gate, GateKind, Wall};
use crate::world::{MapFrame, World};

use super::routes::main_ways;
use super::sides::{Side, Sides, Street};
use crate::stages::settlement::route::{is_lake, is_river};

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
        streets(frame, graph, &sides, centre.at, &gates, &mut found);
    }
    found
}

/// The street checks: the way of every main street to the centre crosses the wall exactly once
/// (`routes`), and every crossing of every street is at a gate.
fn streets(
    frame: &MapFrame,
    graph: &StreetGraph,
    sides: &Sides,
    centre: Point,
    gates: &[&Gate],
    found: &mut Vec<Finding>,
) {
    let mut check_gates = |street: &Street, crossings: &[super::sides::Crossing]| {
        for crossing in crossings {
            let at_gate = crossing
                .cells
                .iter()
                .all(|&i| near_gate(frame, gates, frame.index_centre_m(i)));
            if !at_gate {
                found.push(Finding::error(format!(
                    "{street} crosses the wall at {} without a gate",
                    place(point_m(crossing.at))
                )));
            }
        }
    };
    let mut counts = Vec::new();
    for (street, way) in main_ways(graph, centre) {
        let Some(way) = way else {
            counts.push(format!(
                "{street} does not reach the centre, so it does not cross the wall"
            ));
            continue;
        };
        let lines: Vec<(&[Point], u32)> = way.iter().map(|(l, id)| (l.as_slice(), *id)).collect();
        let crossings = match sides.crossings(&lines) {
            Ok(c) => c,
            Err(e) => {
                counts.push(e.to_string());
                continue;
            }
        };
        if crossings.len() > 1 {
            counts.push(format!(
                "{street} crosses the wall {} times, not once",
                crossings.len()
            ));
        } else if crossings.is_empty() && sides.ends(&lines).0 == Some(Side::Out) {
            counts.push(format!("{street} does not cross the wall"));
        }
        check_gates(&street, &crossings);
    }
    for edge in graph
        .edges
        .iter()
        .filter(|e| e.class != StreetClass::MainStreet)
    {
        match sides.crossings(&[(edge.line.as_slice(), edge.id)]) {
            Ok(crossings) => check_gates(&Street::of(edge), &crossings),
            Err(e) => counts.push(e.to_string()),
        }
    }
    found.extend(counts.into_iter().map(Finding::error));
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
