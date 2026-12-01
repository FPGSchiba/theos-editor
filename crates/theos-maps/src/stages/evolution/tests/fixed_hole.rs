//! P31 probe: an interior `fixed` hole is an outlet of every solver, like the drained edge.
//!
//! The Tower's Bore is a set of drained cells inside the map; this proves the premise on a
//! synthetic dome (not canon): a hole in the middle plus the south row, all held at 0 m.

use super::super::test_support::{evolve, processes};
use crate::grid::Grid;
use crate::kernels::num::{to_f64, to_usize};
use crate::kernels::routing::outlets;
use crate::stages::terrain::climate::{Climate, ClimateParams};
use crate::world::{Layer, MapFrame, World};

/// The side of the world.
const N: usize = 32;

/// The grid centre, in cell units.
const CENTRE: f64 = 15.5;

/// The hole's radius in cells.
const HOLE: f64 = 3.0;

/// The squared distance of `(r, c)` from the centre.
fn dist2(r: usize, c: usize) -> f64 {
    let (dr, dc) = (to_f64(r) - CENTRE, to_f64(c) - CENTRE);
    dr * dr + dc * dc
}

fn in_hole(r: usize, c: usize) -> bool {
    dist2(r, c) <= HOLE * HOLE
}

fn is_fixed(r: usize, c: usize) -> bool {
    in_hole(r, c) || r == N - 1
}

/// A 32 x 32 dome `500 − d²/4` with `fixed` = the hole and the south row, held at 0 m.
fn dome_world() -> World {
    let mut w = World::new(MapFrame {
        rows: N,
        cols: N,
        cell_m: 100.0,
    });
    let cells = |f: &dyn Fn(usize, usize) -> f64| {
        Layer::F64(Grid::from_vec(N, N, (0..N * N).map(|i| f(i / N, i % N)).collect()).unwrap())
    };
    let fixed: Vec<bool> = (0..N * N).map(|i| is_fixed(i / N, i % N)).collect();
    w.insert("fixed", Layer::Mask(Grid::from_vec(N, N, fixed).unwrap()))
        .unwrap();
    w.insert(
        "height",
        cells(&|r, c| {
            if is_fixed(r, c) {
                0.0
            } else {
                500.0 - dist2(r, c) / 4.0
            }
        }),
    )
    .unwrap();
    for (name, v) in [
        ("uplift", 1e-3),
        ("sag_rate", 0.0),
        ("erodibility", 1e-5),
        ("diffusivity", 0.01),
        ("critical_slope", 0.6),
        ("erosion", 0.0),
        ("deposition", 0.0),
    ] {
        w.insert(name, cells(&|_, _| v)).unwrap();
    }
    w.insert(
        "climate",
        Layer::Value(Box::new(Climate {
            params: ClimateParams::default(),
            fields: None,
        })),
    )
    .unwrap();
    w
}

/// The first fixed cell that the receiver chain from `start` reaches, `None` on a cycle.
fn drains_to(receivers: &[u32], fixed: &[bool], start: usize) -> Option<usize> {
    let mut at = start;
    for _ in 0..=receivers.len() {
        if fixed[at] {
            return Some(at);
        }
        at = to_usize(receivers[at]);
    }
    None
}

/// Every fixed cell is still at 0 m.
fn assert_base_level(w: &World, after: &str) {
    let height = w.f64("height").unwrap();
    let fixed = w.mask("fixed").unwrap();
    for i in 0..N * N {
        if fixed.as_slice()[i] {
            assert!(
                height.as_slice()[i].abs() == 0.0,
                "fixed cell {i} is {} m after {after}",
                height.as_slice()[i]
            );
        }
    }
}

#[test]
fn a_fixed_hole_is_an_outlet_of_every_solver() {
    let mut w = dome_world();
    let sequence = [
        "uplift",
        "route_steepest",
        "resolve_sinks",
        "partition_flow",
        "fluvial",
        "hillslope",
        "slope_limit",
    ];
    for _step in 0..2 {
        for id in sequence {
            let extra = match id {
                "fluvial" => "m = 0.5\ng = 1.0\n",
                "partition_flow" => "exponent = \"steepest\"\n",
                _ => "",
            };
            let toml = format!("[[process]]\nid = \"{id}\"\n{extra}");
            evolve(&mut w, &processes(&toml), 1, 1e4, 1).unwrap();
            assert_base_level(&w, id);
        }
    }

    let fixed = w.mask("fixed").unwrap().as_slice().to_vec();
    let receivers = w.u32("receivers").unwrap().as_slice().to_vec();
    let (mut into_hole, mut into_south) = (0, 0);
    for i in (0..N * N).filter(|&i| !fixed[i]) {
        let end = drains_to(&receivers, &fixed, i);
        let Some(end) = end else {
            panic!("the chain from cell {i} never reaches a fixed cell");
        };
        if in_hole(end / N, end % N) {
            into_hole += 1;
        } else {
            into_south += 1;
        }
    }
    assert!(into_hole > 0, "no chain ends in the hole");
    assert!(into_south > 0, "no chain ends in the south row");

    let listed = outlets(w.f64("height").unwrap(), w.mask("fixed").unwrap());
    for i in (0..N * N).filter(|&i| in_hole(i / N, i % N)) {
        assert!(listed.contains(&i), "hole cell {i} is not an outlet");
    }
}
