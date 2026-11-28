//! What `buildings` writes besides the parcels (L20): the `building` and `landmark` features
//! and the `buildings` mask.

use std::collections::{BTreeMap, BTreeSet};

use crate::features::{Feature, FeatureSet, Geometry, Prop, generated_name};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, Polygon, point_m};
use crate::kernels::num;
use crate::rng::StageRng;
use crate::world::MapFrame;

use super::houses::Building;
use super::plots::inner_point;

/// The list name parcels are referred to by (`Prop::Item`).
const PARCELS: &str = "parcels";

/// A landmark ready for its feature: its type and the final index of its parcel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Landmark {
    /// The type.
    pub ty: String,
    /// The index of its parcel in the final list.
    pub parcel: usize,
}

/// A ring in metres, closed (the first point repeated at the end, as `GeoJSON` writes it).
fn ring_m(ring: &[Point]) -> Vec<[f64; 2]> {
    ring.iter()
        .chain(ring.first())
        .map(|&p| point_m(p))
        .collect()
}

/// The polygon geometry of `polygon`.
fn polygon_m(polygon: &Polygon) -> Geometry {
    Geometry::Polygon(
        std::iter::once(&polygon.outer)
            .chain(&polygon.holes)
            .map(|r| ring_m(r))
            .collect(),
    )
}

/// A reference to parcel `k`.
fn parcel_ref(k: usize) -> Prop {
    Prop::Item {
        list: PARCELS,
        index: num::to_u32(k),
    }
}

/// Adds the building features (`building`/`building` with `use`, `storeys`, `height_m` and
/// `parcel`) and the landmark features (`landmark`/<type> at a point of its building, or of its
/// parcel when it has none, with a generated name — not canon — and `building` or `parcel`).
pub(super) fn add_features(
    set: &mut FeatureSet,
    buildings: &[Building],
    landmarks: &[Landmark],
    parcels: &[Polygon],
    (storey_m, roof_m): (f64, f64),
    names: &mut StageRng,
) {
    let mut by_parcel = BTreeMap::new();
    for b in buildings {
        let mut props = BTreeMap::new();
        props.insert("use".to_owned(), Prop::Text(b.use_.clone()));
        props.insert("storeys".to_owned(), Prop::Int(i64::from(b.storeys)));
        props.insert(
            "height_m".to_owned(),
            Prop::Num(f64::from(b.storeys) * storey_m + roof_m),
        );
        props.insert("parcel".to_owned(), parcel_ref(b.parcel));
        let handle = set.add(Feature {
            kind: "building",
            ty: "building".to_owned(),
            geometry: polygon_m(&b.footprint),
            props,
        });
        by_parcel.insert(b.parcel, (handle, &b.footprint));
    }
    let mut used = BTreeSet::new();
    for landmark in landmarks {
        let mut props = BTreeMap::new();
        props.insert(
            "name".to_owned(),
            Prop::Text(generated_name(names, &mut used, None)),
        );
        let shape = if let Some(&(handle, footprint)) = by_parcel.get(&landmark.parcel) {
            props.insert("building".to_owned(), Prop::Ref(handle));
            footprint
        } else {
            props.insert("parcel".to_owned(), parcel_ref(landmark.parcel));
            &parcels[landmark.parcel]
        };
        let at = inner_point(shape).map_or([0.0, 0.0], point_m);
        set.add(Feature::point("landmark", &landmark.ty, at, props));
    }
}

/// The `buildings` mask: 1 on every cell a footprint covers, 0 elsewhere.
pub(super) fn mask(frame: &MapFrame, buildings: &[Building]) -> Grid<u8> {
    let mut grid = Grid::filled(frame.rows, frame.cols, 0_u8);
    for b in buildings {
        for &i in &b.cells {
            grid.as_mut_slice()[i] = 1;
        }
    }
    grid
}
