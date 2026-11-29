//! The parcel features, and the list `parcels` the building and landmark references point into.

use std::collections::BTreeMap;

use super::{PARCELS, props, push, shape::polygon_m};
use crate::features::output::{Assembly, FeaturesError};
use crate::features::{Feature, FeatureHandle, Prop};
use crate::kernels::geometry::lattice::twice_area_of;
use crate::kernels::num::to_f64_i64;
use crate::stages::settlement::values::{ParcelUse, Parcels};

/// The type of a parcel use.
fn type_of(use_: ParcelUse) -> &'static str {
    match use_ {
        ParcelUse::House => "house",
        ParcelUse::Landmark => "landmark",
        ParcelUse::Yard => "yard",
        ParcelUse::Garden => "garden",
        ParcelUse::Plaza => "plaza",
        ParcelUse::Open => "open",
    }
}

/// Adds a feature per parcel, in the order of the value, and the list `parcels` of their
/// handles. `street` is the street feature the parcel faces ([`Prop::Ref`]), absent for none.
///
/// # Errors
/// [`FeaturesError::UnknownStreet`] when a parcel faces a line that has no street feature.
pub(super) fn add(
    assembly: &mut Assembly,
    parcels: &Parcels,
    streets: &BTreeMap<u32, FeatureHandle>,
) -> Result<(), FeaturesError> {
    let mut handles = Vec::new();
    for (k, parcel) in parcels.parcels.iter().enumerate() {
        // Twice the area in square lattice units: 16 units a metre.
        let twice = i64::try_from(twice_area_of(&parcel.polygon)).unwrap_or(i64::MAX);
        let mut p = props([("area_m2", Prop::Num(to_f64_i64(twice) / (2.0 * 256.0)))]);
        if let Some(line) = parcel.street {
            let street = streets
                .get(&line)
                .ok_or_else(|| FeaturesError::UnknownStreet {
                    line,
                    by: format!("parcel {k}"),
                })?;
            p.insert("street".to_owned(), Prop::Ref(*street));
        }
        handles.push(push(
            assembly,
            Feature {
                kind: "parcel",
                ty: type_of(parcel.use_).to_owned(),
                geometry: polygon_m(&parcel.polygon),
                props: p,
            },
        ));
    }
    assembly.lists.insert(PARCELS, handles);
    Ok(())
}
