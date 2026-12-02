//! The world: a frame, its levels and a store of layers keyed by level and name.
//!
//! A layer keyed without a level is a map layer; one keyed with a level id is a level layer.
//! Layers are rasters of the frame's shape or typed non-raster values. Every layer has canonical
//! bytes and a SHA-256 ([`layer_sha256`]) that golden hashes pin.

mod hash;
mod layer;
mod levels;
mod value;

use std::collections::BTreeMap;

pub use hash::{LayerBytesError, canonical_bytes, layer_sha256};
pub use layer::{Layer, LayerKind, bytes_per_cell};
pub use levels::LevelView;
pub(crate) use value::world_value;
pub use value::{ValueType, WorldValue};

use theos_map_format::{LayerKey, Level};

use crate::grid::Grid;
use crate::kernels::num;

/// The geometry of a map: `rows` x `cols` cells of `cell_m` metres (`docs/map-package.md` §2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapFrame {
    /// Number of rows (south).
    pub rows: usize,
    /// Number of columns (east).
    pub cols: usize,
    /// Cell edge in metres.
    pub cell_m: f64,
}

impl MapFrame {
    /// The extent `[east, south]` in metres.
    #[must_use]
    pub fn size_m(&self) -> [f64; 2] {
        [
            num::to_f64(self.cols) * self.cell_m,
            num::to_f64(self.rows) * self.cell_m,
        ]
    }

    /// The number of cells. `recipe::plan` refuses a grid whose product overflows, so the frame
    /// of a plan always has one.
    #[must_use]
    pub fn cells(&self) -> usize {
        self.rows * self.cols
    }

    /// The area of one cell in square metres.
    #[must_use]
    pub fn cell_area_m2(&self) -> f64 {
        self.cell_m * self.cell_m
    }

    /// The centre `[x, y]` in metres of row `r`, column `c`.
    #[must_use]
    pub fn centre_m(&self, r: usize, c: usize) -> [f64; 2] {
        [
            (num::to_f64(c) + 0.5) * self.cell_m,
            (num::to_f64(r) + 0.5) * self.cell_m,
        ]
    }

    /// A length of `m` metres in whole cells, `max(1, round(m / cell_m))` with halves to even as
    /// Python's and numpy's `round`, and at most twice the longer side: a dilation by that many
    /// steps and a window that wide already reach every cell, so a longer length (a map of
    /// centimetre cells, say) costs no more.
    #[must_use]
    pub fn cells_of_m(&self, m: f64) -> usize {
        let most = 2 * self.rows.max(self.cols);
        num::to_index(num::round_half_even(m / self.cell_m), most + 1).clamp(1, most)
    }

    /// The position `m` metres along either axis in cells, with the centre of cell `i` at `i`:
    /// `m / cell_m − 0.5`, the inverse of [`MapFrame::centre_m`] on one axis (for interpolating
    /// between cell centres).
    #[must_use]
    pub fn centre_coord(&self, m: f64) -> f64 {
        m / self.cell_m - 0.5
    }

    /// The distance in metres between the centres of two cells `dr` rows and `dc` columns apart.
    #[must_use]
    pub fn offset_m(&self, dr: usize, dc: usize) -> f64 {
        let (dr, dc) = (num::to_f64(dr), num::to_f64(dc));
        self.cell_m * libm::sqrt(dr * dr + dc * dc)
    }

    /// The distance in metres between the centres of the cells with flat indices `a` and `b`.
    #[must_use]
    pub fn distance_m(&self, a: usize, b: usize) -> f64 {
        let (ra, ca) = (a / self.cols, a % self.cols);
        let (rb, cb) = (b / self.cols, b % self.cols);
        self.offset_m(ra.abs_diff(rb), ca.abs_diff(cb))
    }

    /// The `(row, col)` containing the point `(x, y)` in metres, clamped into the grid.
    #[must_use]
    pub fn cell_at_m(&self, x: f64, y: f64) -> (usize, usize) {
        (
            num::to_index(y / self.cell_m, self.rows),
            num::to_index(x / self.cell_m, self.cols),
        )
    }

    /// The centre `[x, y]` in metres of the cell with flat index `i` (`row · cols + col`).
    #[must_use]
    pub fn index_centre_m(&self, i: usize) -> [f64; 2] {
        self.centre_m(i / self.cols, i % self.cols)
    }

