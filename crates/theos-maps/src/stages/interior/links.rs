//! Link patches on the raster (P30 spec §5.9): where a stair, ladder, lift or drop between two
//! levels lies in the block the two rooms share, at the same raster cells on both levels.
//!
//! [`place`] picks one patch in a block; [`plan_patches`] places the patch of every link of the
//! room graph in connection order, so the run of `space` on each level computes the same list
//! and carves the patches that touch its level. A patch's ties are drawn from the stream
//! `links/<a>-<b>` that every level shares (`StageContext::map_sub_rng`).

use crate::rng::StageRng;
use crate::rooms::lattice::{BlockRect, Lattice};
use crate::rooms::{Cell, LinkKind, Passage, Room, RoomGraph, RoomId};

/// The class of a raster cell in the `links` layer: none.
pub const NONE: u8 = 0;
/// The class of a stair cell.
pub const STAIR: u8 = 1;
/// The class of a ladder cell.
pub const LADDER: u8 = 2;
/// The class of a lift cell.
pub const LIFT: u8 = 3;
/// The class of a drop's shaft, on the upper level.
pub const SHAFT: u8 = 4;
/// The class of a drop's landing, on the lower level.
pub const LANDING: u8 = 5;

/// A half-open raster rectangle of a link patch: rows `r0..r1`, columns `c0..c1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatchRect {
    /// The first raster row.
    pub r0: u32,
    /// One past the last raster row.
    pub r1: u32,
    /// The first raster column.
    pub c0: u32,
    /// One past the last raster column.
    pub c1: u32,
}

impl PatchRect {
    /// The cells of the patch, `(row, col)`, row-major.
    pub fn cells(self) -> impl Iterator<Item = (u32, u32)> {
        (self.r0..self.r1).flat_map(move |r| (self.c0..self.c1).map(move |c| (r, c)))
    }

    /// Whether the patch holds `(row, col)`.
    #[must_use]
    pub fn contains(self, (r, c): (u32, u32)) -> bool {
        (self.r0..self.r1).contains(&r) && (self.c0..self.c1).contains(&c)
    }
}

/// The sizes of the patches in raster cells (the `space` parameters `stair_m`, `lift_m` and
/// `shaft_m`): a stair is `stair` wide and `2 · stair` long, a ladder one cell, a lift a square
/// of `lift`, a drop's shaft a square of `shaft`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkSizes {
    /// The width of a stair.
    pub stair: u32,
    /// The side of a lift.
    pub lift: u32,
    /// The side of a drop's shaft.
    pub shaft: u32,
}

impl LinkSizes {
    /// The patch of `kind` as (rows, columns); [`place`] also tries it turned.
    #[must_use]
    pub fn size(self, kind: Passage) -> (u32, u32) {
        match kind {
            Passage::Link(LinkKind::Stair) => (self.stair, self.stair.saturating_mul(2)),
            Passage::Link(LinkKind::Lift) => (self.lift, self.lift),
            Passage::Drop { .. } => (self.shaft, self.shaft),
            Passage::Link(LinkKind::Ladder) | Passage::Open | Passage::Locked(_) => (1, 1),
        }
    }

    /// The longest side of any patch.
    #[must_use]
    pub fn longest(self) -> u32 {
        self.stair
            .saturating_mul(2)
            .max(self.lift)
            .max(self.shaft)
            .max(1)
    }
}

/// The patch of `size` (rows, columns; also tried turned) inside `block` that holds none of
/// the `stubs` and lies nearest the block's centre (squared distance of the centres, in half
/// cells). Among equal candidates (the given orientation first, then row-major) one is drawn
/// from `rng` with one `below(n)`, no draw when there is one. `None` when no patch fits.
#[must_use]
pub fn place(
    block: BlockRect,
    stubs: &[(u32, u32)],
    size: (u32, u32),
    rng: &mut StageRng,
) -> Option<PatchRect> {
    let mut sizes = vec![size];
    if size.0 != size.1 {
        sizes.push((size.1, size.0));
    }
    let mut best: Option<i64> = None;
    let mut ties: Vec<PatchRect> = Vec::new();
    for (h, w) in sizes {
        if h == 0 || w == 0 || block.r1 < block.r0 + h || block.c1 < block.c0 + w {
            continue;
        }
        for r0 in block.r0..=block.r1 - h {
            for c0 in block.c0..=block.c1 - w {
                let rect = PatchRect {
                    r0,
                    r1: r0 + h,
                    c0,
                    c1: c0 + w,
                };
                if stubs.iter().any(|&s| rect.contains(s)) {
                    continue;
                }
                let dr = i64::from(rect.r0 + rect.r1) - i64::from(block.r0 + block.r1);
                let dc = i64::from(rect.c0 + rect.c1) - i64::from(block.c0 + block.c1);
                let d = dr * dr + dc * dc;
                match best {
                    Some(b) if d > b => {}
                    Some(b) if d == b => ties.push(rect),
                    _ => {
                        best = Some(d);
                        ties = vec![rect];
                    }
                }
            }
        }
    }
    match ties.len() {
        0 => None,
        1 => ties.first().copied(),
        n => {
            let pick = rng.below(u64::try_from(n).unwrap_or(u64::MAX));
            ties.get(usize::try_from(pick).unwrap_or(0)).copied()
        }
    }
}

