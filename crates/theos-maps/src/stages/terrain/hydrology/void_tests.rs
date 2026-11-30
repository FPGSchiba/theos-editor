//! `hydrology` keeps the void dry (spec §5.4): no river on a void cell, river lines end before it
//! and `flow_dir` is 0 on and into it.

use super::lines::{Geometry, lines};
use super::rasters::rasters;
use super::tests::{
    CELL_M, N, THRESHOLDS, WET, all_edges, at, bowl, compute, frame_of, grid, mask, setup,
};
use super::{Water, WaterFeatures, WaterThresholds};
use crate::grid::Grid;
use crate::kernels::num::{to_f64, to_index};
use crate::stages::terrain::support::run_stage;
use crate::world::Layer;

const GEOMETRY: Geometry = Geometry {
    width_a: 3.0,
    depth_c: 0.3,
};
const LEVELS: WaterThresholds = WaterThresholds {
    river_q: 0.003,
    big_river_q: 0.01,
};

/// Whether cell (r, c) lies within `radius` cells of the centre (32, 32).
fn within(r: usize, c: usize, radius: f64) -> bool {
    let (dr, dc) = (to_f64(r) - 32.0, to_f64(c) - 32.0);
    dr * dr + dc * dc <= radius * radius
}

/// A hole of radius 6 in the middle of a cone that falls toward it.
fn hole() -> Grid<bool> {
    mask(|r, c| within(r, c, 6.0))
}

fn cone() -> Grid<f64> {
    grid(|r, c| {
        let (dr, dc) = (to_f64(r) - 32.0, to_f64(c) - 32.0);
        5.0 * libm::sqrt(dr * dr + dc * dc)
    })
}

fn fixed_with(void: &Grid<bool>) -> Grid<bool> {
    let edges = all_edges();
    mask(|r, c| edges.get(r, c) || void.get(r, c))
}

/// The water of the cone with its hole, the river raster the void-aware `rasters` gives and the
/// void.
fn dry_cone() -> (Water, super::rasters::Rasters, Grid<bool>) {
    let void = hole();
    let water = compute(&cone(), &fixed_with(&void), WET);
    let r = rasters(&water, &LEVELS, &void);
    (water, r, void)
}

/// The cell of a point in metres.
fn cell_of(p: &[f64; 3]) -> usize {
    let at = |m: f64| to_index(m / CELL_M, N);
    at(p[1]) * N + at(p[0])
}

#[test]
fn rivers_end_before_the_void() {
    let (water, r, void) = dry_cone();
    let receivers = &water.routing.drainage.receivers;
    let drainage_into_void = (0..N * N)
        .filter(|&i| !void.as_slice()[i] && void.as_slice()[receivers[i]])
        .count();
    assert!(drainage_into_void > 0, "the cone drains into its hole");
    assert!(r.river.as_slice().iter().any(|&b| b), "the cone has rivers");
    for (i, &is_void) in void.as_slice().iter().enumerate() {
        if is_void {
            assert!(!r.river.as_slice()[i], "river on void cell {i}");
            assert!(!r.big_river.as_slice()[i], "big river on void cell {i}");
            assert_eq!(r.flow_dir.as_slice()[i], 0, "flow_dir on void cell {i}");
        } else if void.as_slice()[receivers[i]] {
            assert_eq!(r.flow_dir.as_slice()[i], 0, "flow_dir into the void at {i}");
        }
    }
    let frame = frame_of(&void);
    let lines = lines(&water, &r.river, &frame, &GEOMETRY);
    assert_ne!(lines.len(), 0, "the cone has river lines");
    let mut into_void = 0;
    for line in &lines {
        // The smoothed tail stays inside the last cell: only that cell may flow into the void.
        let end = cell_of(line.points.last().unwrap());
        into_void += usize::from(void.as_slice()[receivers[end]]);
        for (k, p) in line.points.iter().enumerate() {
            let cell = cell_of(p);
            assert!(!void.as_slice()[cell], "vertex {k} in void cell {cell}");
            assert!(
                cell == end || !void.as_slice()[receivers[cell]],
                "vertex {k} flows into the void before the line's last cell"
            );
        }
    }
    assert!(into_void > 0, "some line ends next to the hole");
}

#[test]
fn a_source_next_to_the_void_makes_no_line() {
    let (water, mut r, void) = dry_cone();
    let receivers = &water.routing.drainage.receivers;
    let cell = (0..N * N)
        .find(|&i| !void.as_slice()[i] && void.as_slice()[receivers[i]])
        .unwrap();
    r.river = mask(|rr, c| at(rr, c) == cell);
    let frame = frame_of(&void);
    assert_eq!(lines(&water, &r.river, &frame, &GEOMETRY).len(), 0);
}

#[test]
fn a_lake_spilling_into_the_void_stays_on_floor() {
    // The bowl's pass leads to a channel down column 32; its cells from row 44 are the void, so
    // the lake spills into the void.
    let void = mask(|r, c| (31..=33).contains(&c) && r >= 44);
    let fixed = fixed_with(&void);
    let water = compute(&bowl(), &fixed, WET);
    let r = rasters(&water, &LEVELS, &void);
    let lake_cells: Vec<usize> = (0..N * N).filter(|&i| r.lake.as_slice()[i]).collect();
    assert!(!lake_cells.is_empty(), "the bowl holds a lake");
    assert!(lake_cells.iter().all(|&i| !void.as_slice()[i]));
    let features = lines(&water, &r.river, &frame_of(&void), &GEOMETRY);
    for line in &features {
        assert!(line.points.iter().all(|p| !void.as_slice()[cell_of(p)]));
    }
    let frame = frame_of(&void);
    for shape in super::outlines::outlines(&water, &frame) {
        let json = serde_json::to_value(&shape).unwrap();
        assert!(json.is_object());
    }
}

#[test]
fn the_stage_writes_a_dry_void() {
    let void = hole();
    let mut w = setup(&cone(), &fixed_with(&void), WET);
    w.remove("void");
    w.insert("void", Layer::Mask(void.clone())).unwrap();
    run_stage(&mut w, &super::Hydrology, THRESHOLDS).unwrap();
    for name in ["river", "big_river"] {
        let layer = w.mask(name).unwrap();
        assert!((0..N * N).all(|i| !(layer.as_slice()[i] && void.as_slice()[i])));
    }
    let features = w.value::<WaterFeatures>("water_features").unwrap();
    assert_ne!(features.rivers.len(), 0);
    assert!(
        features
            .rivers
            .iter()
            .all(|l| l.points.iter().all(|p| !void.as_slice()[cell_of(p)]))
    );
}
