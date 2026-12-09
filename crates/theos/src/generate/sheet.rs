//! The contact sheet of a run: the first PNG of every done seed, labelled `s<seed>`.

use std::path::{Path, PathBuf};

use anyhow::Context;
use theos_maps::render::contact_sheet;
use theos_studio::generate::run::{RunFile, SeedFile, SeedState};

/// The file name of the sheet in the run folder.
pub(crate) const SHEET: &str = "contact-sheet.png";

/// The tiles columns.
const COLUMNS: usize = 4;

/// The path of the PNG that stands for `seed`: role `base`, else `truth`, else the first `.png`
/// output in the manifest's order. `None` when it has no PNG.
fn tile_of(seed: &SeedFile) -> Option<&str> {
    let is_png = |path: &&String| path.to_ascii_lowercase().ends_with(".png");
    ["base", "truth"]
        .iter()
        .filter_map(|role| seed.outputs.get(*role))
        .find(is_png)
        .or_else(|| seed.outputs.values().find(is_png))
        .map(String::as_str)
}

/// The tiles of the done seeds of `run`, whose files are below `folder`.
fn tiles(run: &RunFile, folder: &Path) -> Vec<(String, PathBuf)> {
    run.seeds
        .iter()
        .filter(|seed| seed.state == SeedState::Done)
        .filter_map(|seed| Some((format!("s{}", seed.seed), folder.join(tile_of(seed)?))))
        .collect()
}

/// Writes `<folder>/contact-sheet.png`; `None` when no seed has a PNG, so there is no sheet.
///
/// # Errors
/// A tile cannot be read or the sheet cannot be written.
pub(crate) fn write(run: &RunFile, folder: &Path) -> anyhow::Result<Option<PathBuf>> {
    let tiles = tiles(run, folder);
    if tiles.is_empty() {
        return Ok(None);
    }
    let path = folder.join(SHEET);
    contact_sheet(&tiles, COLUMNS, &path).context("cannot write the contact sheet")?;
    Ok(Some(path))
}
