//! Synthetic fields, grounds and graph checks shared by the tests of `planned_streets`.
//! Everything here is synthetic.

use std::collections::BTreeMap;

use super::basis::Basis;
use super::field::TensorField;
use super::ground::Ground;
use crate::grid::Grid;
use crate::stages::settlement::barrier::Barrier;
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::Wall;
use crate::stages::settlement::zone::ZoneArea;
use crate::world::MapFrame;

/// The field of `bases` on flat ground with `water` and the streets of `graph`.
pub(super) fn field(
    frame: &MapFrame,
    water: &Grid<u8>,
    graph: &StreetGraph,
    bases: &[(Basis, f64, f64)],
) -> TensorField {
    let height = Grid::filled(frame.rows, frame.cols, 100.0);
    TensorField::build(bases, &height, water, graph, None, frame, 0.01).unwrap()
}

/// The ground of `zone` with `water`, the barrier of `wall`, and discs of `clear_m`.
pub(super) fn ground(
    frame: &MapFrame,
    zone: ZoneArea,
    water: &Grid<u8>,
    wall: Option<&Wall>,
    field: &TensorField,
    clear_m: f64,
) -> Ground {
    Ground::new(
        frame,
        zone,
        water,
        Barrier::new(wall, frame),
        field,
        clear_m,
    )
    .unwrap()
}

pub(super) fn find(parent: &mut BTreeMap<u32, u32>, mut i: u32) -> u32 {
    while parent[&i] != i {
        let up = parent[&parent[&i]];
        parent.insert(i, up);
        i = up;
    }
    i
}

/// The components of the graph's nodes, by node id.
pub(super) fn components(graph: &StreetGraph) -> BTreeMap<u32, u32> {
    let mut parent: BTreeMap<u32, u32> = graph.nodes.iter().map(|n| (n.id, n.id)).collect();
    for e in &graph.edges {
        let (a, b) = (find(&mut parent, e.a), find(&mut parent, e.b));
        if a != b {
            parent.insert(a, b);
        }
    }
    let ids: Vec<u32> = parent.keys().copied().collect();
    ids.into_iter().map(|i| (i, find(&mut parent, i))).collect()
}
