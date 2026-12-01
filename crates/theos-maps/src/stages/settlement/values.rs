//! The world values the settlement stages pass on (spec P29 §5.3–§5.8): the site, the entries,
//! the rivers, the centre, the zones and the wall. Each is hashed as canonical JSON; geometry is
//! on the lattice.

use crate::kernels::geometry::lattice::{Point, Polygon, Ring};
use crate::world::world_value;
use serde::{Deserialize, Serialize};

/// The class of a settlement, smallest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettlementClass {
    /// A hamlet.
    Hamlet,
    /// A village.
    Village,
    /// A town.
    Town,
    /// A city.
    City,
}

impl SettlementClass {
    /// The class a table name stands for, `None` for a name that is no class.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Hamlet, Self::Village, Self::Town, Self::City]
            .into_iter()
            .find(|c| c.as_str() == name)
    }

    /// The class name as the class table spells it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hamlet => "hamlet",
            Self::Village => "village",
            Self::Town => "town",
            Self::City => "city",
        }
    }
}

/// The settlement the map is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Site {
    /// Where it lies.
    pub at: Point,
    /// Its class.
    pub class: SettlementClass,
    /// Its name.
    pub name: String,
    /// Its population, when known.
    pub population: Option<i64>,
    /// The radius of the built-up area, m.
    pub r_built_m: f64,
    /// The parent feature it stands for, when there is one.
    pub feature: Option<String>,
}
world_value!(Site, "site");

/// Where a road of the parent map enters the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Where it crosses the window's edge.
    pub at: Point,
    /// The road's class in the parent.
    pub class: String,
    /// The parent road feature, when there is one.
    pub road: Option<String>,
    /// The unit step pointing into the window from the edge the road crosses, `[dx, dy]` with x
    /// east and y south: `[1, 0]` on the west edge, `[-1, 0]` on the east edge, `[0, 1]` on the
    /// north edge and `[0, -1]` on the south edge.
    pub inward: [i32; 2],
}

/// The entries of a window, in a fixed order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entries {
    /// The entries.
    pub entries: Vec<Entry>,
}
world_value!(Entries, "entries");

/// A river of the parent map in the child's lattice. `width_m` and `discharge_m3s` hold one
/// value per vertex of `line`; the stage that produces it asserts this.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RiverLine {
    /// The centre line.
    pub line: Vec<Point>,
    /// The width at each vertex, m.
    pub width_m: Vec<f64>,
    /// The discharge at each vertex, m³/s.
    pub discharge_m3s: Vec<f64>,
}

/// The rivers that cross the window (L15).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rivers {
    /// The rivers.
    pub rivers: Vec<RiverLine>,
}
world_value!(Rivers, "rivers");

/// The centre of the settlement and its square.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Centre {
    /// The centre point.
    pub at: Point,
    /// The square or market place, written by `site_plan`.
    pub square: Polygon,
}
world_value!(Centre, "centre");

/// A ring of land use around the centre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    /// The zone's name.
    pub name: String,
    /// The inner radius, m.
    pub inner_m: f64,
    /// The outer radius, m; `None` for the frame (everything beyond `inner_m`).
    pub outer_m: Option<f64>,
}

/// The zones, innermost first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zones {
    /// The zones.
    pub zones: Vec<Zone>,
}
world_value!(Zones, "zones");

/// The reach of a zone as a recipe gives it (§5.6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoneSpec {
    /// A radius in metres.
    Metres(f64),
    /// A share of the built-up radius.
    Share(f64),
}

/// What passes a gate of the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateKind {
    /// A street.
    Gate,
    /// A river.
    WaterGate,
}

/// A gate in the wall (spec §5.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gate {
    /// Where the street or river crosses the ring.
    pub at: Point,
    /// What passes it.
    pub kind: GateKind,
    /// For a street gate, the line id of the main street through it ([`Edge::id`]): the
    /// street is split at the gate, and both parts keep the line id, which never changes (ruling
    /// P3); Task 28's feature build resolves it to the street's feature.
    ///
    /// [`Edge::id`]: crate::stages::settlement::graph::Edge::id
    pub edge: Option<u32>,
}

/// The town wall (spec §5.8), written by `wall`; the street stages after it cross it only at
/// its street gates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    /// The wall's centre line, a closed ring.
    pub ring: Ring,
    /// The wall's footprint: the ring widened by `thickness_m`.
    pub band: Polygon,
    /// The wall's thickness, m.
    pub thickness_m: f64,
    /// The wall's height, m.
    pub height_m: f64,
    /// The gates.
    pub gates: Vec<Gate>,
    /// The towers.
    pub towers: Vec<Point>,
}
world_value!(Wall, "wall");

/// A block between streets (spec §5.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    /// The block, inset from the streets and the wall around it.
    pub polygon: Polygon,
    /// For each side of the outer ring (the side from point `i` to point `i + 1`), the line id
    /// of the street it faces ([`Edge::id`]), or `None` for a side on the wall, the water, the
    /// square or the zone's edge.
    ///
    /// [`Edge::id`]: crate::stages::settlement::graph::Edge::id
    pub sides: Vec<Option<u32>>,
    /// Open ground: too small, or with no street frontage; plots are not cut from it.
    pub open: bool,
}

/// The blocks of the town, ordered by the first lattice point of their outer ring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocks {
    /// The blocks.
    pub blocks: Vec<Block>,
}
world_value!(Blocks, "blocks");

/// What a parcel is used for (spec §5.14's parcel types).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParcelUse {
    /// A house plot facing a street.
    House,
    /// A landmark's plot, merged from house plots by `buildings`.
    Landmark,
    /// A yard behind a house plot, without street access.
    Yard,
    /// A garden without street access, larger than the house plot it touches most.
    Garden,
    /// The centre square.
    Plaza,
    /// Open ground: a block too small or without frontage.
    Open,
}

/// The [`Parcel::block`] of a parcel that lies in no block: the plaza.
pub const NO_BLOCK: u32 = u32::MAX;

/// A parcel (spec §5.10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parcel {
    /// The parcel's outline.
    pub polygon: Polygon,
    /// What it is used for.
    pub use_: ParcelUse,
    /// The line id of the street it faces ([`Edge::id`]), `None` for a parcel without access.
    ///
    /// [`Edge::id`]: crate::stages::settlement::graph::Edge::id
    pub street: Option<u32>,
    /// The index of its block in [`Blocks::blocks`], [`NO_BLOCK`] for the plaza.
    pub block: u32,
}

/// The parcels of the town, by block, then by the first lattice point of their outer ring; the
/// plaza last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parcels {
    /// The parcels.
    pub parcels: Vec<Parcel>,
}
world_value!(Parcels, "parcels");

/// A landmark the `buildings` stage found no place for, with the reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbsentLandmark {
    /// The landmark's type.
    #[serde(rename = "type")]
    pub ty: String,
    /// Why it has no place.
    pub reason: String,
}

/// The landmarks of the recipe, written by `buildings` (ruling P7): `settlement_metrics` counts
/// the required ones without a place from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandmarkPlan {
    /// The landmark types of the recipe, in its order.
    pub landmarks: Vec<String>,
    /// The types the recipe marks required.
    pub required: Vec<String>,
    /// The landmarks without a place, in the recipe's order.
    pub absent: Vec<AbsentLandmark>,
}
world_value!(LandmarkPlan, "landmark_plan");

#[cfg(test)]
mod tests;
