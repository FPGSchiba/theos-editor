//! The parity metrics of a finished world (spec §5.14): [`PATHS`], the summary paths that exist
//! whatever stages a recipe holds, and their values computed from the world as 0.3.0 did. The
//! path constants are the one spelling of each path; the constraints, the summary and the title
//! line of `truth` use them.

/// The relief of `height`, m.
pub const RELIEF: &str = "elevation_m.relief";
/// The share of lake cells, percent.
pub const LAKE_PCT: &str = "lake_pct";
/// The share of river cells outside lakes, percent.
pub const RIVERS_PCT: &str = "rivers_pct";
/// The share of cells with a vegetation density above 0.5, percent.
pub const VEGETATION_COVER_PCT: &str = "vegetation_cover_pct";
/// The median precipitation, mm/yr.
pub const PRECIP_MEDIAN: &str = "precip_mm_yr.median";
/// The share of void cells (outside the outline or inside the hole), percent, two decimals.
pub const VOID_PCT: &str = "void_pct";
/// The walk from the first Chime to the second, minutes: the `travel` stage's metric.
pub const CHIME_WALK: &str = "travel.chime_to_chime_min";

/// The summary paths a constraint may name besides `features.<type>` and `stages.<id>.<metric>`.
/// [`CHIME_WALK`] counts only when a `travel` stage is planned.
pub const PATHS: &[&str] = &[
    RELIEF,
    LAKE_PCT,
    RIVERS_PCT,
    VEGETATION_COVER_PCT,
    PRECIP_MEDIAN,
    CHIME_WALK,
    VOID_PCT,
];

use std::collections::BTreeMap;

use serde_json::Value;
use theos_map_format::FormatError;
use theos_map_format::json::to_checked_value;

use crate::grid::Grid;
use crate::kernels::num::{canonical, round_to, to_f64};
use crate::kernels::stats::median;
use crate::stage::Metrics;
use crate::stages::terrain::climate::Climate;
use crate::stages::terrain::travel::CHIME_TO_CHIME_MIN;
use crate::world::World;

/// The share of `true` cells in percent: `count / cells * 100`, as numpy's `mean() * 100`.
fn share_pct(cells: impl Iterator<Item = bool>, total: usize) -> f64 {
    to_f64(cells.filter(|&c| c).count()) / to_f64(total) * 100.0
}

/// The lowest and highest value of a grid over the cells `keep` accepts; `None` when none is.
fn extent(grid: &Grid<f64>, keep: &impl Fn(usize) -> bool) -> Option<(f64, f64)> {
    let mut it = grid
        .as_slice()
        .iter()
        .enumerate()
        .filter(|&(i, _)| keep(i))
        .map(|(_, &v)| v);
    let first = it.next()?;
    Some(it.fold((first, first), |(lo, hi), v| {
        (
            crate::kernels::num::min(lo, v),
            crate::kernels::num::max(hi, v),
        )
    }))
}

/// The precipitation field in mm/yr: `climate.fields.precipitation` when the climate holds it,
/// else the fields computed from the height and not written (ruling P2, as `elements` does).
pub(crate) fn precipitation(world: &World) -> Option<Grid<f64>> {
    let climate = world.value::<Climate>("climate")?;
    let height = world.f64("height")?;
    Some(
        climate
            .fields_of(height, world.frame())
            .into_owned()
            .precipitation,
    )
}

