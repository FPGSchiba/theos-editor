//! Check of a recipe's `[[levels]]` (spec P30 §5.2 item 14).

use std::collections::BTreeSet;

use theos_map_format::Level;
use theos_map_format::package::check_name;

use crate::kernels::geometry::lattice::{snap, to_m};
use crate::kind::KindTable;

/// Refuses `levels` of a recipe whose kind is described by `kind`: levels on a kind that does
/// not take them, fewer than two, an id the package format refuses, a repeated id, an elevation
/// that is not finite or off the 1/16 m lattice, and elevations that do not strictly rise.
///
/// No levels is always fine. Returns the reason; the plan reports it at `levels`.
pub(crate) fn check_levels(levels: &[Level], kind: &KindTable) -> Result<(), String> {
    if levels.is_empty() {
        return Ok(());
    }
    if !kind.levels {
        return Err(format!("`[[levels]]` is not allowed in {} maps", kind.kind));
    }
    if levels.len() < 2 {
        return Err(format!(
            "a map with levels needs at least two levels, got {}",
            levels.len()
        ));
    }
    let mut seen = BTreeSet::new();
    for level in levels {
        let id = level.id.as_str();
        check_name("level", id).map_err(|e| format!("level `{id}`: {e}"))?;
        if !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        {
            return Err(format!(
                "level id `{id}` must use only a-z, 0-9, `_` and `-`"
            ));
        }
        if !seen.insert(id) {
            return Err(format!("level id `{id}` is repeated"));
        }
        check_elevation(level)?;
    }
    if let Some(pair) = levels
        .windows(2)
        .find(|w| w[0].elevation_m >= w[1].elevation_m)
    {
        return Err(format!(
            "elevations must rise strictly from level to level, but `{}` ({} m) is not above `{}` ({} m)",
            pair[1].id, pair[1].elevation_m, pair[0].id, pair[0].elevation_m
        ));
    }
    Ok(())
}

/// The elevation of `level` is finite and a multiple of 1/16 m, the lattice of map geometry.
fn check_elevation(level: &Level) -> Result<(), String> {
    let m = level.elevation_m;
    let on_lattice = snap(m).is_ok_and(|units| to_m(units) - m == 0.0);
    if on_lattice {
        return Ok(());
    }
    Err(format!(
        "elevation of level `{}` must be a finite multiple of 1/16 m, got {m}",
        level.id
    ))
}
