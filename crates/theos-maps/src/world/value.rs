//! Typed non-raster values a world can hold next to its rasters.

use std::any::Any;
use std::fmt::Debug;

/// A non-raster value stored as a layer (a river network, a feature list, ...).
pub trait WorldValue: Any + Debug + Send + Sync {
    /// The name of the value's type; equals [`ValueType::NAME`] of the concrete type.
    fn type_name(&self) -> &'static str;

    /// The value as JSON; hashing sorts the object keys and turns `-0.0` into `+0.0`, so neither
    /// matters here. Every number goes through `theos_map_format::json::to_checked_value`, the
    /// one checked conversion: `serde_json` would write a NaN or an infinity as `null`.
    ///
    /// # Errors
    /// [`theos_map_format::FormatError::JsonNotFinite`] when the value holds a NaN or an
    /// infinity; [`theos_map_format::FormatError::Json`] when it cannot be turned into JSON.
    fn canonical_json(&self) -> Result<serde_json::Value, theos_map_format::FormatError>;

    /// The value as [`Any`], for downcasting.
    fn as_any(&self) -> &dyn Any;

    /// The value as mutable [`Any`], for downcasting.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// A [`WorldValue`] with a fixed type name, so [`crate::world::World::value`] can find it.
pub trait ValueType: WorldValue + Sized {
    /// The type name; equals `type_name()` of every instance.
    const NAME: &'static str;
}

/// Makes `$ty` a world value named `$name` whose JSON is its serialisation through
/// `to_checked_value`.
macro_rules! world_value {
    ($ty:ty, $name:literal) => {
        impl $crate::world::WorldValue for $ty {
            fn type_name(&self) -> &'static str {
                <Self as $crate::world::ValueType>::NAME
            }
            fn canonical_json(&self) -> Result<serde_json::Value, theos_map_format::FormatError> {
                theos_map_format::json::to_checked_value(self)
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
        }
        impl $crate::world::ValueType for $ty {
            const NAME: &'static str = $name;
        }
    };
}
pub(crate) use world_value;

#[cfg(test)]
mod tests {
    use super::{ValueType, WorldValue};

    #[derive(Debug, serde::Serialize)]
    struct Probe {
        n: i32,
    }
    world_value!(Probe, "probe");

    #[test]
    fn the_macro_names_and_serialises_a_value() {
        let p = Probe { n: 3 };
        assert_eq!(Probe::NAME, "probe");
        assert_eq!(p.type_name(), "probe");
        assert_eq!(
            p.canonical_json().expect("json"),
            serde_json::json!({"n": 3})
        );
    }
}