/// The parity metrics of a finished world, as an object keyed by dotted summary path (0.3.0's
/// definitions, `terrain.py`): `elevation_m.relief` is `int(max - min)` of `height` (truncated,
/// line 234); `lake_pct` and `rivers_pct` are the shares of `lake` cells and of `river` cells
/// outside lakes over all cells, two decimals (lines 282 and 284); `vegetation_cover_pct` is the
/// share of `vegetation > 0.5`, one decimal (line 299); `precip_mm_yr.median` is
/// `int(median(precipitation))` (line 280); `travel.chime_to_chime_min` is the `travel` stage's
/// metric, one decimal. Void cells are left out of every measure and `void_pct` is their share
/// of all cells, two decimals (present when a `void` mask exists). A metric whose input is absent is left out, never 0. The object is built
/// by the checked conversion, as every number bound for JSON is.
///
/// # Errors
/// [`FormatError::JsonNotFinite`] when a metric is NaN or an infinity (spec §5.13), as a relief
/// beyond the range of `f64` would be.
pub(crate) fn compute(world: &World, travel: Option<&Metrics>) -> Result<Value, FormatError> {
    let mut out: BTreeMap<&'static str, f64> = BTreeMap::new();
    let mut put = |path: &'static str, value: f64| {
        out.insert(path, value);
    };
    // Void cells are left out of every measure (spec §5.7); without a void mask all cells count.
    let void = world.mask("void").map(Grid::as_slice);
    let on_floor = |i: usize| !void.is_some_and(|v| v[i]);
    let floor_total = (0..world.frame().rows * world.frame().cols)
        .filter(|&i| on_floor(i))
        .count();
    if let Some(void) = void {
        let n = void.iter().filter(|&&v| v).count();
        put(
            VOID_PCT,
            round_to(to_f64(n) / to_f64(void.len()) * 100.0, 100.0),
        );
    }
    if let Some((lo, hi)) = world.f64("height").and_then(|h| extent(h, &on_floor)) {
        put(RELIEF, canonical((hi - lo).trunc()));
    }
    let lake = world.mask("lake");
    if floor_total > 0 {
        if let Some(lake) = lake {
            let cells = lake
                .as_slice()
                .iter()
                .enumerate()
                .filter(|&(i, _)| on_floor(i))
                .map(|(_, &l)| l);
            put(LAKE_PCT, round_to(share_pct(cells, floor_total), 100.0));
        }
        if let Some(river) = world.mask("river") {
            let lakes = lake.map(Grid::as_slice);
            let wet = river
                .as_slice()
                .iter()
                .enumerate()
                .filter(|&(i, _)| on_floor(i))
                .map(|(i, &r)| r && !lakes.is_some_and(|l| l[i]));
            put(RIVERS_PCT, round_to(share_pct(wet, floor_total), 100.0));
        }
        if let Some(vegetation) = world.f64("vegetation") {
            let covered = vegetation
                .as_slice()
                .iter()
                .enumerate()
                .filter(|&(i, _)| on_floor(i))
                .map(|(_, &v)| v > 0.5);
            put(
                VEGETATION_COVER_PCT,
                round_to(share_pct(covered, floor_total), 10.0),
            );
        }
    }
    let floor_precipitation = precipitation(world).map(|p| {
        p.as_slice()
            .iter()
            .enumerate()
            .filter(|&(i, _)| on_floor(i))
            .map(|(_, &v)| v)
            .collect::<Vec<f64>>()
    });
    if let Some(m) = floor_precipitation.and_then(|p| median(&p).ok()) {
        put(PRECIP_MEDIAN, canonical(m.trunc()));
    }
    if let Some(&minutes) = travel.and_then(|t| t.0.get(CHIME_TO_CHIME_MIN)) {
        put(CHIME_WALK, round_to(minutes, 10.0));
    }
    to_checked_value(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Grid;
    use crate::stages::terrain::climate::{Climate, ClimateFields, ClimateParams};
    use crate::world::{Layer, MapFrame};

    const N: usize = 4;

    fn grid(f: impl Fn(usize) -> f64) -> Grid<f64> {
        Grid::from_vec(N, N, (0..N * N).map(f).collect()).unwrap()
    }

    fn mask(cells: &[usize]) -> Layer {
        Layer::Mask(Grid::from_vec(N, N, (0..N * N).map(|i| cells.contains(&i)).collect()).unwrap())
    }

    /// A 4 x 4 world: relief 1134.9 m, 1 lake cell, 5 river cells (one of them in the lake),
    /// 1 vegetated cell and a precipitation whose middle values are 700 and 803.
    fn world(with_climate: bool, with_vegetation: bool) -> World {
        let mut w = World::new(MapFrame {
            rows: N,
            cols: N,
            cell_m: 100.0,
        });
        let height = grid(|i| {
            if i == 5 {
                1234.9
            } else {
                100.0 + crate::kernels::num::to_f64(i)
            }
        });
        w.insert("height", Layer::F64(height)).unwrap();
        w.insert("lake", mask(&[0])).unwrap();
        w.insert("river", mask(&[0, 1, 2, 3, 4])).unwrap();
        if with_vegetation {
            w.insert(
                "vegetation",
                Layer::F64(grid(|i| if i == 7 { 0.9 } else { 0.5 })),
            )
            .unwrap();
        }
        if with_climate {
            let precipitation =
                grid(|i| 100.0 * crate::kernels::num::to_f64(i) + if i >= 8 { 3.0 } else { 0.0 });
            let zero = grid(|_| 0.0);
            let climate = Climate {
                params: ClimateParams::default(),
                fields: Some(ClimateFields {
                    precipitation,
                    pet: zero.clone(),
                    aet: zero.clone(),
                    runoff: zero,
                }),
            };
            w.insert("climate", Layer::Value(Box::new(climate)))
                .unwrap();
        }
        w
    }

    fn num(v: &Value, key: &str) -> f64 {
        v.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN)
    }

    #[test]
    fn metrics_follow_0_3_0s_definitions() {
        let m = compute(&world(true, true), None).unwrap();
        // int(max - min): truncated, not rounded (terrain.py:234).
        assert!((num(&m, "elevation_m.relief") - 1134.0).abs() < 1e-12);
        assert!((num(&m, "lake_pct") - 6.25).abs() < 1e-12);
        // 1 vegetated cell of 16 is 6.25, rounded half to even at one decimal (terrain.py:299).
        assert!((num(&m, "vegetation_cover_pct") - 6.2).abs() < 1e-12);
        // int(median): middle values 700 and 803, 751.5 -> truncated.
        assert!((num(&m, "precip_mm_yr.median") - 751.0).abs() < 1e-12);
    }

    #[test]
    fn a_share_with_a_third_decimal_rounds_to_two() {
        let mut w = World::new(MapFrame {
            rows: 3,
            cols: 3,
            cell_m: 100.0,
        });
        let cells = (0..9).map(|i| i < 3).collect();
        w.insert("lake", Layer::Mask(Grid::from_vec(3, 3, cells).unwrap()))
            .unwrap();
        // 3 / 9 * 100 = 33.333...
        assert!((num(&compute(&w, None).unwrap(), "lake_pct") - 33.33).abs() < 1e-12);
    }

    #[test]
    fn river_share_counts_rivers_outside_lakes_over_all_cells() {
        let m = compute(&world(true, true), None).unwrap();
        // cells 1-4 are river outside the lake: 4 / 16.
        assert!((num(&m, "rivers_pct") - 25.0).abs() < 1e-12);
    }

    #[test]
    fn the_chime_walk_comes_from_travel() {
        let w = world(true, true);
        let mut travel = Metrics::default();
        travel.0.insert("chime_to_chime_min".to_owned(), 12.34);
        let m = compute(&w, Some(&travel)).unwrap();
        assert!((num(&m, "travel.chime_to_chime_min") - 12.3).abs() < 1e-12);
        // Final review round 4, class K: `compute` writes every path of `PATHS` and no other.
        let full = compute(&world(true, true), Some(&travel)).unwrap();
        let written: Vec<&str> = full
            .as_object()
            .map(|o| o.keys().map(String::as_str).collect())
            .unwrap_or_default();
        let mut paths = PATHS.to_vec();
        paths.retain(|p| *p != VOID_PCT);
        paths.sort_unstable();
        assert_eq!(written, paths);
        let with_void = compute(&with_void(world(true, true), &[0]), Some(&travel)).unwrap();
        assert!(with_void.get(VOID_PCT).is_some());
        assert!(
            compute(&w, None)
                .unwrap()
                .get("travel.chime_to_chime_min")
                .is_none()
        );
        assert!(
            compute(&w, Some(&Metrics::default()))
                .unwrap()
                .get("travel.chime_to_chime_min")
                .is_none()
        );
    }

    fn with_void(mut w: World, cells: &[usize]) -> World {
        w.insert("void", mask(cells)).unwrap();
        w
    }

    #[test]
    fn metrics_without_void_are_unchanged() {
        let plain = compute(&world(true, true), None).unwrap();
        let empty = compute(&with_void(world(true, true), &[]), None).unwrap();
        assert!((num(&empty, "void_pct")).abs() < 1e-12);
        assert!(plain.get("void_pct").is_none());
        for key in [
            "elevation_m.relief",
            "lake_pct",
            "rivers_pct",
            "vegetation_cover_pct",
            "precip_mm_yr.median",
        ] {
            assert_eq!(
                num(&plain, key).to_bits(),
                num(&empty, key).to_bits(),
                "{key}"
            );
        }
    }

    #[test]
    fn metrics_leave_out_void() {
        // Void: cells 0..8 hold extreme heights, lakes, rivers and vegetation.
        let void: Vec<usize> = (0..8).collect();
        let build = |extreme: bool| {
            let mut w = World::new(MapFrame {
                rows: N,
                cols: N,
                cell_m: 100.0,
            });
            let h = |i: usize| {
                if i < 8 && extreme {
                    9000.0 * crate::kernels::num::to_f64(i + 1)
                } else {
                    10.0 + crate::kernels::num::to_f64(i)
                }
            };
            w.insert("height", Layer::F64(grid(h))).unwrap();
            let lake: Vec<usize> = if extreme {
                vec![0, 1, 2, 3, 8]
            } else {
                vec![8]
            };
            w.insert("lake", mask(&lake)).unwrap();
            let river: Vec<usize> = if extreme {
                vec![0, 1, 2, 3, 9, 10]
            } else {
                vec![9, 10]
            };
            w.insert("river", mask(&river)).unwrap();
            let veg = grid(|i| {
                if i >= 12 || (i < 8 && extreme) {
                    0.9
                } else {
                    0.1
                }
            });
            w.insert("vegetation", Layer::F64(veg)).unwrap();
            let precip = grid(|i| {
                if i < 8 && extreme {
                    1.0e6
                } else {
                    100.0 * crate::kernels::num::to_f64(i)
                }
            });
            let zero = grid(|_| 0.0);
            let climate = Climate {
                params: ClimateParams::default(),
                fields: Some(ClimateFields {
                    precipitation: precip,
                    pet: zero.clone(),
                    aet: zero.clone(),
                    runoff: zero,
                }),
            };
            w.insert("climate", Layer::Value(Box::new(climate)))
                .unwrap();
            w
        };
        let with = compute(&with_void(build(true), &void), None).unwrap();
        // The same 8 floor cells alone: floor-only values, the void fraction aside.
        let floor = compute(&build(false), None).unwrap();
        // Floor-only reference over 8 cells: lake 1/8, river 2/8, vegetation 4/8 -> 0.5 not > 0.5.
        assert!((num(&with, "lake_pct") - 12.5).abs() < 1e-12);
        assert!((num(&with, "rivers_pct") - 25.0).abs() < 1e-12);
        assert!((num(&with, "vegetation_cover_pct") - 50.0).abs() < 1e-12);
        assert!((num(&with, "elevation_m.relief") - 7.0).abs() < 1e-12);
        assert!((num(&with, "precip_mm_yr.median") - 1150.0).abs() < 1e-12);
        assert!((num(&with, "void_pct") - 50.0).abs() < 1e-12);
        // The 4 x 4 world without void measures all 16 cells, so differs from the floor only
        // by the cells left out.
        assert!((num(&floor, "lake_pct") - 6.25).abs() < 1e-12);
    }

    #[test]
    fn a_metric_without_its_input_is_omitted() {
        let m = compute(&world(false, false), None).unwrap();
        assert!(m.get("vegetation_cover_pct").is_none());
        // no climate value: no precipitation; the height still gives its relief.
        assert!(m.get("precip_mm_yr.median").is_none());
        assert!(m.get("elevation_m.relief").is_some());
    }

    // Spec §5.13: a metric that overflows (a relief beyond f64) is an error, not a `null`.
    #[test]
    fn a_metric_that_is_not_finite_is_refused() {
        let mut w = World::new(MapFrame {
            rows: 2,
            cols: 2,
            cell_m: 100.0,
        });
        let height = Grid::from_vec(2, 2, vec![1e308, -1e308, 0.0, 0.0]).unwrap();
        w.insert("height", Layer::F64(height)).unwrap();
        assert!(matches!(
            compute(&w, None),
            Err(theos_map_format::FormatError::JsonNotFinite)
        ));
    }

    #[test]
    fn precipitation_falls_back_to_the_fields_of_the_height() {
        let mut w = world(false, true);
        let climate = Climate {
            params: ClimateParams::default(),
            fields: None,
        };
        w.insert("climate", Layer::Value(Box::new(climate)))
            .unwrap();
        let m = compute(&w, None).unwrap();
        assert!(num(&m, "precip_mm_yr.median") >= 120.0);
    }
}
