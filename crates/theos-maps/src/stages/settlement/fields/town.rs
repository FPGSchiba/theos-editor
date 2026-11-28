//! The town's own cells: gardens, yards, open ground and the plaza.

use crate::grid::Grid;
use crate::kernels::geometry::raster::cells_of;
use crate::stages::settlement::values::{Parcel, ParcelUse};
use crate::world::MapFrame;

/// The code of a parcel use in the `fields` legend; house and landmark plots are 0, what stands
/// on them being the buildings and their yards.
fn code(use_: ParcelUse) -> u8 {
    match use_ {
        ParcelUse::Garden => 4,
        ParcelUse::Yard => 5,
        ParcelUse::Open => 6,
        ParcelUse::Plaza => 7,
        ParcelUse::House | ParcelUse::Landmark => 0,
    }
}

/// The `fields` grid with the cells of the parcels' uses set, for the cells `free` accepts (a
/// cell on the border of two parcels keeps the first one's code), and the mask of every cell
/// any parcel covers, the house and landmark plots too.
pub(super) fn paint(
    frame: &MapFrame,
    parcels: &[Parcel],
    free: impl Fn(usize) -> bool,
) -> (Grid<u8>, Grid<bool>) {
    let mut grid = Grid::filled(frame.rows, frame.cols, 0_u8);
    let mut covered = Grid::filled(frame.rows, frame.cols, false);
    for parcel in parcels {
        let value = code(parcel.use_);
        for i in cells_of(&parcel.polygon, frame) {
            covered.as_mut_slice()[i] = true;
            if value != 0 && grid.as_slice()[i] == 0 && free(i) {
                grid.as_mut_slice()[i] = value;
            }
        }
    }
    (grid, covered)
}
