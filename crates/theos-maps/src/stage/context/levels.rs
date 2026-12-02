//! Levels in a stage context: the run's level, the resolution of a declared layer to its key
//! (spec §5.2 item 9), the `_at` accessors that address any level (item 11) and the per-level
//! write check of [`StageContext::finish`] (item 12).

use theos_map_format::{LayerKey, Level};

use super::StageContext;
use crate::grid::Grid;
use crate::stage::{Access, LayerSpec, Scope, StageError};
use crate::world::{Layer, LayerKind, ValueType};

/// Which level an accessor addresses: the run's own (a plain accessor) or a named one (an `_at`
/// accessor; `None` names the map layers).
#[derive(Debug, Clone, Copy)]
pub(super) enum Sel<'a> {
    /// The level the run is bound to.
    Bound,
    /// This level.
    At(Option<&'a str>),
}

/// The key of the layer `name` on `level` (`None`: a map layer).
fn key(level: Option<&str>, name: &str) -> LayerKey {
    LayerKey {
        level: level.map(str::to_owned),
        name: name.to_owned(),
    }
}

impl StageContext<'_> {
    /// The level this run is bound to: the level of an `EachLevel` run, `None` for a run once
    /// for the whole map and on a map without levels.
    #[must_use]
    pub fn level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    /// The levels of the map, bottom to top; empty for a map without levels.
    #[must_use]
    pub fn levels(&self) -> &[Level] {
        self.world.levels()
    }

    /// Binds the context to `level` (`None`: not bound). The runner binds each run of an
    /// `EachLevel` stage to its level.
    #[must_use]
    pub(crate) fn bound_to(mut self, level: Option<&str>) -> Self {
        self.level = level.map(str::to_owned);
        self
    }

    /// The key a declared layer resolves to for this run (spec §5.2 item 9): a map-scoped layer
    /// and every layer of a map without levels resolve to `(None, name)`, a level-scoped layer to
    /// the run's level.
    ///
    /// # Errors
    /// [`StageError::NoLevel`] for a level-scoped layer in a run without a level on a map with
    /// levels, and [`StageError::UnknownLevel`] when the run is bound to a level the map does
    /// not list.
    pub(super) fn resolve(&self, spec: &LayerSpec) -> Result<LayerKey, StageError> {
        if let Some(level) = self.level.as_deref()
            && !self.levels().iter().any(|l| l.id == level)
        {
            return Err(StageError::UnknownLevel {
                stage: self.stage.clone(),
                level: level.to_owned(),
            });
        }
        match (spec.scope, self.level.as_deref()) {
            (Scope::Level, Some(level)) if !self.levels().is_empty() => {
                Ok(key(Some(level), spec.name))
            }
            (Scope::Level, None) if !self.levels().is_empty() => Err(self.no_level(spec.name)),
            _ => Ok(key(None, spec.name)),
        }
    }

    /// The key of the declared layer `spec` on `level`. A map-scoped layer accepts only `None`.
    ///
    /// # Errors
    /// [`StageError::Undeclared`] for a map-scoped layer and a level,
    /// [`StageError::UnknownLevel`] for a level the map does not list, and
    /// [`StageError::NoLevel`] for `None` on a level-scoped layer of a map with levels.
    fn resolve_at(
        &self,
        spec: &LayerSpec,
        level: Option<&str>,
        access: Access,
    ) -> Result<LayerKey, StageError> {
        match (spec.scope, level) {
            (Scope::Map, None) => Ok(key(None, spec.name)),
            (Scope::Map, Some(_)) => Err(StageError::Undeclared {
                stage: self.stage.clone(),
                layer: spec.name.to_owned(),
                access,
            }),
            (Scope::Level, Some(id)) if self.levels().iter().any(|l| l.id == id) => {
                Ok(key(Some(id), spec.name))
            }
            (Scope::Level, Some(id)) => Err(StageError::UnknownLevel {
                stage: self.stage.clone(),
                level: id.to_owned(),
            }),
            (Scope::Level, None) if self.levels().is_empty() => Ok(key(None, spec.name)),
            (Scope::Level, None) => Err(self.no_level(spec.name)),
        }
    }

    /// The key of `name` for `access` as `kind` at `sel`, after the declaration and kind check.
    ///
    /// # Errors
    /// [`StageContext::check_declared`]'s errors, then those of the resolution.
    pub(super) fn locate(
        &self,
        sel: Sel<'_>,
        name: &str,
        access: Access,
        kind: LayerKind,
    ) -> Result<LayerKey, StageError> {
        let spec = self.check_declared(name, access, kind)?;
        match sel {
            Sel::Bound => self.resolve(&spec),
            Sel::At(level) => self.resolve_at(&spec, level, access),
        }
    }

    /// [`StageError::NoLevel`] for `layer`.
    fn no_level(&self, layer: &str) -> StageError {
        StageError::NoLevel {
            stage: self.stage.clone(),
            layer: layer.to_owned(),
        }
    }

    /// The keys a required write `spec` must have been written to: a map layer once, a level
    /// layer on the run's level, on every level in a run without one, or once on a map without
    /// levels.
    pub(super) fn finish_keys(&self, spec: &LayerSpec) -> Vec<LayerKey> {
        match (spec.scope, self.level.as_deref()) {
            (Scope::Level, Some(level)) if !self.levels().is_empty() => {
                vec![key(Some(level), spec.name)]
            }
            (Scope::Level, None) if !self.levels().is_empty() => self
                .levels()
                .iter()
                .map(|level| key(Some(&level.id), spec.name))
                .collect(),
            _ => vec![key(None, spec.name)],
        }
    }

    /// Whether the world holds the layer `key`.
    pub(super) fn holds(&self, key: &LayerKey) -> bool {
        self.world.at(key.level.as_deref()).get(&key.name).is_some()
    }

    /// Stores `layer` at `sel`, and notes it as written here and in the ancestors.
    pub(super) fn write_sel(
        &mut self,
        sel: Sel<'_>,
        name: &str,
        layer: Layer,
    ) -> Result<(), StageError> {
        let key = self.locate(sel, name, Access::Write, layer.kind())?;
        self.world
            .insert_at(key.level.as_deref(), name, layer)
            .map_err(|source| StageError::World {
                stage: self.stage.clone(),
                source,
            })?;
        for written in &mut self.ancestors {
            written.insert(key.clone());
        }
        self.written.insert(key);
        Ok(())
    }
}

