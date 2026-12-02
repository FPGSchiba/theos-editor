//! The features of a settlement map (spec P29 §5.14, `docs/map-package.md` §5, format 1.1),
//! built after the pipeline from the world values.
//!
//! The order of the output is: the streets ([`streets`]), the parcels, the features the
//! `buildings` stage wrote (buildings and landmarks), the wall, its towers and its gates
//! ([`wall`]). Every feature numbers through the one map of [`assemble`], so ids are
//! `<type>-<n>` and unique. Streets are one feature per line id: the parts of a line, which
//! noding and the gates split, are merged again, so the line id the parcels and the gates
//! carry names one street feature. References to streets and to the wall are
//! [`Prop::Ref`]s to features this module adds; references to parcels are [`Prop::Item`]s of the
//! list `parcels`, which is how `buildings` wrote them.

mod parcels;
pub(crate) mod shape;
mod streets;
#[cfg(test)]
mod tests;
mod wall;

use std::collections::BTreeMap;

use geojson::FeatureCollection;

use super::output::{Assembly, FeaturesError, assemble};
use super::{Feature, FeatureHandle, FeatureSet, Prop};
use crate::kernels::num::to_u32;
use crate::kind::IdScheme;
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::{Parcels, Wall};
use crate::world::{ValueType, World};

/// The feature types of a settlement map as `(kind, type)`: the paths `features.<type>` of
/// constraints.
pub const TYPES: &[(&str, &str)] = &[
    ("street", "main-street"),
    ("street", "street"),
    ("street", "lane"),
    ("parcel", "house"),
    ("parcel", "landmark"),
    ("parcel", "yard"),
    ("parcel", "garden"),
    ("parcel", "plaza"),
    ("parcel", "open"),
    ("building", "building"),
    ("landmark", "market"),
    ("landmark", "well"),
    ("landmark", "shrine"),
    ("landmark", "temple"),
    ("landmark", "keep"),
    ("landmark", "inn"),
    ("landmark", "smithy"),
    ("landmark", "guardhouse"),
    ("landmark", "granary"),
    ("landmark", "archive"),
    ("landmark", "mill"),
    ("landmark", "harbour"),
    ("wall", "wall"),
    ("wall", "tower"),
    ("gate", "gate"),
    ("gate", "water-gate"),
];

/// The name of the list the parcel references point into.
pub(super) const PARCELS: &str = "parcels";

/// The properties of a feature from `(name, value)` pairs.
pub(super) fn props<const K: usize>(props: [(&str, Prop); K]) -> BTreeMap<String, Prop> {
    props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// Adds `f` to the assembly and returns its handle.
pub(super) fn push(assembly: &mut Assembly, f: Feature) -> FeatureHandle {
    let handle = FeatureHandle(to_u32(assembly.features.len()));
    assembly.features.push(f);
    handle
}

/// `f` with every feature reference moved `by` places on: the references of the features
/// `buildings` wrote name handles of the set, which comes after the streets and the parcels.
fn shifted(mut f: Feature, by: u32) -> Feature {
    let moved = |h: FeatureHandle| FeatureHandle(h.0 + by);
    for p in f.props.values_mut() {
        match p {
            Prop::Ref(h) => *h = moved(*h),
            Prop::Refs(hs) => hs.iter_mut().for_each(|h| *h = moved(*h)),
            _ => {}
        }
    }
    f
}

/// The features of a settlement `world` and how many of each type there are. A world without
/// one of the values has no features of it.
///
/// # Errors
/// [`FeaturesError`] for a street a parcel or a gate names that has no feature, a reference that
/// resolves to nothing, or a number that is not finite.
pub(crate) fn build(
    world: &World,
    scheme: IdScheme,
) -> Result<(FeatureCollection, BTreeMap<String, usize>), FeaturesError> {
    let mut assembly = Assembly::default();
    let graph = world.value::<StreetGraph>("street_graph");
    let by_line = graph.map_or_else(BTreeMap::new, |g| streets::add(&mut assembly, g, world));
    if let Some(parcels) = world.value::<Parcels>("parcels") {
        parcels::add(&mut assembly, parcels, &by_line)?;
    }
    if let Some(set) = world.value::<FeatureSet>(FeatureSet::NAME) {
        let by = to_u32(assembly.features.len());
        for (_, f) in set.iter() {
            push(&mut assembly, shifted(f.clone(), by));
        }
    }
    if let Some(wall) = world.value::<Wall>("wall") {
        wall::add(&mut assembly, wall, &by_line)?;
    }
    assemble(&assembly, scheme)
}
