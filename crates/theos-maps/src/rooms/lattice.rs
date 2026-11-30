//! The interior lattice: lattice cells over the raster, with staggered walls (§5.7).

use std::any::Any;

use serde::{Deserialize, Serialize};

use super::graph::Cell;
use crate::grid::Grid;
use crate::rng::StageRng;
use crate::world::{ValueType, WorldValue};

/// The least pitch, in raster cells.
const MIN_PITCH: u32 = 6;

/// The least shared wall segment, in raster cells, that a connection needs: the widest door (2)
/// plus one cell at each end.
pub const MIN_SPAN: u32 = 4;

/// Which wall lines move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stagger {
    /// Horizontal lines are straight; vertical lines move within each lattice row.
    Rows,
    /// Vertical lines are straight; horizontal lines move within each lattice column.
    Columns,
}

/// A parameter of the lattice that is not allowed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LatticeError {
    /// The pitch is below 6 raster cells.
    #[error("pitch {0} is below 6 raster cells")]
    PitchTooSmall(u32),
    /// The jitter exceeds a quarter of the pitch.
    #[error("jitter {jitter} exceeds the maximum {max} (a quarter of the pitch)")]
    JitterTooLarge {
        /// The jitter asked for.
        jitter: u32,
        /// The largest jitter the pitch allows.
        max: u32,
    },
    /// The grid holds less than one lattice cell in a direction.
    #[error("a grid that gives {rows} x {cols} lattice cells is too small")]
    TooSmall {
        /// Lattice rows.
        rows: usize,
        /// Lattice columns.
        cols: usize,
    },
}

/// The raster extent of a block, walls included; rows and columns are half-open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockRect {
    /// The first raster row.
    pub r0: u32,
    /// One past the last raster row.
    pub r1: u32,
    /// The first raster column.
    pub c0: u32,
    /// One past the last raster column.
    pub c1: u32,
}

/// A stretch of wall shared by two blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    /// Whether the wall line is horizontal.
    pub horizontal: bool,
    /// The raster row (horizontal) or column (vertical) of the line.
    pub at: u32,
    /// The first raster cell along the line.
    pub from: u32,
    /// One past the last raster cell along the line.
    pub to: u32,
}

impl Segment {
    /// The number of raster cells along the segment.
    #[must_use]
    pub fn len(&self) -> u32 {
        self.to.saturating_sub(self.from)
    }

    /// Whether the segment holds no cell.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.to <= self.from
    }
}

/// The lattice over an interior's raster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lattice {
    /// The size of a lattice cell in raster cells.
    pub pitch: u32,
    /// Lattice rows.
    pub rows: u16,
    /// Lattice columns.
    pub cols: u16,
    /// The raster row and column of the lattice's north-west corner.
    pub origin: (u32, u32),
    /// Which wall lines move.
    pub stagger: Stagger,
    /// Whether each cell is enabled: per level, bottom first, row-major. One level serialises as
    /// the flat vector it was before levels existed.
    #[serde(with = "stacked")]
    pub enabled: Vec<Vec<bool>>,
    /// Offsets of the moving lines: per lane (lattice row for `Rows`, column for `Columns`),
    /// one entry per line along it; the outer lines are zero.
    offsets: Vec<i32>,
}

impl Lattice {
    /// Builds the lattice over a `grid_rows` x `grid_cols` raster with every cell enabled.
    /// Offsets are drawn lane by lane, along the lane's lines, interior lines only.
    ///
    /// # Errors
    /// [`LatticeError`] for a pitch below 6, a jitter above `pitch / 4`, or a grid without a cell.
    pub fn new(
        grid_rows: usize,
        grid_cols: usize,
        pitch: u32,
        jitter: u32,
        stagger: Stagger,
        rng: &mut StageRng,
    ) -> Result<Self, LatticeError> {
        let (rows, cols) = Self::size(grid_rows, grid_cols, pitch, jitter)?;
        let p = pitch as usize;
        // Beyond u16 the lattice is clamped; the leftover then centres the clamped lattice.
        let rows = rows.min(usize::from(u16::MAX));
        let cols = cols.min(usize::from(u16::MAX));
        let to_u32 = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        let origin = (
            to_u32((grid_rows - rows * p) / 2),
            to_u32((grid_cols - cols * p) / 2),
        );
        let (n_lanes, n_stops) = match stagger {
            Stagger::Rows => (rows, cols + 1),
            Stagger::Columns => (cols, rows + 1),
        };
        let mut offsets = vec![0_i32; n_lanes * n_stops];
        let width = i64::from(jitter);
        for lane in 0..n_lanes {
            for line in 1..n_stops - 1 {
                let draw = i64::try_from(rng.below(2 * u64::from(jitter) + 1)).unwrap_or(0);
                offsets[lane * n_stops + line] = i32::try_from(draw - width).unwrap_or(0);
            }
        }
        Ok(Self {
            pitch,
            rows: u16::try_from(rows).unwrap_or(u16::MAX),
            cols: u16::try_from(cols).unwrap_or(u16::MAX),
            origin,
            stagger,
            enabled: vec![vec![true; rows * cols]],
            offsets,
        })
    }

