//! The walking graph: the time of a step over the terrain, and the search from or to cells.

use std::collections::BTreeMap;

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::num::{to_f64, to_usize};
use crate::kernels::paths::{Directions, PathTree, shortest_paths};
use crate::kernels::walk::{Direction, WalkModel, tobler_ms};
use crate::stages::terrain::roads::{RoadNetwork, between};
use crate::world::MapFrame;

/// The terrain and roads a walk crosses.
pub(crate) struct Walk<'a> {
    height: &'a Grid<f64>,
    /// Stream and big-river cells.
    wet: Vec<bool>,
    lake: &'a Grid<bool>,
    /// The cells no step enters or passes, when the map has a hole or an outline.
    void: Option<&'a Grid<bool>>,
    /// The cells some road passes (bridge banks included).
    on_road: Vec<bool>,
    /// The bridges as extra edges `(to, seconds)` out of each bank, both ways.
    bridges: BTreeMap<usize, Vec<(usize, f64)>>,
    model: &'a WalkModel,
    frame: MapFrame,
}

impl<'a> Walk<'a> {
    /// The walk over the layers, with the roads of `network` when there is one.
    pub(crate) fn new(
        height: &'a Grid<f64>,
        water: [&Grid<bool>; 2],
        lake: &'a Grid<bool>,
        void: Option<&'a Grid<bool>>,
        network: Option<&RoadNetwork>,
        model: &'a WalkModel,
        frame: MapFrame,
    ) -> Self {
        let [river, big_river] = water;
        let wet = river
            .as_slice()
            .iter()
            .zip(big_river.as_slice())
            .map(|(&a, &b)| a || b)
            .collect();
        let mut walk = Self {
            height,
            wet,
            lake,
            void,
            on_road: vec![false; height.len()],
            bridges: BTreeMap::new(),
            model,
            frame,
        };
        for road in network.map_or(&[][..], |n| n.roads.as_slice()) {
            for &c in &road.cells {
                if let Some(on) = walk.on_road.get_mut(to_usize(c)) {
                    *on = true;
                }
            }
            for &(a, b) in &road.bridges {
                let (a, b) = (to_usize(a), to_usize(b));
                let seconds = walk.length_m(a, b) / walk.model.speed_ms(tobler_ms(0.0), true);
                walk.bridges.entry(a).or_default().push((b, seconds));
                walk.bridges.entry(b).or_default().push((a, seconds));
            }
        }
        walk
    }

    /// The distance between the centres of two cells, m.
    fn length_m(&self, a: usize, b: usize) -> f64 {
        self.frame.distance_m(a, b)
    }

    /// The cells the step from `a` to `b` crosses between its ends (see [`between`]).
    fn passed(&self, a: usize, b: usize) -> [Option<usize>; 2] {
        let (ra, ca) = self.height.cell(a);
        let (rb, cb) = self.height.cell(b);
        let signed = |i: usize| isize::try_from(i).unwrap_or(0);
        let offset = (signed(rb) - signed(ra), signed(cb) - signed(ca));
        between(self.height, a, offset)
    }

    /// Whether `cell` is void: no step enters or passes it.
    fn is_void(&self, cell: usize) -> bool {
        self.void.is_some_and(|v| v.as_slice()[cell])
    }

    /// The seconds of the step from `a` to `b`: its length over the speed, plus a ford for each
    /// stream or big-river cell it passes after its first cell (the cells between its ends, then
    /// `b`), and a lake penalty for a step that passes or ends in a lake cell.
    fn seconds(&self, a: usize, b: usize) -> f64 {
        let length = self.length_m(a, b);
        let heights = self.height.as_slice();
        let tobler = tobler_ms((heights[b] - heights[a]) / length);
        let speed = self
            .model
            .speed_ms(tobler, self.on_road[a] && self.on_road[b]);
        let mut time = length / speed;
        let passed = self.passed(a, b);
        let fords = passed
            .iter()
            .flatten()
            .chain([&b])
            .filter(|&&c| self.wet[c])
            .count();
        time += self.model.ford_penalty_s * to_f64(fords);
        let lake = self.lake.as_slice();
        if lake[a] || lake[b] || passed.iter().flatten().any(|&c| lake[c]) {
            time += self.model.lake_penalty_s;
        }
        time
    }

    /// The step from `a` to `b` in seconds, `None` when it starts, ends or passes in a void cell.
    fn step(&self, a: usize, b: usize) -> Option<f64> {
        let blocked = self.is_void(a)
            || self.is_void(b)
            || self.passed(a, b).iter().flatten().any(|&c| self.is_void(c));
        (!blocked).then(|| self.seconds(a, b))
    }

    /// Seconds from the nearest of `cells` to every cell (`FromSources`) or from every cell to the
    /// nearest of `cells` (`ToTargets`). A void cell is never reached, nor does it count as one of
    /// `cells`.
    pub(crate) fn tree(
        &self,
        cells: &[usize],
        direction: Direction,
        cancel: &dyn Fn() -> bool,
    ) -> Result<PathTree, KernelError> {
        let cells: Vec<usize> = cells
            .iter()
            .copied()
            .filter(|&c| !self.is_void(c))
            .collect();
        let mut step = |a: usize, b: usize| match direction {
            Direction::FromSources => self.step(a, b),
            Direction::ToTargets => self.step(b, a),
        };
        // The kernel takes a list; an empty one does not allocate, so only bank cells clone.
        let mut extra = |a: usize| self.bridges.get(&a).map_or_else(Vec::new, Clone::clone);
        shortest_paths(
            self.height.rows(),
            self.height.cols(),
            &cells,
            Directions::Sixteen,
            &mut step,
            &mut extra,
            cancel,
        )
    }
}

#[cfg(test)]
mod tests;
