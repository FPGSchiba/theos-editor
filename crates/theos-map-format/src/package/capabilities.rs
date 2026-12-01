//! The checks of the capabilities a package requires (`docs/map-package.md` §4.4, §6).

use crate::read::VOID;
use crate::{DType, FormatError, LayerData, LayerKey, Package};

/// Checks what every capability in `requires` promises. A capability this crate does not know has
/// no check here: the reader refuses it earlier, and the writer lists only what it implements.
pub(super) fn check(package: &Package) -> Result<(), FormatError> {
    let requires_void = package.manifest.requires.iter().any(|name| name == VOID);
    if requires_void {
        check_void(package)?;
    } else if package.layers.contains_key(&void_key()) {
        return Err(FormatError::VoidLayerWithoutCapability);
    }
    Ok(())
}

/// The key of the map-scoped `void` layer.
fn void_key() -> LayerKey {
    LayerKey {
        level: None,
        name: VOID.to_owned(),
    }
}

/// `void`: a map-scoped `u8` layer `void` of 0 and 1 with at least one 1, and `frame.edges`.
fn check_void(package: &Package) -> Result<(), FormatError> {
    let capability = VOID.to_owned();
    let data =
        package
            .layers
            .get(&void_key())
            .ok_or_else(|| FormatError::CapabilityLayerMissing {
                capability: capability.clone(),
                layer: VOID.to_owned(),
            })?;
    let LayerData::U8(values) = data else {
        return Err(FormatError::CapabilityLayerType {
            capability,
            layer: VOID.to_owned(),
            dtype: dtype_name(data.dtype()),
        });
    };
    if let Some((index, &value)) = values.iter().enumerate().find(|(_, v)| **v > 1) {
        return Err(FormatError::CapabilityLayerValue {
            capability,
            layer: VOID.to_owned(),
            index,
            value,
        });
    }
    if !values.contains(&1) {
        return Err(FormatError::CapabilityWithoutVoidCell {
            capability: capability.clone(),
        });
    }
    if package.manifest.frame.edges.is_none() {
        return Err(FormatError::CapabilityFrameMissing {
            capability,
            field: "frame.edges".to_owned(),
        });
    }
    Ok(())
}

/// The dtype as the manifest spells it.
fn dtype_name(dtype: DType) -> String {
    match dtype {
        DType::F32 => "f32",
        DType::U8 => "u8",
        DType::U16 => "u16",
    }
    .to_owned()
}
