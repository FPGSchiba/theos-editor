//! The playability core (spec §5.9, P30 spec §5.10): the checks that prove an interior playable
//! (CE-80.2), across its levels (CE-79.2), its metrics and its critical route.
//!
//! Every check and every distance runs on the *free floor*, `walkable` minus `cover`, of each
//! level. Findings are data: [`analyse`] collects all of them, and the stage fails the run when
//! there is one. What only levels have (links, checks 6 and 7, the level metrics) lives in
//! [`super::playability_links`].

use std::any::Any;

use serde::{Deserialize, Serialize};

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::labels::{Connectivity, labels};
use crate::kernels::mst::UnionFind;
use crate::kernels::paths::{Directions, PathTree, shortest_paths};
use crate::rooms::measure::{articulation_points, cycles, dead_end_pct};
use crate::rooms::solve::{Unsolvable, critical_route, fixed_point, solvable, unsafe_drops};
use crate::rooms::{GraphError, KeyId, Passage, Role, RoomGraph, RoomId};
use crate::stages::interior::cover_core::longest_sightline_cells;
use crate::stages::interior::crossings::Crossing;
use crate::stages::interior::links::{is_link, level_of};
use crate::stages::interior::playability_links::{
    LevelMetrics, level_metrics, link_mismatch, read_back, upward_drop,
};
use crate::stages::interior::playability_route::{Step, Stretch, assemble};
use crate::stages::interior::space_core::{Door, SpaceOut};
use crate::world::{ValueType, WorldValue};

/// The check a finding comes from; written in snake case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// A room of the graph has no cell in `rooms` (check 1).
    UncarvedRoom,
    /// The free floor is not one piece, or a room lies outside the start's piece (check 2).
    Disconnected,
    /// The lock-and-key fixed point does not reach a room (check 3).
    UnreachableRoom,
    /// A drop can strand the party out of the goal's reach (check 4).
    UnsafeDrop,
    /// A connection has no door of its rooms, or a door names no connection (check 5).
    DoorMismatch,
    /// A link has no cells at the same place on both levels, or a link cell belongs to no link
    /// (check 6, P30).
    LinkMismatch,
    /// A drop between levels starts on the lower one (check 7, P30).
    UpwardDrop,
}

impl Code {
    /// The code in snake case, as it starts a finding's message.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UncarvedRoom => "uncarved_room",
            Self::Disconnected => "disconnected",
            Self::UnreachableRoom => "unreachable_room",
            Self::UnsafeDrop => "unsafe_drop",
            Self::DoorMismatch => "door_mismatch",
            Self::LinkMismatch => "link_mismatch",
            Self::UpwardDrop => "upward_drop",
        }
    }
}

/// The message of a room graph that `RoomGraph::validate` refuses: an upward drop starts with
/// the code of check 7 (`upward_drop`), so the refusal names the check `playability` would fail;
/// every other refusal is the error's own text.
#[must_use]
pub fn graph_refusal(e: &GraphError) -> String {
    match e {
        GraphError::DropUpward { .. } => format!("{}: {e}", Code::UpwardDrop.as_str()),
        _ => e.to_string(),
    }
}

/// The `analysis` world value: the metrics of §5.9, the critical route and the findings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    /// The number of rooms.
    pub rooms: f64,
    /// The number of connections.
    pub connections: f64,
    /// The number of independent cycles of the graph.
    pub cycles: f64,
    /// The number of locked passages.
    pub locks: f64,
    /// The number of drops.
    pub one_way: f64,
    /// The number of articulation points of the graph.
    pub chokepoints: f64,
    /// The share of rooms with one connection, in percent.
    pub dead_end_pct: f64,
    /// Walkable cells over envelope cells, in percent.
    pub footprint_used_pct: f64,
    /// Cells of rooms on two or more lattice cells over walkable cells, in percent.
    pub hall_share_pct: f64,
    /// The length of the critical route in metres; 0 when there is none.
    pub critical_path_m: f64,
    /// The longest straight run of free floor, in metres.
    pub longest_sightline_m: f64,
    /// The distance from the start's centre to the nearest exit room's centre: on the free floor
    /// without levels, along the room graph with the critical route's leg lengths with levels;
    /// absent when the graph has no exit room or none is reached.
    pub start_to_exit_min_m: Option<f64>,
    /// The distance from the goal's centre to the nearest exit room's centre, measured as
    /// `start_to_exit_min_m`; absent when the graph has no exit room or none is reached.
    pub goal_to_exit_min_m: Option<f64>,
    /// The rooms of the critical route from start to goal, revisits included; empty when the
    /// goal cannot be reached.
    pub route: Vec<RoomId>,
    /// The route as raster `(row, col)` points: the start's centre, then per connection crossed
    /// its door's centre (for a link: the link cell nearest each room's centre) and the next
    /// room's centre, ending at the goal's centre. Its legs are the ones `critical_path_m`
    /// measures (centre -> door -> centre, spec §5.9).
    pub route_points: Vec<(u32, u32)>,
    /// The route cut into stretches on one level, in walking order (P30 spec §5.11); empty
    /// without levels, so a one-level analysis keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub route_stretches: Vec<Stretch>,
    /// The failed checks, each with a message that starts with its code.
    pub findings: Vec<(Code, String)>,
    /// The metrics of a map with levels (P30 spec §5.10); absent without levels, so a one-level
    /// analysis keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<LevelMetrics>,
}

