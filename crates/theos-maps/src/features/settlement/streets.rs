//! The street features: one `LineString` per line of the street graph.

use std::collections::BTreeMap;

use super::{props, push};
use crate::features::output::Assembly;
use crate::features::{Feature, FeatureHandle, Geometry, Prop};
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::stages::settlement::graph::{Edge, StreetClass, StreetGraph};
use crate::world::World;

/// The type of a street class.
fn type_of(class: StreetClass) -> &'static str {
    match class {
        StreetClass::Lane => "lane",
        StreetClass::Street => "street",
        StreetClass::MainStreet => "main-street",
    }
}

/// The ground height at `p`, m; 0 for a world without `height`.
fn ground(world: &World, p: Point) -> f64 {
    world
        .f64("height")
        .and_then(|h| h.as_slice().get(world.frame().index_at_m(point_m(p))))
        .copied()
        .unwrap_or(0.0)
}

/// The length of a polyline, m.
fn length_m(line: &[[f64; 2]]) -> f64 {
    line.windows(2)
        .map(|pair| libm::hypot(pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]))
        .sum()
}

/// A run of the parts of one line that follow each other.
struct Run<'a> {
    first: &'a Edge,
    last: &'a Edge,
    points: Vec<Point>,
}

/// The runs of a line's `parts` (in part order): a part that starts where the last ended extends
/// the run; a gap, left by a removed part, starts a new one.
fn runs<'a>(parts: &[&'a Edge]) -> Vec<Run<'a>> {
    let mut runs: Vec<Run<'a>> = Vec::new();
    for &edge in parts {
        match runs.last_mut() {
            Some(run) if run.last.b == edge.a => {
                run.points.extend(edge.line.iter().skip(1));
                run.last = edge;
            }
            _ => runs.push(Run {
                first: edge,
                last: edge,
                points: edge.line.clone(),
            }),
        }
    }
    runs
}

/// Adds one street feature per run of every line, in line order, and returns the first feature
/// of each line by its line id ([`Edge::id`]).
///
/// The properties are `from` and `to` (the end nodes as `node-<id>`), `width_m`, `length_m`,
/// `bridge`, and for a main street `entry`. A line has one class, width and bridge flag, so its
/// first part speaks for it.
pub(super) fn add(
    assembly: &mut Assembly,
    graph: &StreetGraph,
    world: &World,
) -> BTreeMap<u32, FeatureHandle> {
    let mut lines: BTreeMap<u32, Vec<&Edge>> = BTreeMap::new();
    for edge in &graph.edges {
        lines.entry(edge.id).or_default().push(edge);
    }
    let mut by_line = BTreeMap::new();
    for (id, mut parts) in lines {
        parts.sort_by_key(|e| e.part);
        for run in runs(&parts) {
            let metres: Vec<[f64; 2]> = run.points.iter().map(|&p| point_m(p)).collect();
            let head = run.first;
            let mut p = props([
                ("from", Prop::Text(format!("node-{}", head.a))),
                ("to", Prop::Text(format!("node-{}", run.last.b))),
                ("width_m", Prop::Num(head.width_m)),
                ("length_m", Prop::Num(length_m(&metres))),
                ("bridge", Prop::Bool(head.bridge)),
            ]);
            if let (StreetClass::MainStreet, Some(entry)) = (head.class, &head.entry) {
                p.insert("entry".to_owned(), Prop::Text(entry.clone()));
            }
            let line = run
                .points
                .iter()
                .zip(&metres)
                .map(|(&q, m)| [m[0], m[1], ground(world, q)])
                .collect();
            let handle = push(
                assembly,
                Feature {
                    kind: "street",
                    ty: type_of(head.class).to_owned(),
                    geometry: Geometry::Line(line),
                    props: p,
                },
            );
            by_line.entry(id).or_insert(handle);
        }
    }
    by_line
}
