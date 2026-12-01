//! The floor of a frame: the cells that are not void. Values in void cells carry no meaning
//! (spec §5.3), so every whole-frame statistic of a placing stage (a percentile, a largest value,
//! a normaliser) reads the floor through these helpers, and metrics, `travel` and the placing
//! stages share the one filter.

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::num::max;
use crate::kernels::stats::percentile;

/// The floor cells of a layer as `(index, value)`, in index order: every cell whose `void` flag
/// is not set; all cells when there is no `void` mask.
pub(crate) fn floor_cells<'a, T: Copy>(
    cells: &'a [T],
    void: Option<&'a [bool]>,
) -> impl Iterator<Item = (usize, T)> + 'a {
    cells
        .iter()
        .copied()
        .enumerate()
        .filter(move |&(i, _)| !void.is_some_and(|v| v[i]))
}

/// The values of a grid on floor cells, in index order. Without void cells these are all the
/// values of the grid, so a statistic over them is the statistic over the whole grid.
pub(crate) fn floor_values<T: Copy>(grid: &Grid<T>, void: &Grid<bool>) -> Vec<T> {
    floor_cells(grid.as_slice(), Some(void.as_slice()))
        .map(|(_, v)| v)
        .collect()
}

/// The number of floor cells.
pub(crate) fn floor_count(void: &Grid<bool>) -> usize {
    void.as_slice().iter().filter(|&&v| !v).count()
}

/// The `q`th percentile (numpy's `linear` method) of a grid's floor values.
///
/// # Errors
/// [`KernelError::Empty`] when no cell is floor.
pub(crate) fn floor_percentile(
    grid: &Grid<f64>,
    void: &Grid<bool>,
    q: f64,
) -> Result<f64, KernelError> {
    percentile(&floor_values(grid, void), q)
}

/// The largest floor value of a grid; negative infinity when no cell is floor.
pub(crate) fn floor_max(grid: &Grid<f64>, void: &Grid<bool>) -> f64 {
    floor_cells(grid.as_slice(), Some(void.as_slice()))
        .fold(f64::NEG_INFINITY, |m, (_, v)| max(m, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_values_skip_void_cells_in_index_order() {
        let mut grid = Grid::filled(2, 3, 0.0);
        for (i, v) in grid.as_mut_slice().iter_mut().enumerate() {
            *v = f64::from(u8::try_from(i).unwrap());
        }
        let mut void = Grid::filled(2, 3, false);
        void.as_mut_slice()[1] = true;
        void.as_mut_slice()[4] = true;
        assert_eq!(floor_values(&grid, &void), [0.0, 2.0, 3.0, 5.0]);
        assert_eq!(floor_count(&void), 4);
    }

    #[test]
    fn without_void_the_floor_values_are_all_values_in_order() {
        let mut grid = Grid::filled(3, 3, 0.0);
        for (i, v) in grid.as_mut_slice().iter_mut().enumerate() {
            *v = f64::from(u8::try_from(i * 7 % 5).unwrap());
        }
        let void = Grid::filled(3, 3, false);
        assert_eq!(floor_values(&grid, &void), grid.as_slice());
        assert_eq!(floor_count(&void), 9);
        let all: Vec<_> = floor_cells(grid.as_slice(), None).collect();
        assert_eq!(all.len(), 9);
    }

    /// A 4 x 4 floor 10..=25 and a void strip of the same size below it, holding `fill`.
    fn floor_with_void(fill: f64) -> (Grid<f64>, Grid<bool>) {
        let mut grid = Grid::filled(8, 4, fill);
        let mut void = Grid::filled(8, 4, true);
        for i in 0..16 {
            grid.as_mut_slice()[i] = 10.0 + f64::from(u8::try_from(i).unwrap());
            void.as_mut_slice()[i] = false;
        }
        (grid, void)
    }

    #[test]
    fn a_large_low_or_high_void_area_changes_no_floor_statistic() {
        let none = Grid::filled(4, 4, false);
        let floor = Grid::from_vec(4, 4, (10..26).map(f64::from).collect()).unwrap();
        for fill in [-1000.0, 5000.0] {
            let (grid, void) = floor_with_void(fill);
            for q in [55.0, 70.0, 75.0, 99.0] {
                assert_eq!(
                    floor_percentile(&grid, &void, q).unwrap(),
                    floor_percentile(&floor, &none, q).unwrap(),
                    "q {q} fill {fill}"
                );
            }
            assert_eq!(floor_max(&grid, &void), 25.0);
        }
    }
}