impl WorldValue for Analysis {
    fn type_name(&self) -> &'static str {
        Self::NAME
    }
    fn canonical_json(&self) -> Result<serde_json::Value, theos_map_format::FormatError> {
        theos_map_format::json::to_checked_value(self)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl ValueType for Analysis {
    const NAME: &'static str = "analysis";
}

/// One level of the interior as the analysis reads it; index `i` of the floors is level `i`
/// (bottom 0), a map without levels has one.
#[derive(Debug, Clone, Copy)]
pub struct Floor<'a> {
    /// The level's id, for messages; empty on a map without levels.
    pub id: &'a str,
    /// The rasters and doors `space` wrote on the level.
    pub space: &'a SpaceOut,
    /// The level's cover.
    pub cover: &'a Grid<bool>,
    /// The level's envelope.
    pub envelope: &'a Grid<bool>,
    /// The level's elevation in metres.
    pub elevation_m: f64,
}

impl Floor<'_> {
    /// The free floor: `walkable` minus `cover`.
    fn free(&self) -> Grid<bool> {
        let mut free = self.space.walkable.clone();
        for (f, &c) in free.as_mut_slice().iter_mut().zip(self.cover.as_slice()) {
            *f &= !c;
        }
        free
    }
}

/// Analyses an interior (spec §5.9, P30 spec §5.10): runs the seven checks over every level,
/// measures it and finds its critical route.
///
/// `floors` are the levels, bottom first. `cell_m` is the size of a raster cell in metres.
/// `frame_cells` is the frame in raster cells, `(rows, cols)`, the size of every raster given.
/// `with_levels` adds the level metrics (a map with levels). The checks run in the order of
/// [`Code`]; every failure becomes a finding.
///
/// # Errors
/// [`KernelError`] when a raster search fails (a frame too large for the path kernel).
pub fn analyse(
    g: &RoomGraph,
    floors: &[Floor<'_>],
    cell_m: f64,
    frame_cells: (usize, usize),
    with_levels: bool,
) -> Result<Analysis, KernelError> {
    let free: Vec<Grid<bool>> = floors.iter().map(Floor::free).collect();
    let crossings = read_back(g, floors);
    let mut findings = Vec::new();
    let carved = carved_cells(g, floors);
    uncarved(&carved, &mut findings);
    disconnected(g, floors, &free, &carved, &crossings, &mut findings);
    unreachable(g, &mut findings);
    unsafe_drop(g, &mut findings);
    door_mismatch(g, floors, &mut findings);
    link_mismatch(g, floors, &crossings, &mut findings);
    upward_drop(g, &mut findings);

    let mut dist = Distances {
        free: &free,
        frame: frame_cells,
        cell_m,
        levels: (0..g.rooms.len()).map(|r| room_level(g, r)).collect(),
        centres: (0..g.rooms.len()).map(|r| centre(g, floors, r)).collect(),
        trees: vec![None; g.rooms.len()],
    };
    let critical = route(g, floors, &crossings, &mut dist)?;
    let start = role_room(g, Role::Start);
    let goal = role_room(g, Role::Goal);
    // Without levels P34's straight free-floor distance stays; with levels an exit may lie on
    // another level, so the distance follows the room graph.
    let (start_to_exit_min_m, goal_to_exit_min_m) = if with_levels {
        (
            to_exit_across(g, floors, &crossings, &mut dist, start)?,
            to_exit_across(g, floors, &crossings, &mut dist, goal)?,
        )
    } else {
        (to_exit(g, &mut dist, start)?, to_exit(g, &mut dist, goal)?)
    };

    let set = |grid: &Grid<bool>| grid.as_slice().iter().filter(|&&b| b).count();
    let walkable: usize = floors.iter().map(|f| set(&f.space.walkable)).sum();
    let envelope_cells: usize = floors.iter().map(|f| set(f.envelope)).sum();
    let hall_cells: usize = carved
        .iter()
        .enumerate()
        .filter(|&(i, _)| g.rooms[i].cells.len() >= 2)
        .map(|(_, &n)| n)
        .sum();
    let sightline = free.iter().map(longest_sightline_cells).max().unwrap_or(0);
    let count_of =
        |pred: fn(&Passage) -> bool| count(g.connections.iter().filter(|c| pred(&c.kind)).count());
    Ok(Analysis {
        rooms: count(g.rooms.len()),
        connections: count(g.connections.len()),
        cycles: count(cycles(g)),
        locks: count_of(|p| matches!(p, Passage::Locked(_))),
        one_way: count_of(|p| matches!(p, Passage::Drop { .. })),
        chokepoints: count(articulation_points(g).len()),
        dead_end_pct: dead_end_pct(g),
        footprint_used_pct: pct(walkable, envelope_cells),
        hall_share_pct: pct(hall_cells, walkable),
        critical_path_m: critical.length_m,
        longest_sightline_m: f64::from(sightline) * cell_m,
        start_to_exit_min_m,
        goal_to_exit_min_m,
        route: critical.rooms,
        route_points: critical.points,
        route_stretches: if with_levels {
            critical.stretches
        } else {
            Vec::new()
        },
        findings,
        levels: with_levels.then(|| level_metrics(g)),
    })
}

/// A finding with its code in front of the message.
pub(super) fn finding(code: Code, message: &str) -> (Code, String) {
    (code, format!("{}: {message}", code.as_str()))
}

/// The name of room index `i` as features write it: `room-<i + 1>`.
pub(super) fn room_name(i: usize) -> String {
    format!("room-{}", i + 1)
}

/// The name of the door of connection index `i`: `door-<i + 1>`.
pub(super) fn door_name(i: usize) -> String {
    format!("door-{}", i + 1)
}

/// A count as a metric.
fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// `100 * part / whole`, 0 for an empty whole.
fn pct(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        count(part) * 100.0 / count(whole)
    }
}

/// The first room with `role`.
fn role_room(g: &RoomGraph, role: Role) -> Option<usize> {
    g.rooms.iter().position(|r| r.role == role)
}

/// The level index of room `r` (0 for a room without cells).
fn room_level(g: &RoomGraph, r: usize) -> usize {
    RoomId::try_from(r)
        .ok()
        .and_then(|id| level_of(g, id))
        .map_or(0, usize::from)
}

