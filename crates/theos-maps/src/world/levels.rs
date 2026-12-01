//! Levels of a world: the read-only view of one level's layers and the level check
//! (P30 spec §5.2 items 2–5).

use theos_map_format::LayerKey;

use super::{Layer, ValueType, World, WorldError};
use crate::grid::Grid;

/// The key of the layer `name` on `level` (`None`: a map layer).
pub(super) fn key(level: Option<&str>, name: &str) -> LayerKey {
    LayerKey {
        level: level.map(str::to_owned),
        name: name.to_owned(),
    }
}

/// Checks that `level` is `None` or a level `world` lists.
///
/// # Errors
/// [`WorldError::UnknownLevel`] when the world does not list `level`.
pub(super) fn check_level(world: &World, level: Option<&str>) -> Result<(), WorldError> {
    match level {
        Some(id) if !world.levels.iter().any(|l| l.id == id) => Err(WorldError::UnknownLevel {
            level: id.to_owned(),
        }),
        _ => Ok(()),
    }
}

/// A read-only view of the layers of one level of a [`World`] (`None`: the map layers).
#[derive(Debug, Clone, Copy)]
pub struct LevelView<'w, 'l> {
    world: &'w World,
    level: Option<&'l str>,
}

impl<'w> LevelView<'w, '_> {
    /// The view of `level` of `world`.
    pub(super) fn new<'l>(world: &'w World, level: Option<&'l str>) -> LevelView<'w, 'l> {
        LevelView { world, level }
    }

    /// The layer `name` on this level.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&'w Layer> {
        self.world.layers.get(&key(self.level, name))
    }

    /// The float raster `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn f64(&self, name: &str) -> Option<&'w Grid<f64>> {
        match self.get(name)? {
            Layer::F64(grid) => Some(grid),
            _ => None,
        }
    }

    /// The byte raster `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn u8(&self, name: &str) -> Option<&'w Grid<u8>> {
        match self.get(name)? {
            Layer::U8(grid) => Some(grid),
            _ => None,
        }
    }

    /// The mask `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn mask(&self, name: &str) -> Option<&'w Grid<bool>> {
        match self.get(name)? {
            Layer::Mask(grid) => Some(grid),
            _ => None,
        }
    }

    /// The `u32` raster `name`; `None` when absent or of another kind.
    #[must_use]
    pub fn u32(&self, name: &str) -> Option<&'w Grid<u32>> {
        match self.get(name)? {
            Layer::U32(grid) => Some(grid),
            _ => None,
        }
    }

    /// The value `name` as a `T`; `None` when absent, not a value, or of another type.
    #[must_use]
    pub fn value<T: ValueType>(&self, name: &str) -> Option<&'w T> {
        match self.get(name)? {
            Layer::Value(value) if value.type_name() == T::NAME => value.as_any().downcast_ref(),
            _ => None,
        }
    }
}