/// The patch of one link: a `Link` connection or a drop between two levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    /// The index of the connection in [`RoomGraph::connections`].
    pub connection: usize,
    /// The raster cells, the same on both levels.
    pub rect: PatchRect,
    /// The lower room and its class there.
    pub lower: (RoomId, u8),
    /// The upper room and its class there.
    pub upper: (RoomId, u8),
}

impl Patch {
    /// The room of this patch on `level` with its class there, if the patch touches `level`.
    #[must_use]
    pub fn on(&self, g: &RoomGraph, level: u8) -> Option<(RoomId, u8)> {
        [self.lower, self.upper]
            .into_iter()
            .find(|&(room, _)| level_of(g, room) == Some(level))
    }
}

/// Why a link has no patch.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// The link's rooms are not one above the other.
    #[error("link {connection} joins rooms that are not one above the other")]
    NotStacked {
        /// The index of the connection.
        connection: usize,
    },
    /// No spot of the shared block takes the patch.
    #[error("link {connection} finds no free spot for its patch")]
    NoRoom {
        /// The index of the connection.
        connection: usize,
    },
}

/// The level of room `r`: the level of its first cell.
#[must_use]
pub fn level_of(g: &RoomGraph, r: RoomId) -> Option<u8> {
    g.rooms
        .get(usize::from(r))
        .and_then(|room| room.cells.first())
        .map(|c| c.level)
}

/// Whether connection `kind` between rooms `a` and `b` is a link between levels (a `Link`, or a
/// drop between rooms on two levels) rather than a door.
#[must_use]
pub fn is_link(g: &RoomGraph, a: RoomId, b: RoomId) -> bool {
    level_of(g, a) != level_of(g, b)
}

/// The classes of a link of `kind` in the `links` layer, `(lower level, upper level)`: a stair,
/// ladder or lift has its own class on both levels, a drop is a landing below and a shaft above.
#[must_use]
pub fn classes(kind: Passage) -> (u8, u8) {
    match kind {
        Passage::Link(LinkKind::Stair) => (STAIR, STAIR),
        Passage::Link(LinkKind::Ladder) => (LADDER, LADDER),
        Passage::Link(LinkKind::Lift) => (LIFT, LIFT),
        Passage::Drop { .. } | Passage::Open | Passage::Locked(_) => (LANDING, SHAFT),
    }
}

/// The first pair of a cell of `a` and a cell of `b` (both in their order) one above the other.
fn stacked(a: &Room, b: &Room) -> Option<(Cell, Cell)> {
    a.cells
        .iter()
        .flat_map(|&ca| b.cells.iter().map(move |&cb| (ca, cb)))
        .find(|(ca, cb)| ca.above_below(*cb))
}

/// The cells of a block inside walls `wall` cells thick on every side.
fn inner(b: BlockRect, wall: u32) -> BlockRect {
    BlockRect {
        r0: b.r0 + wall,
        r1: b.r1.saturating_sub(wall).max(b.r0 + wall),
        c0: b.c0 + wall,
        c1: b.c1.saturating_sub(wall).max(b.c0 + wall),
    }
}

/// What [`plan_patches`] reads besides the graph.
pub struct PatchInputs<'a> {
    /// The lattice.
    pub lattice: &'a Lattice,
    /// The wall thickness in cells.
    pub wall: u32,
    /// The patch sizes.
    pub sizes: LinkSizes,
    /// The door stubs of every level, by room: the cells inside a room next to its doors.
    pub stubs: &'a [(RoomId, (u32, u32))],
    /// The stream of a purpose that every level shares (`links/<a>-<b>`).
    pub rng: &'a dyn Fn(&str) -> StageRng,
}