    /// The lattice rows and columns over a `grid_rows` x `grid_cols` raster, before the clamp
    /// to `u16`: the checks of [`Lattice::new`] without building anything, so the recipe loader
    /// refuses what the stage would.
    ///
    /// # Errors
    /// [`LatticeError`] for a pitch below 6, a jitter above `pitch / 4`, or a grid without a cell.
    pub fn size(
        grid_rows: usize,
        grid_cols: usize,
        pitch: u32,
        jitter: u32,
    ) -> Result<(usize, usize), LatticeError> {
        if pitch < MIN_PITCH {
            return Err(LatticeError::PitchTooSmall(pitch));
        }
        let max = pitch / 4;
        if jitter > max {
            return Err(LatticeError::JitterTooLarge { jitter, max });
        }
        let p = pitch as usize;
        let (rows, cols) = (grid_rows / p, grid_cols / p);
        if rows < 1 || cols < 1 {
            return Err(LatticeError::TooSmall { rows, cols });
        }
        Ok((rows, cols))
    }

    fn offset(&self, lane: u16, at: u16) -> i64 {
        let lines = match self.stagger {
            Stagger::Rows => usize::from(self.cols) + 1,
            Stagger::Columns => usize::from(self.rows) + 1,
        };
        let i = usize::from(lane) * lines + usize::from(at);
        i64::from(self.offsets.get(i).copied().unwrap_or(0))
    }

    /// The raster position of nominal line `line` (`0..=n`) shifted by `shift`.
    fn line(&self, origin: u32, line: u16, shift: i64) -> u32 {
        let base = i64::from(origin) + i64::from(line) * i64::from(self.pitch) + shift;
        u32::try_from(base).unwrap_or(0)
    }

    /// The raster extent of the block of `c`, walls included.
    #[must_use]
    pub fn block(&self, c: Cell) -> BlockRect {
        match self.stagger {
            Stagger::Rows => BlockRect {
                r0: self.line(self.origin.0, c.row, 0),
                r1: self.line(self.origin.0, c.row + 1, 0),
                c0: self.line(self.origin.1, c.col, self.offset(c.row, c.col)),
                c1: self.line(self.origin.1, c.col + 1, self.offset(c.row, c.col + 1)),
            },
            Stagger::Columns => BlockRect {
                r0: self.line(self.origin.0, c.row, self.offset(c.col, c.row)),
                r1: self.line(self.origin.0, c.row + 1, self.offset(c.col, c.row + 1)),
                c0: self.line(self.origin.1, c.col, 0),
                c1: self.line(self.origin.1, c.col + 1, 0),
            },
        }
    }

    /// The wall segment two neighbouring cells share; `None` when the cells are not orthogonal
    /// neighbours or the overlap is shorter than [`MIN_SPAN`].
    #[must_use]
    pub fn shared_segment(&self, a: Cell, b: Cell) -> Option<Segment> {
        if !a.touches(b) {
            return None;
        }
        let (first, second) = if a <= b { (a, b) } else { (b, a) };
        let (x, y) = (self.block(first), self.block(second));
        let seg = if first.col == second.col {
            Segment {
                horizontal: true,
                at: x.r1,
                from: x.c0.max(y.c0),
                to: x.c1.min(y.c1),
            }
        } else {
            Segment {
                horizontal: false,
                at: x.c1,
                from: x.r0.max(y.r0),
                to: x.r1.min(y.r1),
            }
        };
        (seg.len() >= MIN_SPAN).then_some(seg)
    }

    /// Enables the cells of `level` whose whole block lies inside `envelope`, and disables the
    /// others; a level that does not exist yet is added, all disabled, first.
    pub fn enable_inside(&mut self, level: u8, envelope: &Grid<bool>) {
        let size = usize::from(self.rows) * usize::from(self.cols);
        while self.enabled.len() <= usize::from(level) {
            self.enabled.push(vec![false; size]);
        }
        let cells: Vec<Cell> = self.cells_on(0).collect();
        for c in cells {
            let b = self.block(c);
            let inside = b.r1 as usize <= envelope.rows()
                && b.c1 as usize <= envelope.cols()
                && (b.r0..b.r1)
                    .all(|r| (b.c0..b.c1).all(|col| envelope.get(r as usize, col as usize)));
            let i = usize::from(c.row) * usize::from(self.cols) + usize::from(c.col);
            self.enabled[usize::from(level)][i] = inside;
        }
    }

