//! The `plan` render of a settlement (spec §5.15): `base` in the margins of `truth`, with the
//! outlines of parcels and buildings, the streets by class, the wall with its gates and towers,
//! the landmarks with their generated names, the town's name, a legend, a scale bar and the
//! title line. Texts are Inter.
//!
//! Order: parcel outlines, street edges, street cores, building outlines, the wall's edge, towers
//! and gates, landmarks, the town's name, then title, scale bar and legend.

use tiny_skia::{PathBuilder, Pixmap, Rect};

use super::super::canvas::{self, LineStyle};
use super::super::fonts::{Face, fonts};
use super::super::legend::{self, Entry, Swatch};
use super::super::styles::INK;
use super::super::truth::{self, TRUTH_TOP_PX};
use super::super::view::View;
use super::labels::Labels;
use super::{base, metres_path, polygon_path, style};
use crate::features::Geometry;
use crate::kernels::geometry::lattice::point_m;
use crate::kernels::num::{max, to_f32};
use crate::render::{RenderError, RenderInput, feats, text};
use crate::stages::settlement::graph::{Edge, StreetClass, StreetGraph};
use crate::stages::settlement::values::{GateKind, Parcels, Site, Wall};

/// The size of a landmark's name, pixels.
const NAME_PX: f32 = 11.0;
/// The size of the town's name, pixels.
const TOWN_PX: f32 = 20.0;
/// The distance of the town's name from the map's corner, pixels.
const TOWN_EDGE_PX: f32 = 10.0;
/// The colour of the box behind the town's name.
const TOWN_BOX: [u8; 3] = [0xff, 0xf8, 0xe6];
/// The opacity of the box behind the town's name.
const TOWN_BOX_ALPHA: u8 = 190;

/// Draws `plan`.
pub(crate) fn plan(input: &RenderInput<'_>) -> Result<Pixmap, RenderError> {
    let mut pixmap = truth::with_margins(&base::base(input)?)?;
    let view = View::new(input.world.frame(), [0.0, f64::from(TRUTH_TOP_PX)]);
    let face = &fonts()?.inter;
    draw_parcels(&mut pixmap, input, &view)?;
    draw_streets(&mut pixmap, input, &view)?;
    draw_buildings(&mut pixmap, input, &view)?;
    draw_wall(&mut pixmap, input, &view)?;
    draw_landmarks(&mut pixmap, input, &view, face)?;
    draw_town_name(&mut pixmap, input, face)?;
    truth::draw_title(&mut pixmap, face, &input.title)?;
    truth::draw_scale_bar(&mut pixmap, face, &view, &truth::SCALE_STEPS_M)?;
    legend::draw(&mut pixmap, face, &entries(input))?;
    Ok(pixmap)
}

/// The outline of every parcel.
fn draw_parcels(
    pixmap: &mut Pixmap,
    input: &RenderInput<'_>,
    view: &View,
) -> Result<(), RenderError> {
    let Some(parcels) = input.world.value::<Parcels>("parcels") else {
        return Ok(());
    };
    for parcel in &parcels.parcels {
        input.check_cancel()?;
        if let Some(path) = polygon_path(view, &parcel.polygon) {
            canvas::outline(pixmap, &path, style::PARCEL_PX, style::PARCEL_EDGE);
        }
    }
    Ok(())
}

/// The edges of the graph, lowest class first (a stable sort: edges of a class keep their order).
fn edges_by_class(graph: &StreetGraph) -> Vec<&Edge> {
    let mut edges: Vec<&Edge> = graph.edges.iter().collect();
    edges.sort_by_key(|e| e.class);
    edges
}

/// Which stroke of a street.
#[derive(Clone, Copy)]
enum Pass {
    /// The dark edge, wider than the core.
    Edge,
    /// The core in the class's colour.
    Core,
}

/// The streets by class: every edge's dark edge first, so the cores of crossing streets join,
/// then the cores, main streets on top.
fn draw_streets(
    pixmap: &mut Pixmap,
    input: &RenderInput<'_>,
    view: &View,
) -> Result<(), RenderError> {
    let Some(graph) = input.world.value::<StreetGraph>("street_graph") else {
        return Ok(());
    };
    let edges = edges_by_class(graph);
    for pass in [Pass::Edge, Pass::Core] {
        for edge in &edges {
            input.check_cancel()?;
            let class = style::street(edge.class);
            let points: Vec<[f64; 2]> = edge.line.iter().map(|p| view.px(point_m(*p))).collect();
            let core = max(view.len_px(edge.width_m), class.min_px);
            let line = match pass {
                Pass::Edge => LineStyle {
                    width_px: core + style::STREET_EDGE_EXTRA_PX,
                    colour: style::STREET_EDGE,
                    dash: None,
                },
                Pass::Core => LineStyle {
                    width_px: core,
                    colour: class.core,
                    dash: None,
                },
            };
            canvas::polyline(pixmap, &points, &line);
        }
    }
    Ok(())
}

/// The outline of every building.
fn draw_buildings(
    pixmap: &mut Pixmap,
    input: &RenderInput<'_>,
    view: &View,
) -> Result<(), RenderError> {
    for (_, feature) in input.features.of_kind("building") {
        input.check_cancel()?;
        if let Geometry::Polygon(rings) = &feature.geometry
            && let Some(path) = metres_path(view, rings)
        {
            canvas::outline(pixmap, &path, style::ROOF_EDGE_PX, style::ROOF_EDGE);
        }
    }
    Ok(())
}

