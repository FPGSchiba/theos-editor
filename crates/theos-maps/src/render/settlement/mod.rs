//! The renders of a settlement map (P29 §5.15): `base` and `plan`.
//!
//! `base` is frame-exact (two pixels per cell, no symbols, no text): the hillshade of `height`
//! under the land use of `fields`, then water, street surfaces, roofs from the `buildings`
//! raster and the wall's band. `plan` is `base` with the margins of `truth`, plus the outlines of
//! parcels and buildings, the streets by class, the wall with its gates and towers, the
//! landmarks with their generated names, the town's name, a legend, a scale bar and the title.
//! Terrain's renders never run for a settlement: the kind's table lists only these two.

mod base;
mod labels;
mod plan;
mod style;
#[cfg(test)]
mod tests;

use tiny_skia::{Path, PathBuilder};

use super::view::View;
use super::{Render, Role};
use crate::kernels::geometry::lattice::{Polygon, Ring, point_m};
use crate::kernels::num::to_f32;
use crate::stage::LayerSpec;

/// The layers both renders read: the five layers of the settlement package.
pub(super) const NEEDS: &[LayerSpec] = &[
    LayerSpec::f64("height"),
    LayerSpec::u8("water"),
    LayerSpec::u8("streets"),
    LayerSpec::u8("buildings"),
    LayerSpec::u8("fields"),
];

/// The renders of a settlement map, both standard.
pub(crate) const RENDERS: &[Render] = &[
    Render {
        name: "base",
        role: Role::Standard,
        draw: base::base,
        needs: NEEDS,
        per_level: false,
    },
    Render {
        name: "plan",
        role: Role::Standard,
        draw: plan::plan,
        needs: NEEDS,
        per_level: false,
    },
];

/// The points `ring` (metres) as a closed subpath of `builder` in pixels; nothing for fewer than
/// 3 points.
fn add_ring(builder: &mut PathBuilder, view: &View, ring: &[[f64; 2]]) {
    let Some((first, rest)) = ring.split_first() else {
        return;
    };
    if rest.len() < 2 {
        return;
    }
    let [x, y] = view.px(*first);
    builder.move_to(to_f32(x), to_f32(y));
    for p in rest {
        let [x, y] = view.px(*p);
        builder.line_to(to_f32(x), to_f32(y));
    }
    builder.close();
}

/// The rings of a polygon in metres (the outline first, then holes) as a path in pixels.
fn metres_path(view: &View, rings: &[Vec<[f64; 2]>]) -> Option<Path> {
    let mut builder = PathBuilder::new();
    for ring in rings {
        add_ring(&mut builder, view, ring);
    }
    builder.finish()
}

/// `polygon` (lattice) as a path in pixels, holes included.
fn polygon_path(view: &View, polygon: &Polygon) -> Option<Path> {
    let metres = |ring: &Ring| ring.iter().map(|p| point_m(*p)).collect::<Vec<_>>();
    let rings: Vec<Vec<[f64; 2]>> = std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .map(metres)
        .collect();
    metres_path(view, &rings)
}