/// The patch of every link of `g`, in connection order: inside the shared block minus its
/// walls, clear of the door stubs of both rooms and of the earlier patches in that block, nearest
/// the block's centre ([`place`], ties from `rng("links/<a>-<b>")`). A pure function of its
/// inputs, so every level's run computes the same patches.
///
/// # Errors
/// [`LinkError`] for a link whose rooms are not one above the other, or without a free spot.
pub fn plan_patches(g: &RoomGraph, inputs: &PatchInputs<'_>) -> Result<Vec<Patch>, LinkError> {
    let mut patches: Vec<(Cell, Patch)> = Vec::new();
    for (i, c) in g.connections.iter().enumerate() {
        if !is_link(g, c.a, c.b) {
            continue;
        }
        let not_stacked = LinkError::NotStacked { connection: i };
        let (Some(ra), Some(rb)) = (g.rooms.get(usize::from(c.a)), g.rooms.get(usize::from(c.b)))
        else {
            return Err(not_stacked);
        };
        let (ca, cb) = stacked(ra, rb).ok_or(not_stacked)?;
        let flat = Cell { level: 0, ..ca };
        let mut avoid: Vec<(u32, u32)> = inputs
            .stubs
            .iter()
            .filter(|(room, _)| *room == c.a || *room == c.b)
            .map(|&(_, cell)| cell)
            .collect();
        avoid.extend(
            patches
                .iter()
                .filter(|(at, _)| *at == flat)
                .flat_map(|(_, p)| p.rect.cells()),
        );
        let area = inner(inputs.lattice.block(ca), inputs.wall);
        let mut rng = (inputs.rng)(&format!("links/{}-{}", c.a, c.b));
        let rect = place(area, &avoid, inputs.sizes.size(c.kind), &mut rng)
            .ok_or(LinkError::NoRoom { connection: i })?;
        let (lower, upper) = if ca.level < cb.level {
            (c.a, c.b)
        } else {
            (c.b, c.a)
        };
        let (low, high) = classes(c.kind);
        patches.push((
            flat,
            Patch {
                connection: i,
                rect,
                lower: (lower, low),
                upper: (upper, high),
            },
        ));
    }
    Ok(patches.into_iter().map(|(_, p)| p).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(r0: u32, r1: u32, c0: u32, c1: u32) -> BlockRect {
        BlockRect { r0, r1, c0, c1 }
    }

    #[test]
    fn the_patch_lies_nearest_the_centre_clear_of_the_stubs() {
        let mut rng = StageRng::for_key(1, "links/0-1");
        // A 4 x 4 area: a 2 x 2 patch fits its centre exactly.
        let p = place(block(1, 5, 1, 5), &[], (2, 2), &mut rng).unwrap();
        assert_eq!((p.r0, p.r1, p.c0, p.c1), (2, 4, 2, 4));
        // A stub at the centre moves it off; the result is still nearest.
        let p = place(block(1, 5, 1, 5), &[(2, 2)], (2, 2), &mut rng).unwrap();
        assert!(!p.contains((2, 2)));
        // A 1 x 4 stair turns when it only fits the other way.
        let p = place(block(0, 4, 0, 2), &[], (1, 4), &mut rng).unwrap();
        assert_eq!((p.r1 - p.r0, p.c1 - p.c0), (4, 1));
        // Nothing fits a block too small, or one full of stubs.
        assert_eq!(place(block(0, 2, 0, 2), &[], (3, 3), &mut rng), None);
        let all: Vec<(u32, u32)> = (0..2).flat_map(|r| (0..2).map(move |c| (r, c))).collect();
        assert_eq!(place(block(0, 2, 0, 2), &all, (1, 1), &mut rng), None);
    }

    #[test]
    fn ties_are_drawn_and_reproducible() {
        // A 1 x 1 patch in a 2 x 2 area has four equal spots.
        let spots: Vec<PatchRect> = (0..32)
            .map(|seed| {
                let mut rng = StageRng::for_key(seed, "links/0-1");
                place(block(0, 2, 0, 2), &[], (1, 1), &mut rng).unwrap()
            })
            .collect();
        assert!(
            spots.iter().any(|p| *p != spots[0]),
            "the draw picks among ties"
        );
        let again = place(
            block(0, 2, 0, 2),
            &[],
            (1, 1),
            &mut StageRng::for_key(0, "links/0-1"),
        );
        assert_eq!(again, Some(spots[0]));
    }
}