/// The wall's edge, its towers and its gates.
fn draw_wall(pixmap: &mut Pixmap, input: &RenderInput<'_>, view: &View) -> Result<(), RenderError> {
    input.check_cancel()?;
    let Some(wall) = input.world.value::<Wall>("wall") else {
        return Ok(());
    };
    if let Some(path) = polygon_path(view, &wall.band) {
        canvas::outline(pixmap, &path, style::WALL_EDGE_PX, style::WALL_EDGE);
    }
    for &tower in &wall.towers {
        style::TOWER.draw(pixmap, view.px(point_m(tower)));
    }
    for gate in &wall.gates {
        let mark = match gate.kind {
            GateKind::Gate => style::GATE,
            GateKind::WaterGate => style::WATER_GATE,
        };
        mark.draw(pixmap, view.px(point_m(gate.at)));
    }
    Ok(())
}

/// Every landmark as its mark with its generated name; a name goes where it covers no earlier
/// name, or is left out (`labels`).
fn draw_landmarks(
    pixmap: &mut Pixmap,
    input: &RenderInput<'_>,
    view: &View,
    face: &Face,
) -> Result<(), RenderError> {
    let mut placed = Labels::default();
    for (feature, at) in feats::points(input.features, "landmark") {
        input.check_cancel()?;
        let mark = style::landmark_mark(&feature.ty);
        let at = view.px(at);
        mark.draw(pixmap, at);
        if let Some(name) = feats::text(feature, "name") {
            let width = text::width(face, name, NAME_PX);
            if let Some(origin) = placed.place(at, f64::from(mark.size), width, NAME_PX) {
                truth::draw_name_at(pixmap, face, name, NAME_PX, origin)?;
            }
        }
    }
    Ok(())
}

/// The town's name (`site.name`) at the map's north-west corner, on a translucent box.
fn draw_town_name(
    pixmap: &mut Pixmap,
    input: &RenderInput<'_>,
    face: &Face,
) -> Result<(), RenderError> {
    let Some(site) = input.world.value::<Site>("site") else {
        return Ok(());
    };
    let top = to_f32(f64::from(TRUTH_TOP_PX));
    let origin = [TOWN_EDGE_PX, top + TOWN_EDGE_PX + TOWN_PX];
    let width = text::width(face, &site.name, TOWN_PX);
    let pad = 4.0;
    if let Some(rect) = Rect::from_xywh(
        origin[0] - pad,
        origin[1] - TOWN_PX * 0.8 - pad,
        width + 2.0 * pad,
        TOWN_PX + 2.0 * pad,
    ) {
        let path = PathBuilder::from_rect(rect);
        canvas::fill_alpha(pixmap, &path, TOWN_BOX, TOWN_BOX_ALPHA);
    }
    text::draw(pixmap, face, &site.name, TOWN_PX, origin, INK)
}

/// The legend: what the map has of streets, buildings, the wall, water, land use and landmarks.
pub(super) fn entries(input: &RenderInput<'_>) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(graph) = input.world.value::<StreetGraph>("street_graph") {
        for class in [
            StreetClass::MainStreet,
            StreetClass::Street,
            StreetClass::Lane,
        ] {
            if graph.edges.iter().any(|e| e.class == class) {
                let swatch = Swatch::Line(style::street_swatch(class));
                out.push(Entry::new(swatch, style::street(class).label));
            }
        }
    }
    if input.features.of_kind("building").next().is_some() {
        out.push(Entry::new(Swatch::Patch(style::ROOF), "building"));
    }
    if let Some(wall) = input.world.value::<Wall>("wall") {
        out.push(Entry::new(Swatch::Patch(style::WALL), "wall"));
        out.push(Entry::new(Swatch::Mark(style::TOWER), "tower"));
        for (kind, mark, label) in [
            (GateKind::Gate, style::GATE, "gate"),
            (GateKind::WaterGate, style::WATER_GATE, "water gate"),
        ] {
            if wall.gates.iter().any(|g| g.kind == kind) {
                out.push(Entry::new(Swatch::Mark(mark), label));
            }
        }
    }
    out.extend(water_entries(input));
    out.extend(land_entries(input));
    out.extend(legend::marks_of(
        input.features,
        "landmark",
        style::landmark_mark,
    ));
    out
}

/// Streams and rivers, then lakes, when the `water` raster has them.
fn water_entries(input: &RenderInput<'_>) -> Vec<Entry> {
    let Ok(water) = input.u8("water") else {
        return Vec::new();
    };
    let has = |codes: &[u8]| water.as_slice().iter().any(|c| codes.contains(c));
    let mut out = Vec::new();
    if has(&[style::WATER_STREAM, style::WATER_RIVER]) {
        out.push(Entry::new(Swatch::Patch(style::STREAM), "stream"));
    }
    if has(&[style::WATER_LAKE]) {
        out.push(Entry::new(Swatch::Patch(style::LAKE), "lake"));
    }
    out
}

/// The land uses the `fields` raster has: field, orchard, pasture, garden and plaza; yards and
/// open ground are plain ground and have no row.
fn land_entries(input: &RenderInput<'_>) -> Vec<Entry> {
    let Ok(fields) = input.u8("fields") else {
        return Vec::new();
    };
    [1_u8, 2, 3, 4, 7]
        .into_iter()
        .filter(|code| fields.as_slice().contains(code))
        .map(|code| {
            let used = style::land_use(code);
            Entry::new(Swatch::Patch(used.colour), used.label)
        })
        .collect()
}
