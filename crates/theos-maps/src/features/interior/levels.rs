//! The parts of the interior features that exist only on a map with levels (P30 spec §5.11):
//! the `level` of every feature, the link features, and the critical route cut into one stretch
//! per level. On a map without levels every call here adds nothing.
//!
//! A link's point is the mean of the centres of its patch's cells, in metres, at the height of
//! its `from_level`. A route stretch's `length_m` is the length of its own line (the analysis's
//! `critical_path_m` is the whole route, with the climbs; no per-level split of it exists).

use std::collections::BTreeMap;

use theos_map_format::Level;

use crate::features::output::FeaturesError;
use crate::features::{Feature, FeatureHandle, Geometry, Prop};
use crate::kernels::num::to_f64;
use crate::rooms::{LinkKind, Passage, RoomGraph, RoomId};
use crate::stages::interior::crossings::read_world;
use crate::stages::interior::links::level_of;
use crate::stages::interior::playability_core::Analysis;
use crate::stages::interior::playability_links::Crossing;
use crate::world::World;

/// The levels of an interior world, its graph and the links between the levels.
pub(super) struct Stacked<'a> {
    levels: &'a [Level],
    graph: &'a RoomGraph,
    cell_m: f64,
    crossings: Vec<Crossing>,
}

impl<'a> Stacked<'a> {
    /// The levels, graph and links of `world`; nothing to add when it has no levels.
    pub(super) fn new(world: &'a World, graph: &'a RoomGraph) -> Self {
        Self {
            levels: world.levels(),
            graph,
            cell_m: world.frame().cell_m,
            crossings: read_world(world, graph),
        }
    }

    /// Whether the map has levels.
    pub(super) fn is_on(&self) -> bool {
        !self.levels.is_empty()
    }

    /// The index of the level of `room`.
    fn index(&self, room: RoomId) -> usize {
        usize::from(level_of(self.graph, room).unwrap_or(0))
    }

    /// The id of the level of `room`; `None` on a map without levels.
    pub(super) fn level_id(&self, room: RoomId) -> Option<&'a str> {
        self.levels.get(self.index(room)).map(|l| l.id.as_str())
    }

    /// The two rooms `a` and `b` of a link, the one on the lower level first. Room ids do not
    /// follow levels, so this is not always `(a, b)`.
    pub(super) fn lower_first(&self, a: RoomId, b: RoomId) -> (RoomId, RoomId) {
        if self.index(b) < self.index(a) {
            (b, a)
        } else {
            (a, b)
        }
    }

    /// The elevation of level `index`, metres.
    fn elevation(&self, index: usize) -> f64 {
        self.levels.get(index).map_or(0.0, |l| l.elevation_m)
    }

    /// Sets `level` to the level of `room`; nothing on a map without levels.
    pub(super) fn tag(&self, props: &mut BTreeMap<String, Prop>, room: RoomId) {
        if let Some(id) = self.level_id(room) {
            props.insert("level".to_owned(), Prop::Text(id.to_owned()));
        }
    }

    /// The position in the list of links of the link that is connection `connection`.
    pub(super) fn link_of(&self, connection: usize) -> Option<usize> {
        self.crossings
            .iter()
            .position(|x| x.connection == connection)
    }

    /// The link features, in connection order. `connection` names the feature of connection `i`.
    ///
    /// # Errors
    /// [`FeaturesError::MissingLayer`] for a link whose cells the `links` rasters do not hold.
    pub(super) fn links(
        &self,
        room: &impl Fn(RoomId) -> FeatureHandle,
        connection: &impl Fn(usize) -> FeatureHandle,
    ) -> Result<Vec<Feature>, FeaturesError> {
        let mut out = Vec::with_capacity(self.crossings.len());
        for x in &self.crossings {
            let Some(c) = self.graph.connections.get(x.connection) else {
                continue;
            };
            let (ty, first, second) = match c.kind {
                Passage::Link(LinkKind::Stair) => ("stair", x.lower.1, x.upper.1),
                Passage::Link(LinkKind::Ladder) => ("ladder", x.lower.1, x.upper.1),
                Passage::Link(LinkKind::Lift) => ("lift", x.lower.1, x.upper.1),
                Passage::Drop { from } => ("drop", from, if from == c.a { c.b } else { c.a }),
                Passage::Open | Passage::Locked(_) => continue,
            };
            let at = self.centre(&x.cells)?;
            let id = |r: RoomId| self.level_id(r).unwrap_or_default().to_owned();
            let props = BTreeMap::from([
                ("from_level".to_owned(), Prop::Text(id(first))),
                ("to_level".to_owned(), Prop::Text(id(second))),
                ("level".to_owned(), Prop::Text(id(first))),
                (
                    "rooms".to_owned(),
                    Prop::Refs(vec![room(first), room(second)]),
                ),
                ("connection".to_owned(), Prop::Ref(connection(x.connection))),
            ]);
            out.push(Feature {
                kind: "link",
                ty: ty.to_owned(),
                geometry: Geometry::PointZ([at[0], at[1], self.elevation(self.index(first))]),
                props,
            });
        }
        Ok(out)
    }

    /// The mean of the centres of `cells` in metres.
    fn centre(&self, cells: &[(u32, u32)]) -> Result<[f64; 2], FeaturesError> {
        if cells.is_empty() {
            return Err(FeaturesError::MissingLayer { name: "links" });
        }
        let n = to_f64(cells.len());
        let (row, col) = cells.iter().fold((0.0, 0.0), |(r, c), &(row, col)| {
            (r + f64::from(row) + 0.5, c + f64::from(col) + 0.5)
        });
        Ok([col / n * self.cell_m, row / n * self.cell_m])
    }

    /// The critical route as one feature per stretch on one level, numbered `part` from 1.
    pub(super) fn routes(
        &self,
        analysis: &Analysis,
        room: &impl Fn(RoomId) -> FeatureHandle,
    ) -> Vec<Feature> {
        analysis
            .route_stretches
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let level = usize::from(s.level);
                let z = self.elevation(level);
                let line: Vec<[f64; 3]> = s
                    .points
                    .iter()
                    .map(|&(r, c)| {
                        let x = (f64::from(c) + 0.5) * self.cell_m;
                        let y = (f64::from(r) + 0.5) * self.cell_m;
                        [x, y, z]
                    })
                    .collect();
                let length: f64 = line
                    .windows(2)
                    .map(|w| libm::hypot(w[1][0] - w[0][0], w[1][1] - w[0][1]))
                    .sum();
                let id = self.levels.get(level).map_or("", |l| l.id.as_str());
                let props = BTreeMap::from([
                    (
                        "rooms".to_owned(),
                        Prop::Refs(s.rooms.iter().map(|&r| room(r)).collect()),
                    ),
                    ("length_m".to_owned(), Prop::Num(length)),
                    (
                        "part".to_owned(),
                        Prop::Int(i64::try_from(i + 1).unwrap_or(i64::MAX)),
                    ),
                    ("level".to_owned(), Prop::Text(id.to_owned())),
                ]);
                Feature {
                    kind: "route",
                    ty: "critical".to_owned(),
                    geometry: Geometry::Line(line),
                    props,
                }
            })
            .collect()
    }
}