    /// The flat index (`row · cols + col`) of the cell containing the point `at` (`[x, y]` in
    /// metres), clamped into the grid.
    #[must_use]
    pub fn index_at_m(&self, at: [f64; 2]) -> usize {
        let (r, c) = self.cell_at_m(at[0], at[1]);
        r * self.cols + c
    }

    /// The `(row, col)` at the fractions `(fx, fy)` of the extent (G19: `fx` east, `fy` south),
    /// clamped into the grid.
    #[must_use]
    pub fn cell_at_fraction(&self, fx: f64, fy: f64) -> (usize, usize) {
        (
            num::to_index(fy * num::to_f64(self.rows), self.rows),
            num::to_index(fx * num::to_f64(self.cols), self.cols),
        )
    }
}

/// Errors of changing a [`World`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorldError {
    /// A raster layer does not have the frame's shape.
    #[error("layer {name:?} is {actual:?} cells, the frame is {expected:?}")]
    Shape {
        /// The layer name.
        name: String,
        /// The frame's `(rows, cols)`.
        expected: (usize, usize),
        /// The layer's `(rows, cols)`.
        actual: (usize, usize),
    },
    /// A layer names a level the world does not list.
    #[error("level {level:?} is not a level of the map")]
    UnknownLevel {
        /// The level id.
        level: String,
    },
}

/// A frame, its levels and its layers, ordered by level (map layers first), then name.
#[derive(Debug)]
pub struct World {
    frame: MapFrame,
    levels: Vec<Level>,
    layers: BTreeMap<LayerKey, Layer>,
}

impl World {
    /// An empty world over `frame`, without levels.
    #[must_use]
    pub fn new(frame: MapFrame) -> Self {
        Self::with_levels(frame, Vec::new())
    }

    /// An empty world over `frame` with `levels`, bottom to top.
    #[must_use]
    pub fn with_levels(frame: MapFrame, levels: Vec<Level>) -> Self {
        Self {
            frame,
            levels,
            layers: BTreeMap::new(),
        }
    }

    /// The frame.
    #[must_use]
    pub fn frame(&self) -> &MapFrame {
        &self.frame
    }

    /// The levels, bottom to top; empty for a map without levels.
    #[must_use]
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// The read-only view of the layers on `level` (`None`: the map layers).
    #[must_use]
    pub fn at<'w, 'l>(&'w self, level: Option<&'l str>) -> LevelView<'w, 'l> {
        LevelView::new(self, level)
    }