    /// Whether the cell is enabled on its level; cells outside the lattice are not.
    #[must_use]
    pub fn is_enabled(&self, c: Cell) -> bool {
        c.row < self.rows
            && c.col < self.cols
            && self
                .enabled
                .get(usize::from(c.level))
                .and_then(|level| {
                    level.get(usize::from(c.row) * usize::from(self.cols) + usize::from(c.col))
                })
                .copied()
                .unwrap_or(false)
    }

    /// The number of levels the lattice holds (at least 1).
    #[must_use]
    pub fn level_count(&self) -> u8 {
        u8::try_from(self.enabled.len()).unwrap_or(u8::MAX)
    }

    /// Every cell of `level`, row-major (all levels share the grid).
    pub fn cells_on(&self, level: u8) -> impl Iterator<Item = Cell> + use<> {
        let cols = self.cols;
        (0..self.rows).flat_map(move |row| (0..cols).map(move |col| Cell { level, row, col }))
    }

    /// Every cell of every level, in `(level, row, col)` order.
    pub fn cells(&self) -> impl Iterator<Item = Cell> + use<> {
        let (rows, cols) = (self.rows, self.cols);
        (0..self.level_count()).flat_map(move |level| {
            (0..rows).flat_map(move |row| (0..cols).map(move |col| Cell { level, row, col }))
        })
    }
}

