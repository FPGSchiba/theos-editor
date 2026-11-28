//! The ring search against an exhaustive search of every simple closed loop round the centre on
//! small synthetic grids with random costs, rivers and lakes.

use super::{RingCost, least_cost_ring};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, Polygon, snap};
use crate::kernels::geometry::predicates::{Containment, contains};
use crate::rng::SplitMix64;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::values::Zone;
use crate::stages::settlement::wall::WallParams;
use crate::stages::settlement::wall::checks::simple;
use crate::stages::settlement::zone::ZoneArea;
use crate::world::MapFrame;

const N: usize = 9;

fn lattice_centre(frame: &MapFrame, i: usize) -> Point {
    let [x, y] = frame.index_centre_m(i);
    Point::new(snap(x).unwrap(), snap(y).unwrap())
}

/// The cost of the closed loop `cells`.
fn loop_cost(cost: &RingCost<'_>, cells: &[usize]) -> f64 {
    (0..cells.len())
        .map(|k| cost.step(cells[k], cells[(k + 1) % cells.len()]).unwrap())
        .sum()
}

/// Whether the loop's polygon through the cell centres is simple and holds `centre`.
fn goes_round(frame: &MapFrame, cells: &[usize], centre: Point) -> bool {
    let ring: Vec<Point> = cells.iter().map(|&i| lattice_centre(frame, i)).collect();
    simple(&ring)
        && contains(
            &Polygon {
                outer: ring,
                holes: Vec::new(),
            },
            centre,
        ) == Containment::Inside
}

/// The cheapest simple loop round `centre` that costs at most `bound`, by depth-first search
/// from each cell over cells after it (branch and bound).
struct Brute<'a> {
    cost: &'a RingCost<'a>,
    frame: MapFrame,
    centre: Point,
    best: f64,
    found: Option<Vec<usize>>,
}

impl Brute<'_> {
    fn search(&mut self, path: &mut Vec<usize>, seen: &mut [bool], spent: f64) {
        let (Some(&start), Some(&at)) = (path.first(), path.last()) else {
            return;
        };
        let (r, c) = (at / N, at % N);
        for (dr, dc) in crate::grid::D8 {
            let (Some(nr), Some(nc)) = (r.checked_add_signed(dr), c.checked_add_signed(dc)) else {
                continue;
            };
            if nr >= N || nc >= N {
                continue;
            }
            let next = nr * N + nc;
            let Some(step) = self.cost.step(at, next) else {
                continue;
            };
            let total = spent + step;
            if total > self.best {
                continue;
            }
            if next == start {
                if path.len() >= 3 && goes_round(&self.frame, path, self.centre) {
                    self.best = total;
                    self.found = Some(path.clone());
                }
            } else if next > start && !seen[next] {
                seen[next] = true;
                path.push(next);
                self.search(path, seen, total);
                path.pop();
                seen[next] = false;
            }
        }
    }
}

#[test]
fn the_ring_is_the_cheapest_simple_loop_round_the_centre() {
    let frame = MapFrame {
        rows: N,
        cols: N,
        cell_m: 1.0,
    };
    let centre = lattice_centre(&frame, 4 * N + 4);
    let zone = Zone {
        name: "wall".to_owned(),
        inner_m: 1.5,
        outer_m: Some(3.6),
    };
    let area = ZoneArea::ring(&zone, centre);
    let params = WallParams {
        high_ground_w: 5.0,
        slope_w: 0.0,
        river_cost: 3.0,
        street_w: 4.0,
        ..WallParams::default()
    };
    let mut rings = 0;
    for seed in 1..=12_u64 {
        let mut random = SplitMix64::new(seed);
        let mut unit = || {
            crate::kernels::num::to_f64(usize::try_from(random.next() >> 40).unwrap())
                / crate::kernels::num::to_f64(1 << 24)
        };
        let height = Grid::from_vec(N, N, (0..N * N).map(|_| 10.0 * unit()).collect()).unwrap();
        let water = Grid::from_vec(
            N,
            N,
            (0..N * N)
                .map(|_| {
                    let u = unit();
                    match u {
                        _ if u < 0.04 => 3,
                        _ if u < 0.16 => 1,
                        _ => 0,
                    }
                })
                .collect(),
        )
        .unwrap();
        // Every other grid has a main street across it, so the street term is searched too.
        let mut graph = StreetGraph::new();
        if seed % 2 == 0 {
            graph
                .add_line(
                    &[Point::new(8, 72), Point::new(136, 8)],
                    StreetClass::MainStreet,
                    4.0,
                    false,
                    "main_streets",
                    None,
                )
                .unwrap();
        }
        let cost = RingCost::new(&frame, &area, &height, &water, &graph, &params);
        let ring = least_cost_ring(&cost, 4 * N + 4, &|| false).unwrap();
        let mut brute = Brute {
            cost: &cost,
            frame,
            centre,
            best: f64::INFINITY,
            found: None,
        };
        if let Some(cells) = &ring {
            assert!(goes_round(&frame, cells, centre), "seed {seed}: {cells:?}");
            brute.best = loop_cost(&cost, cells) + 1e-9;
        }
        for start in 0..N * N {
            let mut seen = vec![false; N * N];
            seen[start] = true;
            brute.search(&mut vec![start], &mut seen, 0.0);
        }
        match (&ring, &brute.found) {
            (Some(cells), Some(best)) => {
                rings += 1;
                let (ours, theirs) = (loop_cost(&cost, cells), loop_cost(&cost, best));
                assert!(
                    (ours - theirs).abs() < 1e-9,
                    "seed {seed}: ring costs {ours}, a loop costs {theirs}: {best:?}"
                );
            }
            (None, None) => {}
            (ring, found) => panic!("seed {seed}: ring {ring:?}, exhaustive {found:?}"),
        }
    }
    assert!(rings >= 8, "only {rings} of 12 grids have a ring");
}