/// The centre of room `r` on its level's floor; `None` when the level has no floor.
fn centre(g: &RoomGraph, floors: &[Floor<'_>], r: usize) -> Option<(u32, u32)> {
    floors
        .get(room_level(g, r))
        .and_then(|f| f.space.centres.get(r).copied())
}

/// Per room, its number of cells in the `rooms` raster of its own level.
fn carved_cells(g: &RoomGraph, floors: &[Floor<'_>]) -> Vec<usize> {
    let mut n = vec![0; g.rooms.len()];
    for (level, floor) in floors.iter().enumerate() {
        for &v in floor.space.rooms.as_slice() {
            if let Some(k) = v.checked_sub(1).and_then(|k| usize::try_from(k).ok())
                && k < n.len()
                && room_level(g, k) == level
            {
                n[k] += 1;
            }
        }
    }
    n
}

/// Check 1: every room has cells in `rooms`.
fn uncarved(carved: &[usize], out: &mut Vec<(Code, String)>) {
    for (i, _) in carved.iter().enumerate().filter(|&(_, &n)| n == 0) {
        out.push(finding(
            Code::UncarvedRoom,
            &format!("{} has no cell", room_name(i)),
        ));
    }
}

/// The free floor of every level in pieces: per level its 4-connected labels, and the pieces of
/// all levels joined through the cells of every link and cross-level drop (P30 spec §5.10).
struct Pieces {
    /// Per level, the labels of its free floor (0 off the floor).
    labels: Vec<Grid<u32>>,
    /// Per level, its number of labels.
    counts: Vec<usize>,
    /// Per level, the index of its label 0 among all pieces.
    base: Vec<usize>,
    /// Per piece of every level, the root of its joined set.
    root: Vec<usize>,
}

impl Pieces {
    /// Labels every level's free floor and joins the pieces at the link cells.
    fn new(free: &[Grid<bool>], crossings: &[Crossing]) -> Self {
        let mut pieces = Self {
            labels: Vec::new(),
            counts: Vec::new(),
            base: Vec::new(),
            root: Vec::new(),
        };
        let mut total = 0;
        for f in free {
            let (lab, n) = labels(f, Connectivity::Four);
            let n = usize::try_from(n).unwrap_or(0);
            pieces.base.push(total);
            pieces.counts.push(n);
            pieces.labels.push(lab);
            total += n + 1;
        }
        let mut sets = UnionFind::new(total);
        for x in crossings {
            let (lo, hi) = (usize::from(x.lower.0), usize::from(x.upper.0));
            for &cell in &x.cells {
                if let (Some(a), Some(b)) = (pieces.piece(lo, cell), pieces.piece(hi, cell)) {
                    sets.union(a, b);
                }
            }
        }
        pieces.root = (0..total).map(|i| sets.find(i)).collect();
        pieces
    }

    /// The index among all pieces of the piece holding `cell` on `level`; `None` off the floor.
    fn piece(&self, level: usize, (r, c): (u32, u32)) -> Option<usize> {
        let (r, c) = (to_usize(r), to_usize(c));
        let lab = self.labels.get(level)?;
        let label = if r < lab.rows() && c < lab.cols() {
            lab.get(r, c)
        } else {
            0
        };
        let base = self.base.get(level)?;
        (label != 0).then(|| base + usize::try_from(label).unwrap_or(0))
    }

    /// The joined set holding `cell` on `level`; `None` off the floor.
    fn set(&self, level: usize, cell: (u32, u32)) -> Option<usize> {
        self.piece(level, cell)
            .and_then(|p| self.root.get(p).copied())
    }

    /// The number of joined sets of free floor over all levels.
    fn count(&self) -> usize {
        let mut roots: Vec<usize> = self
            .base
            .iter()
            .zip(&self.counts)
            .flat_map(|(&base, &n)| (1..=n).map(move |label| base + label))
            .filter_map(|p| self.root.get(p).copied())
            .collect();
        roots.sort_unstable();
        roots.dedup();
        roots.len()
    }
}

/// Check 2: the free floor of all levels, joined through the link cells, is one piece holding
/// every carved room's centre and cells. Names every carved room cut off from the start's piece;
/// when the floor is in pieces but every room is in the start's, names the doors outside it.
fn disconnected(
    g: &RoomGraph,
    floors: &[Floor<'_>],
    free: &[Grid<bool>],
    carved: &[usize],
    crossings: &[Crossing],
    out: &mut Vec<(Code, String)>,
) {
    let pieces = Pieces::new(free, crossings);
    let Some(start) = role_room(g, Role::Start) else {
        return;
    };
    let home = centre(g, floors, start).and_then(|c| pieces.set(room_level(g, start), c));
    let at_home =
        |level: usize, cell: (u32, u32)| home.is_some() && pieces.set(level, cell) == home;
    let mut cut: Vec<bool> = (0..g.rooms.len())
        .map(|i| !centre(g, floors, i).is_some_and(|c| at_home(room_level(g, i), c)))
        .collect();
    for (level, (floor, f)) in floors.iter().zip(free).enumerate() {
        let cols = floor.space.rooms.cols().max(1);
        for (i, (&v, &fr)) in floor
            .space
            .rooms
            .as_slice()
            .iter()
            .zip(f.as_slice())
            .enumerate()
        {
            let cell = (to_u32(i / cols), to_u32(i % cols));
            if let Some(slot) = v
                .checked_sub(1)
                .and_then(|k| usize::try_from(k).ok())
                .and_then(|k| cut.get_mut(k))
                && fr
                && !at_home(level, cell)
            {
                *slot = true;
            }
        }
    }
    let rooms: Vec<String> = (0..g.rooms.len())
        .filter(|&i| cut[i] && carved[i] > 0)
        .map(room_name)
        .collect();
    let from = room_name(start);
    let count = pieces.count();
    if !rooms.is_empty() {
        out.push(finding(
            Code::Disconnected,
            &format!("{} cut off from {from}", rooms.join(", ")),
        ));
    } else if count > 1 {
        let doors: Vec<String> = floors
            .iter()
            .enumerate()
            .flat_map(|(level, f)| f.space.doors.0.iter().map(move |d| (level, d)))
            .filter(|(level, d)| d.cells.iter().any(|&c| !at_home(*level, c)))
            .map(|(_, d)| door_name(d.connection))
            .collect();
        let what = if doors.is_empty() {
            format!("the floor is in {count} pieces")
        } else {
            format!("{} cut off from {from}", doors.join(", "))
        };
        out.push(finding(Code::Disconnected, &what));
    }
}

/// Check 3: the lock-and-key fixed point reaches every room. Each unreached room is named with
/// the keys of the locks on the frontier that are not held.
fn unreachable(g: &RoomGraph, out: &mut Vec<(Code, String)>) {
    let reach = fixed_point(g, true);
    let missing: Vec<KeyId> = match solvable(g) {
        Err(Unsolvable::UnreachableRoom { missing, .. }) => missing,
        _ => Vec::new(),
    };
    let why = if missing.is_empty() {
        "is not reached".to_owned()
    } else {
        let keys: Vec<String> = missing.iter().map(|&k| RoomGraph::key_name(k)).collect();
        format!("needs {}", keys.join(", "))
    };
    for (i, _) in reach.rooms.iter().enumerate().filter(|&(_, &r)| !r) {
        out.push(finding(
            Code::UnreachableRoom,
            &format!("{} {why}", room_name(i)),
        ));
    }
}

/// Check 4: no drop strands the party out of the goal's reach.
fn unsafe_drop(g: &RoomGraph, out: &mut Vec<(Code, String)>) {
    for i in unsafe_drops(g) {
        let c = g.connections[i];
        let Passage::Drop { from } = c.kind else {
            continue;
        };
        let to = if from == c.a { c.b } else { c.a };
        out.push(finding(
            Code::UnsafeDrop,
            &format!(
                "{} drops from {} into {}, where the goal is not reachable with the keys surely held (the start room's and the drop room's)",
                door_name(i),
                room_name(usize::from(from)),
                room_name(usize::from(to))
            ),
        ));
    }
}

/// The doors on the level of room `a`.
fn doors_of<'a>(g: &RoomGraph, floors: &'a [Floor<'_>], a: RoomId) -> &'a [Door] {
    floors
        .get(room_level(g, usize::from(a)))
        .map_or(&[], |f| f.space.doors.0.as_slice())
}

/// Check 5: every connection on one level has exactly one door of its two rooms on that level,
/// and every door names a connection on one level (a link has no door; check 6 covers it).
fn door_mismatch(g: &RoomGraph, floors: &[Floor<'_>], out: &mut Vec<(Code, String)>) {
    for (i, c) in g.connections.iter().enumerate() {
        if is_link(g, c.a, c.b) {
            continue;
        }
        let n = doors_of(g, floors, c.a)
            .iter()
            .filter(|d| d.connection == i && d.rooms == (c.a, c.b))
            .count();
        if n != 1 {
            out.push(finding(
                Code::DoorMismatch,
                &format!(
                    "{} between {} and {} has {n} matching doors",
                    door_name(i),
                    room_name(usize::from(c.a)),
                    room_name(usize::from(c.b))
                ),
            ));
        }
    }
    for d in floors.iter().flat_map(|f| f.space.doors.0.iter()) {
        match g.connections.get(d.connection) {
            None => out.push(finding(
                Code::DoorMismatch,
                &format!("{} names no connection", door_name(d.connection)),
            )),
            Some(c) if is_link(g, c.a, c.b) => out.push(finding(
                Code::DoorMismatch,
                &format!(
                    "{} names a link between levels, which has no door",
                    door_name(d.connection)
                ),
            )),
            Some(_) => {}
        }
    }
}

/// Free-floor distances from room centres, one search per room on its level, made when first
/// asked for.
struct Distances<'a> {
    /// The free floor of every level.
    free: &'a [Grid<bool>],
    /// The frame in raster cells, `(rows, cols)`.
    frame: (usize, usize),
    /// The size of a raster cell in metres.
    cell_m: f64,
    /// The level of every room.
    levels: Vec<usize>,
    /// The centre of every room on its level; `None` when the level has no floor.
    centres: Vec<Option<(u32, u32)>>,
    /// The search from each room's centre, once made.
    trees: Vec<Option<PathTree>>,
}

impl Distances<'_> {
    /// The distance in metres from `room`'s centre to `cell` on the free floor of `room`'s
    /// level; infinite when the cell is out of reach.
    fn metres(&mut self, room: usize, cell: (u32, u32)) -> Result<f64, KernelError> {
        let (rows, cols) = self.frame;
        let Some(free) = self
            .levels
            .get(room)
            .and_then(|&level| self.free.get(level))
        else {
            return Ok(f64::INFINITY);
        };
        if self.trees.get(room).is_some_and(Option::is_none) {
            let sources: Vec<usize> = self
                .centres
                .get(room)
                .copied()
                .flatten()
                .map(|(r, c)| to_usize(r) * cols + to_usize(c))
                .into_iter()
                .collect();
            let free = free.as_slice();
            let step = self.cell_m;
            let mut cost = |from: usize, to: usize| {
                let diagonal = from / cols != to / cols && from % cols != to % cols;
                let open = free.get(from).copied().unwrap_or(false)
                    && free.get(to).copied().unwrap_or(false);
                (open && !diagonal).then_some(step)
            };
            let tree = shortest_paths(
                rows,
                cols,
                &sources,
                Directions::Eight,
                &mut cost,
                &mut |_| Vec::new(),
                &|| false,
            )?;
            self.trees[room] = Some(tree);
        }
        let at = to_usize(cell.0) * cols + to_usize(cell.1);
        Ok(self
            .trees
            .get(room)
            .and_then(Option::as_ref)
            .and_then(|t| t.dist.get(at).copied())
            .unwrap_or(f64::INFINITY))
    }

    /// The cell of `cells` nearest `room`'s centre with its distance (the first such in the
    /// order given); `None` when no cell is reached.
    fn nearest(&mut self, room: usize, cells: &[(u32, u32)]) -> Result<Option<Hit>, KernelError> {
        let mut best: Option<Hit> = None;
        for &cell in cells {
            let d = self.metres(room, cell)?;
            if d.is_finite() && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, cell));
            }
        }
        Ok(best)
    }
}

