//! The zone a street stage fills (spec P29 §5.3, §5.7): a ring of `zones` around the centre,
//! or the whole frame when the stage names none. Shared by `organic_streets` and
//! `planned_streets`.

use crate::kernels::geometry::lattice::{Point, point_m};
use crate::stage::{StageContext, StageError};
use crate::stages::settlement::values::{Centre, Zone, Zones};
use crate::world::MapFrame;

/// The points of a zone: distance from the zone's centre in `[inner_m, outer_m)`.
#[derive(Debug, Clone)]
pub(crate) struct ZoneArea {
    /// The centre, m.
    centre: [f64; 2],
    /// The inner radius, m.
    inner: f64,
    /// The outer radius, m; infinite for the frame.
    outer: f64,
}

impl ZoneArea {
    /// The whole frame.
    pub(crate) fn everywhere() -> Self {
        Self {
            centre: [0.0, 0.0],
            inner: 0.0,
            outer: f64::INFINITY,
        }
    }

    /// The ring of `zone` around `centre`.
    pub(crate) fn ring(zone: &Zone, centre: Point) -> Self {
        Self {
            centre: point_m(centre),
            inner: zone.inner_m,
            outer: zone.outer_m.unwrap_or(f64::INFINITY),
        }
    }

    /// Whether the centre of `cell` lies in the zone.
    pub(crate) fn holds(&self, frame: &MapFrame, cell: usize) -> bool {
        self.holds_m(frame.index_centre_m(cell))
    }

    /// Whether the point `[x, y]` m lies in the zone.
    pub(crate) fn holds_m(&self, at: [f64; 2]) -> bool {
        if self.outer.is_infinite() && self.inner <= 0.0 {
            return true;
        }
        let d = libm::hypot(at[0] - self.centre[0], at[1] - self.centre[1]);
        d >= self.inner && d < self.outer
    }
}

/// The zone named `name` of the world's `zones`, around the world's `centre`; the whole frame
/// without a name.
///
/// # Errors
/// A stage failure naming the zone when `zones` has none of that name, and the errors of
/// reading `zones` and `centre`.
pub(crate) fn zone_area(
    ctx: &StageContext<'_>,
    name: Option<&str>,
) -> Result<ZoneArea, StageError> {
    let Some(name) = name else {
        return Ok(ZoneArea::everywhere());
    };
    let zones = ctx.value::<Zones>("zones")?;
    let zone = zones.zones.iter().find(|z| z.name == name).ok_or_else(|| {
        ctx.fail(format!(
            "the zone `{name}` is not one of the zones of site_plan"
        ))
    })?;
    Ok(ZoneArea::ring(zone, ctx.value::<Centre>("centre")?.at))
}
