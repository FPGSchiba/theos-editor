//! The colours and marks of the settlement renders. Land use, water, street surfaces, roofs and
//! the wall have flat colours (the ground alone is shaded), so a cell of each is recognised by
//! its exact colour.

use super::super::canvas::LineStyle;
use super::super::marks::{Mark, Shape};
use super::super::palette::{self, Rgb};
use super::super::styles::INK;
use crate::stages::settlement::graph::StreetClass;

/// The roof of a building.
pub(super) const ROOF: Rgb = [0xb0, 0x5a, 0x3c];
/// The outline of a building in `plan`.
pub(super) const ROOF_EDGE: Rgb = [0x4a, 0x24, 0x16];
/// The wall.
pub(super) const WALL: Rgb = [0x7d, 0x78, 0x70];
/// The edge of the wall in `plan`.
pub(super) const WALL_EDGE: Rgb = [0x33, 0x30, 0x2b];
/// The outline of a parcel in `plan`.
pub(super) const PARCEL_EDGE: Rgb = [0x6d, 0x5a, 0x3c];
/// The width of a parcel outline, pixels.
pub(super) const PARCEL_PX: f64 = 0.6;
/// The width of a building outline, pixels.
pub(super) const ROOF_EDGE_PX: f64 = 0.9;
/// The width of the wall's edge in `plan`, pixels.
pub(super) const WALL_EDGE_PX: f64 = 1.0;
/// Water of a stream or a river in the `water` raster.
pub(super) const STREAM: Rgb = palette::RIVER;
/// Lake water.
pub(super) const LAKE: Rgb = palette::LAKE;

/// The `water` raster's codes.
pub(super) const WATER_STREAM: u8 = 1;
/// River code.
pub(super) const WATER_RIVER: u8 = 2;
/// Lake code.
pub(super) const WATER_LAKE: u8 = 3;

/// A land use of the `fields` raster: its legend label and its colour.
pub(super) struct Use {
    /// The label of the legend.
    pub label: &'static str,
    /// The ground colour before shading.
    pub colour: Rgb,
}

/// The land uses by code (0 none, 1 field, 2 orchard, 3 pasture, 4 garden, 5 yard, 6 open ground,
/// 7 plaza); a code beyond the table is drawn as code 0.
pub(super) const USES: [Use; 8] = [
    Use {
        label: "none",
        colour: palette::GRASS,
    },
    Use {
        label: "field",
        colour: palette::FARM_A,
    },
    Use {
        label: "orchard",
        colour: [0x8f, 0xa8, 0x5a],
    },
    Use {
        label: "pasture",
        colour: palette::LUSH,
    },
    Use {
        label: "garden",
        colour: [0x9c, 0xb8, 0x66],
    },
    Use {
        label: "yard",
        colour: [0xb9, 0xaa, 0x84],
    },
    Use {
        label: "open ground",
        colour: [0xad, 0xa8, 0x7e],
    },
    Use {
        label: "plaza",
        colour: [0xd6, 0xcc, 0xb0],
    },
];

/// The land use of `code`.
pub(super) fn land_use(code: u8) -> &'static Use {
    USES.get(usize::from(code)).unwrap_or(&USES[0])
}

/// The surface of a street class in `base`: wider streets are lighter.
pub(super) fn surface(class: u8) -> Option<Rgb> {
    match class {
        1 => Some([0xb8, 0xa6, 0x82]),
        2 => Some([0xd0, 0xc2, 0xa0]),
        3 => Some([0xe2, 0xd6, 0xb8]),
        _ => None,
    }
}

/// How `plan` draws a street class: the core line and the dark edge under it, as a minimum
/// width in pixels.
pub(super) struct StreetStyle {
    /// The legend label.
    pub label: &'static str,
    /// The core colour.
    pub core: Rgb,
    /// The least width of the core, pixels.
    pub min_px: f64,
}

/// The style of `class`.
pub(super) fn street(class: StreetClass) -> StreetStyle {
    match class {
        StreetClass::Lane => StreetStyle {
            label: "lane",
            core: [0xe8, 0xdc, 0xbe],
            min_px: 1.0,
        },
        StreetClass::Street => StreetStyle {
            label: "street",
            core: [0xf2, 0xe8, 0xcc],
            min_px: 1.6,
        },
        StreetClass::MainStreet => StreetStyle {
            label: "main street",
            core: [0xfb, 0xf3, 0xd9],
            min_px: 2.4,
        },
    }
}

/// The dark edge of a street, pixels wider than its core on each side.
pub(super) const STREET_EDGE_EXTRA_PX: f64 = 1.2;
/// The colour of a street's edge.
pub(super) const STREET_EDGE: Rgb = [0x5b, 0x48, 0x2d];

/// The line of a legend swatch for a street class, in its darker surface colour so it shows on the
/// legend's pale panel.
pub(super) fn street_swatch(class: StreetClass) -> LineStyle {
    LineStyle {
        width_px: 3.0,
        colour: surface(class.code()).unwrap_or(STREET_EDGE),
        dash: None,
    }
}

/// A mark of the wall's furniture.
pub(super) const TOWER: Mark = Mark {
    shape: Shape::Circle,
    size: 6,
    face: WALL,
    edge: WALL_EDGE,
};
/// A gate for a street.
pub(super) const GATE: Mark = Mark {
    shape: Shape::Square,
    size: 8,
    face: [0xd9, 0xb4, 0x4a],
    edge: WALL_EDGE,
};
/// A gate for a river.
pub(super) const WATER_GATE: Mark = Mark {
    shape: Shape::Diamond,
    size: 8,
    face: palette::RIVER,
    edge: WALL_EDGE,
};

/// The mark of a landmark type: a shape and a colour each, so a legend tells them apart. A type
/// this table does not know gets a grey circle.
pub(super) fn landmark_mark(ty: &str) -> Mark {
    let (shape, face): (Shape, Rgb) = match ty {
        "market" => (Shape::Star, [0xf0, 0xc2, 0x3c]),
        "well" => (Shape::Circle, [0x5a, 0x9b, 0xd4]),
        "shrine" => (Shape::Plus, [0xe8, 0xe8, 0xf4]),
        "temple" => (Shape::Diamond, [0xc9, 0xa0, 0xdc]),
        "keep" => (Shape::Hexagon, [0xa0, 0xa0, 0xa0]),
        "inn" => (Shape::Triangle, [0xe0, 0x8a, 0x3c]),
        "smithy" => (Shape::TriangleDown, [0xd0, 0x4a, 0x3a]),
        "guardhouse" => (Shape::Square, [0x6a, 0x7a, 0xc8]),
        "granary" => (Shape::Hexagon, [0xd8, 0xc8, 0x6a]),
        "archive" => (Shape::Cross, [0x8a, 0x6a, 0x4a]),
        "mill" => (Shape::Circle, [0xf4, 0xf4, 0xf4]),
        "harbour" => (Shape::Triangle, [0x3a, 0x8a, 0xa0]),
        _ => (Shape::Circle, [0x9a, 0x9a, 0x9a]),
    };
    Mark {
        shape,
        size: 10,
        face,
        edge: INK,
    }
}