/// A cell reached from a room's centre with its distance in metres.
type Hit = (f64, (u32, u32));

/// A critical route found by [`route`].
#[derive(Debug, Default)]
struct Route {
    /// The rooms, revisits included.
    rooms: Vec<RoomId>,
    /// The length in metres.
    length_m: f64,
    /// Every room centre on the route with the door centres between them.
    points: Vec<(u32, u32)>,
    /// The same route as stretches on one level.
    stretches: Vec<Stretch>,
}

/// How the route crosses a connection: through its door on one level, or by its link cells
/// with the height between two levels.
enum Way<'a> {
    /// A door between two rooms of one level.
    Door(&'a Door),
    /// A link or a cross-level drop: its cells and its vertical length in metres (0 for a
    /// drop).
    Link(&'a [(u32, u32)], f64),
}

/// The way across connection `i`, if the rasters hold one.
fn way<'a>(
    g: &RoomGraph,
    floors: &'a [Floor<'_>],
    crossings: &'a [Crossing],
    i: usize,
) -> Option<Way<'a>> {
    let c = g.connections.get(i)?;
    if let Some(x) = crossings.iter().find(|x| x.connection == i) {
        let elevation = |level: u8| {
            floors
                .get(usize::from(level))
                .map_or(0.0, |f| f.elevation_m)
        };
        let climb = match c.kind {
            Passage::Drop { .. } => 0.0,
            _ => (elevation(x.upper.0) - elevation(x.lower.0)).abs(),
        };
        return Some(Way::Link(&x.cells, climb));
    }
    doors_of(g, floors, c.a)
        .iter()
        .find(|d| d.connection == i)
        .map(Way::Door)
}

