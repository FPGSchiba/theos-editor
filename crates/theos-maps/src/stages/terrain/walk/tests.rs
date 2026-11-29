//! Tests of the walk over a ramp and past void.

use super::Walk;
use crate::grid::Grid;
use crate::kernels::walk::{Direction, WalkModel};
use crate::world::MapFrame;

fn frame(rows: usize, cols: usize) -> MapFrame {
    MapFrame {
        rows,
        cols,
        cell_m: 100.0,
    }
}

fn no_cancel() -> bool {
    false
}

#[test]
fn the_walk_to_a_target_is_the_reversed_walk() {
    let ramp = Grid::from_vec(1, 9, (0..9).map(|c| 50.0 * f64::from(c)).collect()).unwrap();
    let dry = Grid::filled(1, 9, false);
    let model = WalkModel::default();
    let walk = Walk::new(&ramp, [&dry, &dry], &dry, None, None, &model, frame(1, 9));
    let up = walk.tree(&[0], Direction::FromSources, &no_cancel).unwrap();
    let to = walk.tree(&[8], Direction::ToTargets, &no_cancel).unwrap();
    let down = walk.tree(&[8], Direction::FromSources, &no_cancel).unwrap();
    let t_up = up.dist[8];
    assert!(t_up.is_finite() && t_up > 0.0);
    assert_eq!(to.dist[0].to_bits(), t_up.to_bits());
    assert!(
        (down.dist[0] - t_up).abs() > 1e-6,
        "{} {t_up}",
        down.dist[0]
    );
}

#[test]
fn the_walk_never_enters_void() {
    let height = Grid::filled(5, 5, 0.0);
    let dry = Grid::filled(5, 5, false);
    let barrier = Grid::from_vec(5, 5, (0..25).map(|i| i % 5 == 2).collect()).unwrap();
    let model = WalkModel::default();
    let walk = Walk::new(
        &height,
        [&dry, &dry],
        &dry,
        Some(&barrier),
        None,
        &model,
        frame(5, 5),
    );
    for direction in [Direction::FromSources, Direction::ToTargets] {
        let tree = walk.tree(&[0], direction, &no_cancel).unwrap();
        for (i, d) in tree.dist.iter().enumerate() {
            let (_, c) = height.cell(i);
            if c < 2 {
                assert!(d.is_finite(), "{direction:?} cell {i}");
            } else {
                assert!(d.is_infinite(), "{direction:?} cell {i} holds time {d}");
            }
        }
        // A source or target in void is never reached.
        let tree = walk.tree(&[2], direction, &no_cancel).unwrap();
        assert!(tree.dist.iter().all(|d| d.is_infinite()), "{direction:?}");
    }
}

#[test]
fn a_diagonal_between_two_void_cells_is_refused() {
    let height = Grid::filled(3, 3, 0.0);
    let dry = Grid::filled(3, 3, false);
    let corner = Grid::from_vec(3, 3, (0..9).map(|i| i == 1 || i == 3).collect()).unwrap();
    let model = WalkModel::default();
    let open = Walk::new(&height, [&dry, &dry], &dry, None, None, &model, frame(3, 3));
    let closed = Walk::new(
        &height,
        [&dry, &dry],
        &dry,
        Some(&corner),
        None,
        &model,
        frame(3, 3),
    );
    // Cell 0 and the centre 4 touch the void cells 1 and 3 at their corners.
    assert!(open.step(0, 4).is_some());
    assert_eq!(closed.step(0, 4), None);
    assert_eq!(closed.step(4, 0), None);
    // Entering a void cell is refused too.
    assert_eq!(closed.step(4, 1), None);
}