/// Serde for [`Lattice::enabled`]: one level is the flat vector, more are a vector per level.
mod stacked {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// Either shape of the field.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Shape {
        Stacked(Vec<Vec<bool>>),
        Flat(Vec<bool>),
    }

    pub fn serialize<S: Serializer>(levels: &[Vec<bool>], s: S) -> Result<S::Ok, S::Error> {
        match levels {
            [only] => only.serialize(s),
            _ => levels.serialize(s),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec<bool>>, D::Error> {
        Ok(match Shape::deserialize(d)? {
            Shape::Stacked(levels) => levels,
            Shape::Flat(only) => vec![only],
        })
    }
}

impl WorldValue for Lattice {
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

impl ValueType for Lattice {
    const NAME: &'static str = "lattice";
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(n: usize, pitch: u32, jitter: u32, stagger: Stagger, seed: u64) -> Lattice {
        let mut rng = StageRng::for_key(seed, "lattice");
        Lattice::new(n, n, pitch, jitter, stagger, &mut rng).unwrap()
    }

    /// The `canonical_json` of `one_level_lattice`, captured before levels existed.
    const ONE_LEVEL_JSON: &str = r#"{"cols":2,"enabled":[true,false,true,true],"offsets":[0,0,0,0,4,0],"origin":[4,4],"pitch":16,"rows":2,"stagger":"rows"}"#;

    fn one_level_lattice() -> Lattice {
        let mut l = make(40, 16, 4, Stagger::Rows, 1);
        l.enabled[0][1] = false;
        l
    }

    #[test]
    fn one_level_lattice_json_is_unchanged() {
        let json = one_level_lattice().canonical_json().unwrap().to_string();
        assert_eq!(json, ONE_LEVEL_JSON);
        let back: Lattice = serde_json::from_str(&json).unwrap();
        assert_eq!(back, one_level_lattice());
    }

    #[test]
    fn levels_enable_separately() {
        let mut l = one_level_lattice();
        l.enabled.push(vec![true; 4]);
        assert!(!l.is_enabled(Cell {
            level: 0,
            row: 0,
            col: 1
        }));
        assert!(l.is_enabled(Cell {
            level: 1,
            row: 0,
            col: 1
        }));
        assert!(!l.is_enabled(Cell {
            level: 2,
            row: 0,
            col: 1
        }));
        let back: Lattice = serde_json::from_str(&l.canonical_json().unwrap().to_string()).unwrap();
        assert_eq!(back, l);
    }

    // AC: CE-80.3
    #[test]
    fn size_and_centring() {
        let l = make(100, 16, 4, Stagger::Rows, 1);
        assert_eq!((l.rows, l.cols, l.origin), (6, 6, (2, 2)));
        assert_eq!(l.enabled, [vec![true; 36]]);
        assert_eq!(Lattice::NAME, "lattice");
        assert!(l.canonical_json().is_ok());
    }

    // AC: CE-80.3
    #[test]
    fn blocks_partition_each_lattice_row() {
        for seed in 1..=20 {
            let l = make(100, 16, 4, Stagger::Rows, seed);
            for row in 0..l.rows {
                let first = l.block(Cell {
                    level: 0,
                    row,
                    col: 0,
                });
                let mut edge = l.origin.1;
                for col in 0..l.cols {
                    let b = l.block(Cell { level: 0, row, col });
                    assert_eq!(b.c0, edge, "gap or overlap, seed {seed}");
                    assert!(b.c1 > b.c0);
                    assert_eq!((b.r0, b.r1), (first.r0, first.r1));
                    edge = b.c1;
                }
                assert_eq!(
                    edge,
                    l.origin.1 + u32::from(l.cols) * 16,
                    "outer edge moved"
                );
            }
        }
    }

    // AC: CE-80.3
    #[test]
    fn vertical_neighbours_share_at_least_half_a_pitch() {
        for seed in 1..=20 {
            let l = make(100, 16, 4, Stagger::Rows, seed);
            for row in 0..l.rows - 1 {
                for col in 0..l.cols {
                    let (a, b) = (
                        Cell { level: 0, row, col },
                        Cell {
                            level: 0,
                            row: row + 1,
                            col,
                        },
                    );
                    let s = l.shared_segment(a, b).unwrap();
                    assert!(s.horizontal);
                    assert!(s.len() >= 16 - 2 * 4 && s.len() >= 8);
                    assert_eq!(l.shared_segment(b, a), Some(s));
                }
            }
        }
    }

    // AC: CE-80.3
    #[test]
    fn invariant_gives_min_span_for_all_pitches() {
        for pitch in 6..=20 {
            let jitter = pitch / 4;
            for stagger in [Stagger::Rows, Stagger::Columns] {
                for seed in 1..=10 {
                    let l = make(pitch as usize * 5 + 3, pitch, jitter, stagger, seed);
                    for a in l.cells() {
                        for b in l.cells().filter(|&b| a.touches(b)) {
                            let s = l.shared_segment(a, b);
                            assert!(s.is_some_and(|s| s.len() >= MIN_SPAN), "pitch {pitch}");
                        }
                    }
                }
            }
        }
    }

    // AC: CE-80.3
    #[test]
    fn columns_stagger_mirrors_rows() {
        let l = make(100, 16, 4, Stagger::Columns, 7);
        for col in 0..l.cols {
            let first = l.block(Cell {
                level: 0,
                row: 0,
                col,
            });
            let mut edge = l.origin.0;
            for row in 0..l.rows {
                let b = l.block(Cell { level: 0, row, col });
                assert_eq!(b.r0, edge);
                edge = b.r1;
                assert_eq!((b.c0, b.c1), (first.c0, first.c1));
            }
        }
        let s = l
            .shared_segment(
                Cell {
                    level: 0,
                    row: 0,
                    col: 0,
                },
                Cell {
                    level: 0,
                    row: 0,
                    col: 1,
                },
            )
            .unwrap();
        assert!(!s.horizontal);
        assert!(s.len() >= 8);
        assert!(l.cells().any(|c| {
            let b = l.block(c);
            b.r1 - b.r0 != 16
        }));
    }

    #[test]
    fn non_neighbours_have_no_segment() {
        let l = make(100, 16, 4, Stagger::Rows, 1);
        let a = Cell {
            level: 0,
            row: 0,
            col: 0,
        };
        assert_eq!(
            l.shared_segment(
                a,
                Cell {
                    level: 0,
                    row: 1,
                    col: 1
                }
            ),
            None
        );
        assert_eq!(l.shared_segment(a, a), None);
    }

    // AC: CE-80.3
    #[test]
    fn refuses_bad_parameters() {
        let mut rng = StageRng::for_key(1, "lattice");
        let mut new = |n, p, j| Lattice::new(n, n, p, j, Stagger::Rows, &mut rng);
        assert_eq!(new(100, 5, 1).unwrap_err(), LatticeError::PitchTooSmall(5));
        assert_eq!(
            new(100, 16, 5).unwrap_err(),
            LatticeError::JitterTooLarge { jitter: 5, max: 4 }
        );
        assert_eq!(
            new(10, 16, 0).unwrap_err(),
            LatticeError::TooSmall { rows: 0, cols: 0 }
        );
    }

    // AC: CE-80.3
    #[test]
    fn enable_inside_needs_the_whole_block() {
        let n = 96;
        let mut l = make(n, 16, 0, Stagger::Rows, 1);
        let mask = Grid::from_vec(
            n,
            n,
            (0..n * n)
                .map(|i| {
                    let (r, c) = (
                        i64::try_from(i / n).unwrap() - 48,
                        i64::try_from(i % n).unwrap() - 48,
                    );
                    r * r + c * c <= 46 * 46
                })
                .collect(),
        )
        .unwrap();
        l.enable_inside(0, &mask);
        for (row, col) in [(0, 0), (0, 5), (5, 0), (5, 5)] {
            assert!(!l.is_enabled(Cell { level: 0, row, col }));
        }
        assert!(l.is_enabled(Cell {
            level: 0,
            row: 2,
            col: 3
        }));
        assert!(!l.is_enabled(Cell {
            level: 0,
            row: 9,
            col: 9
        }));
        assert_eq!(l.cells().count(), 36);
    }
}
