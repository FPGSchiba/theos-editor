//! Which cells a least-cost path reaches from the entries, and the entries' paths towards the
//! site (spec P29 §5.6), routed as the main streets are (`route`).

use std::collections::{BTreeMap, BTreeSet};

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::geometry::lattice::LatticeError;
use crate::kernels::paths::path_to;
use crate::stages::settlement::route::{self, cell_of, road_class};
use crate::stages::settlement::values::{Entry, Site};
use crate::stages::terrain::roads::{RoadClass, Router, StepCost};
use crate::world::MapFrame;

/// Why the reach could not be computed.
#[derive(Debug, thiserror::Error)]
pub(super) enum ReachError {
    /// A search failed or was cancelled.
    #[error(transparent)]
    Kernel(#[from] KernelError),
    /// A frame beyond the lattice.
    #[error(transparent)]
    Lattice(#[from] LatticeError),
    /// An entry's road class is none of P08's; the message names the entry.
    #[error("{0}")]
    Class(String),
}

/// The reach of a window.
pub(super) struct Reach {
    /// Whether a least-cost path reaches each cell.
    pub reached: Grid<bool>,
    /// The cells of the entries' least-cost paths to the reached cell nearest the site.
    pub paths: Grid<bool>,
}

/// The cells a least-cost path reaches from at least one entry (from the site's cell when there
/// is no entry), each entry routed with its road class (`route::road_class`), and each entry's
/// least-cost path to the reached cell nearest the site point (ties to the lower index).
/// Routing costs are symmetric here (no vegetation, no fords, flow direction 0), so a path from
/// that cell to an entry is the entry's path to it. One search per road class present.
///
/// # Errors
/// [`ReachError`] when a search fails or is cancelled, the frame lies beyond the lattice, or an
/// entry's road class is unknown.
pub(super) fn reach(
    cost: &StepCost<'_>,
    frame: &MapFrame,
    entries: &[Entry],
    site: &Site,
    bridge_max_m: f64,
    cancel: &dyn Fn() -> bool,
) -> Result<Reach, ReachError> {
    let mut sources: BTreeMap<RoadClass, Vec<usize>> = BTreeMap::new();
    for (i, entry) in entries.iter().enumerate() {
        let class = road_class(&entry.class)
            .ok_or_else(|| ReachError::Class(route::unknown_class(i, entry)))?;
        if let Some(start) = route::start(entry, cost, frame, bridge_max_m)? {
            sources.entry(class).or_default().push(start.cell);
        }
    }
    let site_cell = cell_of(frame, site.at);
    if entries.is_empty() && !cost.is_water(site_cell) {
        sources.insert(RoadClass::Main, vec![site_cell]);
    }
    let mut reach = Reach {
        reached: Grid::filled(frame.rows, frame.cols, false),
        paths: Grid::filled(frame.rows, frame.cols, false),
    };
    let roads = Grid::filled(frame.rows, frame.cols, 0_u8);
    let built = BTreeSet::new();
    let router = Router {
        cost,
        roads: &roads,
        built: &built,
    };
    for (&class, cells) in &sources {
        let tree = router.tree(cells, class, cancel)?;
        for (r, d) in reach.reached.as_mut_slice().iter_mut().zip(&tree.dist) {
            *r |= d.is_finite();
        }
    }
    if entries.is_empty() {
        return Ok(reach);
    }
    let [sx, sy] = crate::kernels::geometry::lattice::point_m(site.at);
    let nearest = reach
        .reached
        .as_slice()
        .iter()
        .enumerate()
        .filter(|&(_, &r)| r)
        .map(|(i, _)| {
            let [x, y] = frame.index_centre_m(i);
            (libm::hypot(x - sx, y - sy), i)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    if let Some((_, target)) = nearest {
        for (&class, cells) in &sources {
            let back = router.tree(&[target], class, cancel)?;
            let paths = reach.paths.as_mut_slice();
            for &source in cells {
                for cell in path_to(&back, source).unwrap_or_default() {
                    paths[cell] = true;
                }
            }
        }
    }
    Ok(reach)
}