/// The accessors that address any level: the `_at` form of each plain accessor, with `level`
/// first (`None`: the map layers). They are allowed for level-scoped layers in both run modes,
/// and for a map-scoped layer only with `None`; a level the map does not list is
/// [`StageError::UnknownLevel`].
impl StageContext<'_> {
    /// The float raster `name` on `level`.
    ///
    /// # Errors
    /// See [reading and taking layers](StageContext#reading-and-taking-layers) and
    /// [`StageError::UnknownLevel`].
    pub fn f64_at(&self, level: Option<&str>, name: &str) -> Result<&Grid<f64>, StageError> {
        self.raster(Sel::At(level), name)
    }

    /// The byte raster `name` on `level`.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn u8_at(&self, level: Option<&str>, name: &str) -> Result<&Grid<u8>, StageError> {
        self.raster(Sel::At(level), name)
    }

    /// The mask `name` on `level`.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn mask_at(&self, level: Option<&str>, name: &str) -> Result<&Grid<bool>, StageError> {
        self.raster(Sel::At(level), name)
    }

    /// The `u32` raster `name` on `level`.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn u32_at(&self, level: Option<&str>, name: &str) -> Result<&Grid<u32>, StageError> {
        self.raster(Sel::At(level), name)
    }

    /// The float raster `name` on `level`, `None` when absent.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn f64_opt_at(
        &self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Option<&Grid<f64>>, StageError> {
        self.raster_opt(Sel::At(level), name)
    }

    /// The byte raster `name` on `level`, `None` when absent.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn u8_opt_at(
        &self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Option<&Grid<u8>>, StageError> {
        self.raster_opt(Sel::At(level), name)
    }

    /// The mask `name` on `level`, `None` when absent.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn mask_opt_at(
        &self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Option<&Grid<bool>>, StageError> {
        self.raster_opt(Sel::At(level), name)
    }

    /// The `u32` raster `name` on `level`, `None` when absent.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn u32_opt_at(
        &self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Option<&Grid<u32>>, StageError> {
        self.raster_opt(Sel::At(level), name)
    }

    /// Takes the float raster `name` on `level` out of the world, to write it back updated.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn take_f64_at(
        &mut self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Grid<f64>, StageError> {
        self.take_raster(Sel::At(level), name)
    }

    /// Takes the byte raster `name` on `level` out of the world, to write it back updated.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn take_u8_at(&mut self, level: Option<&str>, name: &str) -> Result<Grid<u8>, StageError> {
        self.take_raster(Sel::At(level), name)
    }

    /// Takes the mask `name` on `level` out of the world, to write it back updated.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn take_mask_at(
        &mut self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Grid<bool>, StageError> {
        self.take_raster(Sel::At(level), name)
    }

    /// Takes the `u32` raster `name` on `level` out of the world, to write it back updated.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn take_u32_at(
        &mut self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Grid<u32>, StageError> {
        self.take_raster(Sel::At(level), name)
    }

    /// The optional float raster `name` on `level`, taken out of the world; `None` when absent.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn take_f64_opt_at(
        &mut self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Option<Grid<f64>>, StageError> {
        self.take_f64_opt_sel(Sel::At(level), name)
    }

    /// The value `name` on `level` as a `T`.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn value_at<T: ValueType>(
        &self,
        level: Option<&str>,
        name: &str,
    ) -> Result<&T, StageError> {
        self.value_sel(Sel::At(level), name)
    }

    /// The value `name` on `level` as a `T`, `None` when absent.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn value_opt_at<T: ValueType>(
        &self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Option<&T>, StageError> {
        self.value_opt_sel(Sel::At(level), name)
    }

    /// Takes the value `name` on `level` out of the world, to write it back updated.
    ///
    /// # Errors
    /// As [`StageContext::f64_at`].
    pub fn take_value_at<T: ValueType>(
        &mut self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Box<T>, StageError> {
        self.take_value_sel(Sel::At(level), name)
    }

    /// Takes the value `name` on `level` out of the world when it holds one, else starts a
    /// `T::default()`.
    ///
    /// # Errors
    /// As [`StageContext::take_value_or_default`].
    pub fn take_value_or_default_at<T: ValueType + Default>(
        &mut self,
        level: Option<&str>,
        name: &str,
    ) -> Result<Box<T>, StageError> {
        self.take_value_or_default_sel(Sel::At(level), name)
    }

    /// Stores `layer` under `name` on `level`, replacing the layer of that key.
    ///
    /// # Errors
    /// As [`StageContext::write`] and [`StageContext::f64_at`].
    pub fn write_at(
        &mut self,
        level: Option<&str>,
        name: &str,
        layer: Layer,
    ) -> Result<(), StageError> {
        self.write_sel(Sel::At(level), name, layer)
    }
}
