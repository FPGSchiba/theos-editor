//! The `base` render of a settlement (spec §5.15): frame-exact, two pixels per cell, no symbols
//! and no text; it never loads a font.
//!
//! Per pixel, from the cell the pixel lies in: a roof where the `buildings` raster says so, else
//! the street surface of the `streets` class, else water, else the land use of `fields` shaded by
//! the hillshade of `height` (sampled at the pixel, as terrain's `base` does). The wall's band is
//! filled last, anti-aliased, as a polygon.

use tiny_skia::Pixmap;

use super::super::canvas::{self, PX_PER_CELL, sample};
use super::super::palette::{self, Rgb};
use super::super::shade::shading;
use super::super::view::View;
use super::{polygon_path, style};
use crate::grid::Grid;
use crate::render::{RenderError, RenderInput};
use crate::stages::settlement::values::Wall;

/// The rasters `base` draws.
struct Layers<'a> {
    height: &'a Grid<f64>,
    water: &'a Grid<u8>,
    streets: &'a Grid<u8>,
    buildings: &'a Grid<u8>,
    fields: &'a Grid<u8>,
}

impl<'a> Layers<'a> {
    fn read(input: &RenderInput<'a>) -> Result<Self, RenderError> {
        Ok(Self {
            height: input.f64("height")?,
            water: input.u8("water")?,
            streets: input.u8("streets")?,
            buildings: input.u8("buildings")?,
            fields: input.u8("fields")?,
        })
    }

    /// The colour of cell `(r, c)` where it is flat: roof, street or water; `None` for ground.
    fn flat(&self, r: usize, c: usize) -> Option<Rgb> {
        if self.buildings.get(r, c) != 0 {
            return Some(style::ROOF);
        }
        if let Some(surface) = style::surface(self.streets.get(r, c)) {
            return Some(surface);
        }
        match self.water.get(r, c) {
            style::WATER_STREAM | style::WATER_RIVER => Some(style::STREAM),
            style::WATER_LAKE => Some(style::LAKE),
            _ => None,
        }
    }
}

/// Draws `base`.
pub(crate) fn base(input: &RenderInput<'_>) -> Result<Pixmap, RenderError> {
    input.check_cancel()?;
    let layers = Layers::read(input)?;
    let frame = *input.world.frame();
    let mut pixmap = canvas::pixmap(&frame)?;
    let shade = shading(layers.height, frame.cell_m);
    for (y, row) in canvas::rows_mut(&mut pixmap).enumerate() {
        input.check_cancel()?;
        let r = y / PX_PER_CELL;
        for (x, px) in row.iter_mut().enumerate() {
            let c = x / PX_PER_CELL;
            let colour = layers.flat(r, c).unwrap_or_else(|| {
                let ground = palette::unit(style::land_use(layers.fields.get(r, c)).colour);
                palette::rgb(palette::scale(ground, sample(&shade, y, x)))
            });
            canvas::put(px, colour);
        }
    }
    draw_wall(&mut pixmap, input)?;
    Ok(pixmap)
}

/// Fills the wall's band, if the world has a wall.
fn draw_wall(pixmap: &mut Pixmap, input: &RenderInput<'_>) -> Result<(), RenderError> {
    input.check_cancel()?;
    if let Some(wall) = input.world.value::<Wall>("wall") {
        let view = View::new(input.world.frame(), [0.0, 0.0]);
        if let Some(path) = polygon_path(&view, &wall.band) {
            canvas::fill(pixmap, &path, style::WALL);
        }
    }
    Ok(())
}
