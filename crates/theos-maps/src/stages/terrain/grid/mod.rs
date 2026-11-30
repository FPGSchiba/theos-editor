//! The `grid` stage: the floor frame. It declares what each side of the map is and an optional
//! round outline and hole, and writes the `void` mask and the `fixed` cells (spec §5.2).

mod void;

use std::any::Any;

use serde::{Deserialize, Serialize};
use theos_map_format::{Circle, SideKind, Sides};

use crate::grid::Grid;
use crate::stage::{
    Check, LayerSpec, MapKind, ParamError, StageContext, StageError, StageReport, TypedStage,
};
use crate::world::{Layer, ValueType, WorldValue};

use void::void_mask;
#[cfg(test)]
pub(crate) use void::{SOUTH_OPEN, sides_for_edges};

/// The sides that drain: a `rim` or an `open` side drains, a `wall` is closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the four sides of a map, as the `frame` value defines them"
)]
pub struct Edges {
    /// Row 0 drains.
    pub north: bool,
    /// The last column drains.
    pub east: bool,
    /// The last row drains.
    pub south: bool,
    /// Column 0 drains.
    pub west: bool,
}

impl Edges {
    /// The sides of `sides` that drain.
    #[must_use]
    pub fn from_sides(sides: Sides) -> Self {
        let drains = |kind| kind != SideKind::Wall;
        Self {
            north: drains(sides.north),
            east: drains(sides.east),
            south: drains(sides.south),
            west: drains(sides.west),
        }
    }
}

/// The world value `frame`: the floor frame of the map.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FrameValue {
    /// The sides that drain (`rim` or `open`).
    pub drained: Edges,
    /// What each side is.
    pub sides: Sides,
    /// The outline in metres: centre = fraction * size, radius = km * 1000.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Circle>,
    /// The hole in metres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hole: Option<Circle>,
}

impl WorldValue for FrameValue {
    fn type_name(&self) -> &'static str {
        Self::NAME
    }
    fn canonical_json(&self) -> Result<serde_json::Value, theos_map_format::FormatError> {
        theos_map_format::json::to_checked_value(self)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl ValueType for FrameValue {
    const NAME: &'static str = "frame";
}

/// A circle of the recipe: centre as a fraction of the frame (G19), radius in km.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CircleParam {
    /// The centre `[x, y]` as fractions of the frame width and height.
    pub centre: [f64; 2],
    /// The radius in kilometres.
    pub radius_km: f64,
}

impl CircleParam {
    /// The circle in metres on a frame of `size_m`.
    fn in_metres(self, size_m: [f64; 2]) -> Circle {
        Circle {
            centre_m: [self.centre[0] * size_m[0], self.centre[1] * size_m[1]],
            radius_m: self.radius_km * 1000.0,
        }
    }

    /// Checks the bounds of the circle called `name`.
    fn check(self, check: Check<'_>, name: &str) -> Result<(), ParamError> {
        for component in self.centre {
            check.in_closed(&format!("{name}.centre"), component, -100.0, 100.0)?;
        }
        check.positive(&format!("{name}.radius_km"), self.radius_km)
    }
}

/// The parameters of `grid`. `sides` is required with all four keys.
#[derive(Debug, Deserialize, Serialize)]
pub struct GridParams {
    /// What each side of the floor is.
    pub sides: Sides,
    /// The circle outside which the floor is void.
    #[serde(default)]
    pub outline: Option<CircleParam>,
    /// The circle inside which the floor is void.
    #[serde(default)]
    pub hole: Option<CircleParam>,
}

/// The stage `grid`: raster domain, floor frame and base level.
pub struct GridStage;

impl TypedStage for GridStage {
    type Params = GridParams;
    const ID: &'static str = "grid";
    const SUMMARY: &'static str = "Raster domain and base level: what each side of the floor is \
        (rim, wall or open) and an optional round outline and hole; void cells and draining \
        sides are fixed.";
    const KINDS: &'static [MapKind] = &[MapKind::Terrain];

    fn reads(&self, _: &GridParams) -> Vec<LayerSpec> {
        Vec::new()
    }

    fn writes(&self, _: &GridParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("frame", FrameValue::NAME),
            LayerSpec::mask("fixed"),
            LayerSpec::mask("void"),
        ]
    }

    fn validate(&self, params: &mut GridParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        if let Some(outline) = params.outline {
            outline.check(check, "outline")?;
        }
        if let Some(hole) = params.hole {
            hole.check(check, "hole")?;
        }
        Ok(())
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &GridParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let (rows, cols) = (frame.rows, frame.cols);
        let size_m = frame.size_m();
        let outline = params.outline.map(|c| c.in_metres(size_m));
        let hole = params.hole.map(|c| c.in_metres(size_m));
        let drained = Edges::from_sides(params.sides);
        let void = void_mask(&frame, outline, hole);
        let mut fixed = Grid::filled(rows, cols, false);
        let mut floor = 0_usize;
        for r in 0..rows {
            for c in 0..cols {
                let is_void = void.get(r, c);
                floor += usize::from(!is_void);
                let on = is_void
                    || (drained.north && r == 0)
                    || (drained.south && r + 1 == rows)
                    || (drained.west && c == 0)
                    || (drained.east && c + 1 == cols);
                fixed.set(r, c, on);
            }
        }
        if floor == 0 {
            return Err(ctx.fail("no cell of the frame is floor"));
        }
        let value = FrameValue {
            drained,
            sides: params.sides,
            outline,
            hole,
        };
        ctx.write("frame", Layer::Value(Box::new(value)))?;
        ctx.write("fixed", Layer::Mask(fixed))?;
        ctx.write("void", Layer::Mask(void))?;
        Ok(StageReport::default())
    }
}

#[cfg(test)]
mod tests;