    /// The map layer `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Layer> {
        self.at(None).get(name)
    }

    /// Stores `layer` as the map layer `name`, replacing any layer of that key.
    ///
    /// # Errors
    /// As [`World::insert_at`].
    pub fn insert(&mut self, name: &str, layer: Layer) -> Result<(), WorldError> {
        self.insert_at(None, name, layer)
    }

    /// Stores `layer` under `name` on `level` (`None`: a map layer), replacing any layer of that
    /// key.
    ///
    /// # Errors
    /// [`WorldError::UnknownLevel`] when the world does not list `level`;
    /// [`WorldError::Shape`] when a raster layer is not `rows` x `cols` of the frame.
    pub fn insert_at(
        &mut self,
        level: Option<&str>,
        name: &str,
        layer: Layer,
    ) -> Result<(), WorldError> {
        levels::check_level(self, level)?;
        let expected = (self.frame.rows, self.frame.cols);
        if let Some(actual) = layer.shape().filter(|&shape| shape != expected) {
            return Err(WorldError::Shape {
                name: name.to_owned(),
                expected,
                actual,
            });
        }
        self.layers.insert(levels::key(level, name), layer);
        Ok(())
    }

    /// Removes and returns the map layer `name`.
    pub fn remove(&mut self, name: &str) -> Option<Layer> {
        self.remove_at(None, name)
    }

    /// Removes and returns the layer `name` on `level` (`None`: a map layer).
    pub fn remove_at(&mut self, level: Option<&str>, name: &str) -> Option<Layer> {
        self.layers.remove(&levels::key(level, name))
    }

    /// The float map raster `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn f64(&self, name: &str) -> Option<&Grid<f64>> {
        self.at(None).f64(name)
    }

    /// The byte map raster `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn u8(&self, name: &str) -> Option<&Grid<u8>> {
        self.at(None).u8(name)
    }

    /// The map mask `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn mask(&self, name: &str) -> Option<&Grid<bool>> {
        self.at(None).mask(name)
    }

    /// The `u32` map raster `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn u32(&self, name: &str) -> Option<&Grid<u32>> {
        self.at(None).u32(name)
    }

    /// The map value `name` as a `T`; `None` when absent, not a value, or of another type.
    #[must_use]
    pub fn value<T: ValueType>(&self, name: &str) -> Option<&T> {
        self.at(None).value(name)
    }

    /// Every layer key in order: the map layers first, then each level's, by name.
    pub fn keys(&self) -> impl Iterator<Item = &LayerKey> {
        self.layers.keys()
    }

    /// The map layers' names in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.layers
            .keys()
            .take_while(|key| key.level.is_none())
            .map(|key| key.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_geometry_follows_the_format() {
        let frame = MapFrame {
            rows: 4,
            cols: 8,
            cell_m: 10.0,
        };
        assert_eq!(frame.size_m(), [80.0, 40.0]);
        assert_eq!(frame.cells(), 32);
        assert!((frame.cell_area_m2() - 100.0).abs() < 1e-12);
        assert_eq!(frame.centre_m(0, 0), [5.0, 5.0]);
        assert_eq!(frame.centre_m(1, 2), [25.0, 15.0]);
        assert_eq!(frame.cell_at_fraction(0.999, 0.0), (0, 7));
        assert_eq!(frame.cell_at_fraction(2.0, -1.0), (0, 7));
        assert_eq!(frame.cell_at_fraction(0.0, 0.999), (3, 0));
        assert_eq!(frame.cell_at_m(25.0, 15.0), (1, 2));
        assert_eq!(frame.cell_at_m(1e9, 1e9), (3, 7));
        // flat index 10 is row 1, column 2
        assert_eq!(frame.index_centre_m(10), [25.0, 15.0]);
        assert_eq!(frame.index_at_m(frame.index_centre_m(10)), 10);
        // the centre of column 2 and of row 1 sit at whole cells
        assert_eq!(frame.centre_coord(25.0).to_bits(), 2.0_f64.to_bits());
        assert_eq!(frame.centre_coord(15.0).to_bits(), 1.0_f64.to_bits());
        assert_eq!(frame.centre_coord(0.0).to_bits(), (-0.5_f64).to_bits());
        // a knight's move (2, 1) and the same cells as flat indices 10 and 27 (row 3, column 3)
        assert_eq!(
            frame.offset_m(2, 1).to_bits(),
            (10.0 * libm::sqrt(5.0)).to_bits()
        );
        assert_eq!(
            frame.distance_m(10, 27).to_bits(),
            frame.offset_m(2, 1).to_bits()
        );
        assert_eq!(
            frame.distance_m(27, 10).to_bits(),
            frame.offset_m(2, 1).to_bits()
        );
        assert_eq!(frame.distance_m(5, 5).to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn a_length_in_cells_rounds_is_at_least_one_and_at_most_twice_the_longer_side() {
        let frame = MapFrame {
            rows: 40,
            cols: 80,
            cell_m: 30.0,
        };
        assert_eq!(frame.cells_of_m(100.0), 3);
        assert_eq!(frame.cells_of_m(1.0), 1);
        assert_eq!(frame.cells_of_m(0.0), 1);
        assert_eq!(frame.cells_of_m(75.0), 2); // 2.5 rounds to even, as Python's round
        assert_eq!(frame.cells_of_m(105.0), 4); // 3.5
        // Final review round 3, class B: a length of a billion cells is cut at 160.
        assert_eq!(frame.cells_of_m(4790.0), 160);
        assert_eq!(frame.cells_of_m(4830.0), 160);
        assert_eq!(frame.cells_of_m(3e10), 160);
    }

    fn world() -> World {
        World::new(MapFrame {
            rows: 2,
            cols: 3,
            cell_m: 1.0,
        })
    }

    #[test]
    fn insert_checks_the_raster_shape() {
        let mut w = world();
        let bad = Layer::F64(Grid::filled(3, 3, 0.0));
        assert!(matches!(w.insert("h", bad), Err(WorldError::Shape { .. })));
        assert!(w.get("h").is_none());
        assert!(w.insert("h", Layer::F64(Grid::filled(2, 3, 1.0))).is_ok());
        assert!(w.get("h").is_some());
        assert_eq!(w.names().collect::<Vec<_>>(), ["h"]);
        assert!(w.remove("h").is_some());
        assert!(w.remove("h").is_none());
        assert_eq!(w.frame().cols, 3);
    }

    #[derive(Debug)]
    struct Marker(u32);
    impl WorldValue for Marker {
        fn type_name(&self) -> &'static str {
            "marker"
        }
        fn canonical_json(&self) -> Result<serde_json::Value, theos_map_format::FormatError> {
            Ok(serde_json::json!({"n": self.0}))
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }
    impl ValueType for Marker {
        const NAME: &'static str = "marker";
    }

    #[derive(Debug)]
    struct Other;
    impl WorldValue for Other {
        fn type_name(&self) -> &'static str {
            "other"
        }
        fn canonical_json(&self) -> Result<serde_json::Value, theos_map_format::FormatError> {
            Ok(serde_json::Value::Null)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }
    impl ValueType for Other {
        const NAME: &'static str = "other";
    }

    #[test]
    fn typed_access_returns_none_for_another_kind() {
        let mut w = world();
        w.insert("f", Layer::F64(Grid::filled(2, 3, 1.0))).unwrap();
        w.insert("u", Layer::U8(Grid::filled(2, 3, 1))).unwrap();
        w.insert("m", Layer::Mask(Grid::filled(2, 3, true)))
            .unwrap();
        w.insert("i", Layer::U32(Grid::filled(2, 3, 7))).unwrap();
        w.insert("v", Layer::Value(Box::new(Marker(3)))).unwrap();
        assert!(w.f64("f").is_some() && w.f64("u").is_none() && w.f64("zz").is_none());
        assert!(w.u8("u").is_some() && w.u8("f").is_none());
        assert!(w.mask("m").is_some() && w.mask("f").is_none());
        assert!(w.u32("i").is_some() && w.u32("f").is_none());
        assert_eq!(w.value::<Marker>("v").map(|m| m.0), Some(3));
        assert!(w.value::<Other>("v").is_none());
        assert!(w.value::<Marker>("f").is_none());
        assert_eq!(
            w.get("v").map(Layer::kind),
            Some(LayerKind::Value("marker"))
        );
        assert_eq!(w.get("f").map(Layer::kind), Some(LayerKind::F64));
        assert_eq!(w.get("u").map(Layer::kind), Some(LayerKind::U8));
        assert_eq!(w.get("m").map(Layer::kind), Some(LayerKind::Mask));
        assert_eq!(w.get("i").map(Layer::kind), Some(LayerKind::U32));
    }

    fn levels(ids: &[&str]) -> Vec<Level> {
        ids.iter()
            .zip(0_u8..)
            .map(|(id, i)| Level {
                id: (*id).to_owned(),
                elevation_m: f64::from(i) * 4.0,
                name: None,
            })
            .collect()
    }

    fn levelled_world() -> World {
        World::with_levels(
            MapFrame {
                rows: 2,
                cols: 3,
                cell_m: 1.0,
            },
            levels(&["ground", "upper"]),
        )
    }

    fn key(level: Option<&str>, name: &str) -> LayerKey {
        LayerKey {
            level: level.map(str::to_owned),
            name: name.to_owned(),
        }
    }

    // AC: CE-79.1
    #[test]
    fn insert_at_refuses_an_unknown_level() {
        let mut w = levelled_world();
        assert_eq!(
            w.levels().iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            ["ground", "upper"]
        );
        let err = w
            .insert_at(Some("cellar"), "m", Layer::Mask(Grid::filled(2, 3, true)))
            .unwrap_err();
        assert_eq!(
            err,
            WorldError::UnknownLevel {
                level: "cellar".to_owned()
            }
        );
        assert_eq!(
            err.to_string(),
            "level \"cellar\" is not a level of the map"
        );
        let err = w
            .insert_at(Some("upper"), "m", Layer::Mask(Grid::filled(3, 3, true)))
            .unwrap_err();
        assert!(matches!(err, WorldError::Shape { .. }));
        assert_eq!(w.keys().count(), 0);
        // a world without levels lists none and knows no level
        let mut plain = world();
        assert_eq!(plain.levels(), []);
        assert!(matches!(
            plain.insert_at(Some("ground"), "m", Layer::Mask(Grid::filled(2, 3, true))),
            Err(WorldError::UnknownLevel { .. })
        ));
    }

    // AC: CE-79.1
    #[test]
    fn level_view_reads_its_own_key() {
        let mut w = levelled_world();
        let grid = |cell: usize| {
            let mut v = vec![false; 6];
            v[cell] = true;
            Layer::Mask(Grid::from_vec(2, 3, v).unwrap())
        };
        w.insert("m", grid(0)).unwrap();
        w.insert_at(Some("ground"), "m", grid(1)).unwrap();
        w.insert_at(Some("upper"), "m", grid(2)).unwrap();
        let cell = |g: Option<&Grid<bool>>| g.unwrap().as_slice().iter().position(|&b| b);
        assert_eq!(cell(w.at(Some("upper")).mask("m")), Some(2));
        assert_eq!(cell(w.at(Some("ground")).mask("m")), Some(1));
        assert_eq!(cell(w.at(None).mask("m")), Some(0));
        assert_eq!(cell(w.mask("m")), Some(0));
        assert!(w.at(Some("cellar")).get("m").is_none());
        // the other typed readers address the same key
        w.insert_at(Some("upper"), "f", Layer::F64(Grid::filled(2, 3, 2.0)))
            .unwrap();
        w.insert_at(Some("upper"), "u", Layer::U8(Grid::filled(2, 3, 3)))
            .unwrap();
        w.insert_at(Some("upper"), "i", Layer::U32(Grid::filled(2, 3, 4)))
            .unwrap();
        w.insert_at(Some("upper"), "v", Layer::Value(Box::new(Marker(5))))
            .unwrap();
        let upper = w.at(Some("upper"));
        assert_eq!(upper.f64("f").map(|g| g.as_slice()[0]), Some(2.0));
        assert_eq!(upper.u8("u").map(|g| g.as_slice()[0]), Some(3));
        assert_eq!(upper.u32("i").map(|g| g.as_slice()[0]), Some(4));
        assert_eq!(upper.value::<Marker>("v").map(|m| m.0), Some(5));
        assert!(upper.f64("u").is_none() && upper.value::<Other>("v").is_none());
        assert!(w.f64("f").is_none() && w.value::<Marker>("v").is_none());
        // removal addresses one key
        assert!(w.remove_at(Some("upper"), "m").is_some());
        assert!(w.at(Some("upper")).mask("m").is_none());
        assert!(w.mask("m").is_some());
        assert!(w.remove("m").is_some());
        assert!(w.at(Some("ground")).mask("m").is_some());
    }

    // AC: CE-79.1
    #[test]
    fn keys_order_by_level_then_name() {
        let mut w = levelled_world();
        let layer = || Layer::Mask(Grid::filled(2, 3, true));
        w.insert_at(Some("upper"), "a", layer()).unwrap();
        w.insert_at(Some("ground"), "a", layer()).unwrap();
        w.insert("b", layer()).unwrap();
        w.insert_at(None, "a", layer()).unwrap();
        assert_eq!(
            w.keys().cloned().collect::<Vec<_>>(),
            [
                key(None, "a"),
                key(None, "b"),
                key(Some("ground"), "a"),
                key(Some("upper"), "a"),
            ]
        );
        assert_eq!(w.names().collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn bytes_per_cell_per_kind() {
        assert_eq!(bytes_per_cell(LayerKind::F64), 8);
        assert_eq!(bytes_per_cell(LayerKind::U8), 1);
        assert_eq!(bytes_per_cell(LayerKind::Mask), 1);
        assert_eq!(bytes_per_cell(LayerKind::U32), 4);
        assert_eq!(bytes_per_cell(LayerKind::Value("x")), 8);
    }

    #[test]
    fn value_mutation_through_as_any_mut() {
        let mut m = Marker(1);
        if let Some(x) = WorldValue::as_any_mut(&mut m).downcast_mut::<Marker>() {
            x.0 = 5;
        }
        assert_eq!(m.0, 5);
    }
}