/// The length in metres of crossing connection `conn` from room `from` to its other room;
/// infinite when the rasters hold no way across or a leg is out of reach.
///
/// A door costs the free-floor path from `from`'s centre to the door's centre and on to the
/// other room's centre. A link costs the path from each room's centre to the link cell nearest
/// it on its own level, plus the height between the levels; the walk inside the patch between
/// those two cells counts 0 (the spec measures "to the patch"), and a drop's vertical part
/// counts 0 too (P30 spec §5.10).
fn leg(
    g: &RoomGraph,
    floors: &[Floor<'_>],
    crossings: &[Crossing],
    dist: &mut Distances<'_>,
    conn: usize,
    from: RoomId,
) -> Result<f64, KernelError> {
    let (Some(way), Some(joined)) = (way(g, floors, crossings, conn), g.connections.get(conn))
    else {
        return Ok(f64::INFINITY);
    };
    let to = if from == joined.a { joined.b } else { joined.a };
    let (from, to) = (usize::from(from), usize::from(to));
    match way {
        Way::Door(door) => Ok(dist.metres(from, door.centre)? + dist.metres(to, door.centre)?),
        Way::Link(cells, climb) => Ok(
            match (dist.nearest(from, cells)?, dist.nearest(to, cells)?) {
                (Some((here, _)), Some((there, _))) => here + there + climb,
                _ => f64::INFINITY,
            },
        ),
    }
}

/// The critical route: its rooms, its length in metres and its points. Empty with length 0
/// when the goal cannot be reached (or only over floor that is not connected). Each connection
/// crossed costs its [`leg`].
fn route(
    g: &RoomGraph,
    floors: &[Floor<'_>],
    crossings: &[Crossing],
    dist: &mut Distances<'_>,
) -> Result<Route, KernelError> {
    let mut failure = None;
    let mut len = |i: usize, from: RoomId| -> f64 {
        leg(g, floors, crossings, dist, i, from).unwrap_or_else(|e| {
            failure.get_or_insert(e);
            f64::INFINITY
        })
    };
    let found = critical_route(g, &mut len);
    if let Some(e) = failure {
        return Err(e);
    }
    let Some((rooms, total)) = found.filter(|(_, t)| t.is_finite()) else {
        return Ok(Route::default());
    };
    let centre_of = |dist: &Distances<'_>, r: RoomId| {
        dist.centres
            .get(usize::from(r))
            .copied()
            .flatten()
            .unwrap_or((0, 0))
    };
    let centres: Vec<(u32, u32)> = (0..g.rooms.len())
        .map(|r| centre_of(dist, RoomId::try_from(r).unwrap_or(RoomId::MAX)))
        .collect();
    let centre = |r: RoomId| centres.get(usize::from(r)).copied().unwrap_or((0, 0));
    let level = |r: RoomId| level_of(g, r).unwrap_or(0);
    let mut step = |from: RoomId, to: RoomId| -> Result<Step, KernelError> {
        let pair = (from.min(to), from.max(to));
        Ok(
            match g
                .connections
                .iter()
                .position(|c| (c.a, c.b) == pair)
                .and_then(|i| way(g, floors, crossings, i))
            {
                Some(Way::Door(d)) => Step::Door(d.centre),
                Some(Way::Link(cells, _)) => Step::Link(
                    dist.nearest(usize::from(from), cells)?.map(|(_, c)| c),
                    dist.nearest(usize::from(to), cells)?.map(|(_, c)| c),
                ),
                None => Step::Missing,
            },
        )
    };
    let built = assemble(&rooms, &level, &centre, &mut step)?;
    Ok(Route {
        rooms,
        length_m: total,
        points: built.points,
        stretches: built.stretches,
    })
}

/// The free-floor distance on a map without levels from `from`'s centre to the nearest exit
/// room's centre; `None` without a `from` room, without an exit room, or when no exit is
/// reached.
fn to_exit(
    g: &RoomGraph,
    dist: &mut Distances<'_>,
    from: Option<usize>,
) -> Result<Option<f64>, KernelError> {
    let Some(from) = from else {
        return Ok(None);
    };
    let exits: Vec<usize> = g
        .rooms
        .iter()
        .enumerate()
        .filter(|(_, r)| r.role == Role::Exit)
        .map(|(i, _)| i)
        .collect();
    let mut best: Option<f64> = None;
    for i in exits {
        let Some(centre) = dist.centres.get(i).copied().flatten() else {
            continue;
        };
        let d = dist.metres(from, centre)?;
        if d.is_finite() && best.is_none_or(|b| d < b) {
            best = Some(d);
        }
    }
    Ok(best)
}

/// The distance on a map with levels from `from`'s centre to the nearest exit room's centre:
/// the shortest walk over the room graph, each connection costing its [`leg`] (the critical
/// route's lengths), locks ignored as on one level and drops passed only from their `from`
/// room. `None` without a `from` room, without an exit room, or when no exit is reached.
fn to_exit_across(
    g: &RoomGraph,
    floors: &[Floor<'_>],
    crossings: &[Crossing],
    dist: &mut Distances<'_>,
    from: Option<usize>,
) -> Result<Option<f64>, KernelError> {
    let n = g.rooms.len();
    let Some(from) = from.filter(|&f| f < n) else {
        return Ok(None);
    };
    // Dijkstra over the rooms: the next room is the nearest unsettled one, lowest id on ties.
    let mut best = vec![f64::INFINITY; n];
    let mut settled = vec![false; n];
    best[from] = 0.0;
    while let Some(room) = (0..n)
        .filter(|&r| !settled[r] && best[r].is_finite())
        .min_by(|&a, &b| best[a].total_cmp(&best[b]).then(a.cmp(&b)))
    {
        settled[room] = true;
        if g.rooms[room].role == Role::Exit {
            return Ok(Some(best[room]));
        }
        let id = RoomId::try_from(room).unwrap_or(RoomId::MAX);
        for (i, c) in g.connections.iter().enumerate() {
            let next = if c.a == id {
                usize::from(c.b)
            } else if c.b == id {
                usize::from(c.a)
            } else {
                continue;
            };
            let walkable = match c.kind {
                Passage::Drop { from } => from == id,
                Passage::Open | Passage::Locked(_) | Passage::Link(_) => true,
            };
            if !walkable || next >= n || settled[next] {
                continue;
            }
            let d = best[room] + leg(g, floors, crossings, dist, i, id)?;
            if d < best[next] {
                best[next] = d;
            }
        }
    }
    Ok(None)
}

/// A raster coordinate as an index.
fn to_usize(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

/// A raster index as a coordinate.
fn to_u32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::StageRng;
    use crate::rooms::lattice::{Lattice, Stagger};
    use crate::rooms::{Cell, Connection, LatticeRef, Room, Shape};
    use crate::stages::interior::space_core::{SpaceParams, build_space};

    /// The size of a raster cell in the fixtures; not 1, so metres and cells differ.
    const CELL_M: f64 = 2.0;
    /// The raster of the fixtures: a 3 x 3 lattice of 8-cell blocks without offsets.
    const N: usize = 24;

    fn room(role: Role, cells: &[(u16, u16)], keys: &[KeyId]) -> Room {
        Room {
            ty: "chamber".to_owned(),
            role,
            cells: cells
                .iter()
                .map(|&(row, col)| Cell { level: 0, row, col })
                .collect(),
            shape: Shape::Rect,
            keys: keys.to_vec(),
            locked: false,
        }
    }

    fn conn(a: RoomId, b: RoomId, kind: Passage) -> Connection {
        Connection {
            a,
            b,
            kind,
            main: false,
        }
    }

    /// A synthetic interior on a 3 x 3 lattice (cell (2, 2) unused):
    ///
    /// ```text
    ///   (0,0) start r0 | (0,1)-(0,2) hall r1
    ///   (1,0) r2 key 1 | (1,1) r3   | (1,2) goal r4
    ///   (2,0) exit r5  | (2,1) leaf r6
    /// ```
    ///
    /// Connections, in order (door-1 .. door-8): 0-1, 0-2, 1-3 locked by key 1, 1-4, 2-3, 2-5,
    /// 3-4 a drop from the goal, 3-6.
    fn graph() -> RoomGraph {
        RoomGraph {
            rooms: vec![
                room(Role::Start, &[(0, 0)], &[]),
                room(Role::Path, &[(0, 1), (0, 2)], &[]),
                room(Role::Path, &[(1, 0)], &[1]),
                room(Role::Path, &[(1, 1)], &[]),
                room(Role::Goal, &[(1, 2)], &[]),
                room(Role::Exit, &[(2, 0)], &[]),
                room(Role::Leaf, &[(2, 1)], &[]),
            ],
            connections: vec![
                conn(0, 1, Passage::Open),
                conn(0, 2, Passage::Open),
                conn(1, 3, Passage::Locked(1)),
                conn(1, 4, Passage::Open),
                conn(2, 3, Passage::Open),
                conn(2, 5, Passage::Open),
                conn(3, 4, Passage::Drop { from: 4 }),
                conn(3, 6, Passage::Open),
            ],
            lattice: LatticeRef { rows: 3, cols: 3 },
        }
    }

    fn envelope() -> Grid<bool> {
        Grid::filled(N, N, true)
    }

    fn no_cover() -> Grid<bool> {
        Grid::filled(N, N, false)
    }

    fn space(g: &RoomGraph) -> SpaceOut {
        let mut rng = StageRng::for_key(0, "lattice");
        let lat = Lattice::new(N, N, 8, 0, Stagger::Rows, &mut rng).unwrap();
        let p = SpaceParams {
            wall: 1,
            door: 1,
            passage: 2,
            ragged_t: 0.0,
        };
        let flat = Grid::filled(N, N, 0.0);
        build_space(
            g,
            &lat,
            &envelope(),
            &p,
            &flat,
            &mut StageRng::for_key(1, "doors"),
        )
        .unwrap()
    }

    fn run(g: &RoomGraph, s: &SpaceOut, cover: &Grid<bool>) -> Analysis {
        let envelope = envelope();
        let floor = Floor {
            id: "",
            space: s,
            cover,
            envelope: &envelope,
            elevation_m: 0.0,
        };
        analyse(g, &[floor], CELL_M, (N, N), false).unwrap()
    }

    /// The Manhattan length in cells of the polyline through `points`.
    fn manhattan(points: &[(u32, u32)]) -> u32 {
        points
            .windows(2)
            .map(|w| w[0].0.abs_diff(w[1].0) + w[0].1.abs_diff(w[1].1))
            .sum()
    }

    /// The length in cells of a walk through rect rooms `rooms`, via their doors. Inside a rect
    /// room every centre-to-door and door-to-door walk is a Manhattan one.
    fn walk(g: &RoomGraph, s: &SpaceOut, rooms: &[usize]) -> u32 {
        let mut points = vec![s.centres[rooms[0]]];
        for w in rooms.windows(2) {
            let (lo, hi) = (w[0].min(w[1]), w[0].max(w[1]));
            let conn = g
                .connections
                .iter()
                .position(|c| usize::from(c.a) == lo && usize::from(c.b) == hi)
                .unwrap();
            points.push(s.doors.0[conn].centre);
        }
        points.push(s.centres[*rooms.last().unwrap()]);
        manhattan(&points)
    }

    fn whole(cells: u32) -> f64 {
        f64::from(cells) * CELL_M
    }

    // AC: CE-80.2
    #[test]
    fn a_clean_interior_has_no_findings_and_route_metres_are_whole_cells() {
        let g = graph();
        let s = space(&g);
        let a = run(&g, &s, &no_cover());
        assert_eq!(a.findings, Vec::<(Code, String)>::new());
        assert_eq!(a.route, [0, 1, 4]);
        // Each connection costs centre -> door -> centre, so the route passes every room centre.
        assert_eq!(
            a.route_points,
            [
                s.centres[0],
                s.doors.0[0].centre,
                s.centres[1],
                s.doors.0[3].centre,
                s.centres[4]
            ]
        );
        assert_eq!(a.route_points.first(), Some(&s.centres[0]));
        assert_eq!(a.route_points.last(), Some(&s.centres[4]));
        // In rect rooms every raster leg is a Manhattan one, so the polyline length is the
        // route's length, in whole cells.
        let cells = manhattan(&a.route_points);
        assert!(cells > 0);
        assert_eq!(a.critical_path_m, whole(cells));
        assert_eq!(a.start_to_exit_min_m, Some(whole(walk(&g, &s, &[0, 2, 5]))));
        let from_goal = [
            &[4, 3, 2, 5][..],
            &[4, 1, 0, 2, 5],
            &[4, 1, 3, 2, 5],
            &[4, 3, 1, 0, 2, 5],
        ]
        .iter()
        .map(|r| walk(&g, &s, r))
        .min()
        .unwrap();
        assert_eq!(a.goal_to_exit_min_m, Some(whole(from_goal)));
        assert_eq!(
            a.longest_sightline_m,
            whole(longest_sightline_cells(&s.walkable))
        );
        assert!(a.longest_sightline_m >= whole(14), "the hall's rows");
    }

    // AC: CE-80.2
    #[test]
    fn a_blank_room_is_uncarved() {
        let g = graph();
        let mut s = space(&g);
        for i in 0..s.rooms.len() {
            if s.rooms.as_slice()[i] == 7 {
                s.rooms.as_mut_slice()[i] = 0;
                s.walkable.as_mut_slice()[i] = false;
            }
        }
        let a = run(&g, &s, &no_cover());
        assert_eq!(
            a.findings,
            [(
                Code::UncarvedRoom,
                "uncarved_room: room-7 has no cell".to_owned()
            )]
        );
    }

    // AC: CE-80.2
    #[test]
    fn a_walled_off_door_disconnects_its_room() {
        let g = graph();
        let s = space(&g);
        let mut cover = no_cover();
        for &(r, c) in &s.doors.0[7].cells {
            cover.set(r as usize, c as usize, true);
        }
        let a = run(&g, &s, &cover);
        assert_eq!(
            a.findings,
            [(
                Code::Disconnected,
                "disconnected: room-7 cut off from room-1".to_owned()
            )]
        );
        // The rest stays measurable.
        assert_eq!(a.route, [0, 1, 4]);
        assert!(a.start_to_exit_min_m.is_some());
    }

    // AC: CE-80.2
    #[test]
    fn a_key_behind_its_own_lock_is_unreachable() {
        // Key 1 moves into room 3, and every way into room 3 is locked by it.
        let mut g = graph();
        g.rooms[2].keys.clear();
        g.rooms[3].keys = vec![1];
        for i in [4, 6] {
            g.connections[i].kind = Passage::Locked(1);
        }
        let s = space(&g);
        let a = run(&g, &s, &no_cover());
        assert_eq!(
            a.findings,
            [
                (
                    Code::UnreachableRoom,
                    "unreachable_room: room-4 needs key-1".to_owned()
                ),
                (
                    Code::UnreachableRoom,
                    "unreachable_room: room-7 needs key-1".to_owned()
                ),
            ]
        );
        assert_eq!(a.route, [0, 1, 4]);
        // With the goal locked too, there is no route at all.
        g.connections[3].kind = Passage::Locked(1);
        let a = run(&g, &s, &no_cover());
        assert_eq!(a.findings.len(), 3);
        assert_eq!(a.findings[1].1, "unreachable_room: room-5 needs key-1");
        assert_eq!(a.route, Vec::<RoomId>::new());
        assert_eq!(a.route_points, Vec::<(u32, u32)>::new());
        assert_eq!(a.critical_path_m, 0.0);
    }

    // AC: CE-80.2
    #[test]
    fn a_drop_into_a_dead_end_is_unsafe() {
        let mut g = graph();
        g.connections[5].kind = Passage::Drop { from: 2 };
        let s = space(&g);
        let a = run(&g, &s, &no_cover());
        assert_eq!(
            a.findings,
            [(
                Code::UnsafeDrop,
                "unsafe_drop: door-6 drops from room-3 into room-6, where the goal is not reachable with the keys surely held (the start room's and the drop room's)"
                    .to_owned()
            )]
        );
    }

    // AC: CE-80.2
    #[test]
    fn a_door_off_its_rooms_mismatches() {
        let g = graph();
        let mut s = space(&g);
        s.doors.0[0].rooms = (0, 2);
        let mut stray = s.doors.0[1].clone();
        stray.connection = 99;
        s.doors.0.push(stray);
        let a = run(&g, &s, &no_cover());
        assert_eq!(
            a.findings,
            [
                (
                    Code::DoorMismatch,
                    "door_mismatch: door-1 between room-1 and room-2 has 0 matching doors"
                        .to_owned()
                ),
                (
                    Code::DoorMismatch,
                    "door_mismatch: door-100 names no connection".to_owned()
                ),
            ]
        );
    }

    // AC: CE-80.2
    #[test]
    fn findings_are_all_collected_in_check_order() {
        let mut g = graph();
        g.connections[5].kind = Passage::Drop { from: 2 };
        let mut s = space(&g);
        s.doors.0[7].rooms = (3, 5);
        for i in 0..s.rooms.len() {
            if s.rooms.as_slice()[i] == 7 {
                s.rooms.as_mut_slice()[i] = 0;
                s.walkable.as_mut_slice()[i] = false;
            }
        }
        let a = run(&g, &s, &no_cover());
        let codes: Vec<Code> = a.findings.iter().map(|f| f.0).collect();
        assert_eq!(
            codes,
            [Code::UncarvedRoom, Code::UnsafeDrop, Code::DoorMismatch]
        );
        for (code, message) in &a.findings {
            assert!(message.starts_with(&format!("{}: ", code.as_str())));
        }
    }

    // AC: CE-80.2
    #[test]
    fn metrics_match_hand_counts() {
        let g = graph();
        let s = space(&g);
        let a = run(&g, &s, &no_cover());
        assert_eq!(a.rooms, 7.0);
        assert_eq!(a.connections, 8.0);
        // 8 connections - 7 rooms + 1 component: the loops 0-1-3-2 and 1-4-3.
        assert_eq!(a.cycles, 2.0);
        assert_eq!(a.locks, 1.0);
        assert_eq!(a.one_way, 1.0);
        // Room 2 alone holds room 5, room 3 alone holds room 6.
        assert_eq!(a.chokepoints, 2.0);
        // Rooms 5 and 6 have one connection each.
        assert_eq!(a.dead_end_pct, 200.0 / 7.0);
        // Room cells, per block of 8 with a 1-cell wall on the north and west lines, and on the
        // south and east lines where no room lies beyond (the frame, or the unused cell (2, 2)):
        // r0 7x7, r1 7x(7+7) without the inner wall, r2 7x7, r3 7x7, r4 6x6, r5 6x7, r6 6x6.
        let room_cells = 49 + 98 + 49 + 49 + 36 + 42 + 36;
        let walkable = room_cells + 8; // one cell per door
        assert_eq!(
            s.walkable.as_slice().iter().filter(|&&w| w).count(),
            walkable
        );
        assert_eq!(a.footprint_used_pct, 100.0 * 367.0 / 576.0);
        assert_eq!(a.hall_share_pct, 100.0 * 98.0 / 367.0);
        // Without an exit room the exit distances are absent.
        let mut no_exit = graph();
        no_exit.rooms[5].role = Role::Leaf;
        let b = run(&no_exit, &s, &no_cover());
        assert_eq!((b.start_to_exit_min_m, b.goal_to_exit_min_m), (None, None));
    }

    // AC: CE-80.2
    #[test]
    fn analysis_is_a_world_value() {
        let g = graph();
        let mut a = run(&g, &space(&g), &no_cover());
        a.findings
            .push((Code::UnsafeDrop, "unsafe_drop: door-1".to_owned()));
        assert_eq!(a.type_name(), "analysis");
        assert_eq!(Analysis::NAME, "analysis");
        let json = a.canonical_json().unwrap();
        assert_eq!(json["findings"][0][0], "unsafe_drop");
        assert_eq!(json["route"], serde_json::json!([0, 1, 4]));
        assert!(json["goal_to_exit_min_m"].is_number());
    }
}

#[cfg(test)]
mod levels_tests;
