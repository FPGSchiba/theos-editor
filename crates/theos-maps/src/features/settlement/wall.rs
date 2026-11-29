//! The wall, its towers and its gates.

use std::collections::BTreeMap;

use super::{props, push, shape::polygon_m};
use crate::features::output::{Assembly, FeaturesError};
use crate::features::{Feature, FeatureHandle, Prop};
use crate::kernels::geometry::lattice::point_m;
use crate::stages::settlement::values::{GateKind, Wall};

/// Adds the wall (`wall`/`wall`, a polygon band), a `wall`/`tower` point per tower and a
/// `gate` point per gate. Towers and gates name the wall; a `gate` also names the street feature
/// of the line it carries.
///
/// # Errors
/// [`FeaturesError::UnknownStreet`] when a street gate names a line that has no street feature.
pub(super) fn add(
    assembly: &mut Assembly,
    wall: &Wall,
    streets: &BTreeMap<u32, FeatureHandle>,
) -> Result<(), FeaturesError> {
    let this = push(
        assembly,
        Feature {
            kind: "wall",
            ty: "wall".to_owned(),
            geometry: polygon_m(&wall.band),
            props: props([
                ("height_m", Prop::Num(wall.height_m)),
                ("thickness_m", Prop::Num(wall.thickness_m)),
            ]),
        },
    );
    for &at in &wall.towers {
        let p = props([("wall", Prop::Ref(this))]);
        push(assembly, Feature::point("wall", "tower", point_m(at), p));
    }
    for (k, gate) in wall.gates.iter().enumerate() {
        let mut p = props([("wall", Prop::Ref(this))]);
        let ty = match gate.kind {
            GateKind::Gate => "gate",
            GateKind::WaterGate => "water-gate",
        };
        if let (GateKind::Gate, Some(line)) = (gate.kind, gate.edge) {
            let street = streets
                .get(&line)
                .ok_or_else(|| FeaturesError::UnknownStreet {
                    line,
                    by: format!("gate {k}"),
                })?;
            p.insert("street".to_owned(), Prop::Ref(*street));
        }
        push(assembly, Feature::point("gate", ty, point_m(gate.at), p));
    }
    Ok(())
}
