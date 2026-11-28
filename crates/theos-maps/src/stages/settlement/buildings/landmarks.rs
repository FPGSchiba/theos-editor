//! Landmarks (spec §5.11): each type's placement rule, tried in the recipe's order.
//!
//! | Landmark | Rule |
//! |---|---|
//! | `market` | the square (the `plaza` parcel) |
//! | `well` | the square, or the open parcel nearest the centre |
//! | `shrine`, `temple` | the house plot of highest domination within `0.8 · r_built` |
//! | `keep` | the house plot of highest domination inside the wall |
//! | `inn` | a main-street plot nearest an entry or a street gate |
//! | `smithy`, `guardhouse`, `granary`, `archive` | a main-street plot nearest the square |
//! | `mill` | the plot nearest a river vertex whose discharge is at least `mill_q` (L15) |
//! | `harbour` | a plot on a lake shore, nearest the centre |
//!
//! The rules rank the free house plots (box middles, exact squared distances; domination
//! descending; ties by index). A landmark with a plot area takes the first ranked plot that
//! grows to it (`grow`) and takes a footprint; one that finds no plot, none that grows, or none
//! whose merged plot takes a footprint ("no footprint fits") is absent with its reason, and a
//! merged plot without a footprint is split back into its house plots.
//! The market and the well take a parcel as it is and have no building.

use crate::kernels::geometry::lattice::{Point, Polygon, snap, twice_area_units};
use crate::kernels::geometry::predicates::{Containment, contains};
use crate::kernels::geometry::raster::cells_of;
use crate::stages::settlement::local_terrain::LAKE;
use crate::stages::settlement::values::{AbsentLandmark, Parcel, ParcelUse, Wall};

use super::grow::Plots;
use super::params::LandmarkSpec;
use super::plots::{dist2, middle};
use super::town::Town;

/// The share of the built-up radius within which a shrine or a temple stands.
const SHRINE_SHARE: f64 = 0.8;

/// A landmark with its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placed {
    /// The landmark's type.
    pub ty: String,
    /// The working index of its parcel.
    pub parcel: usize,
    /// Whether its parcel carries its building (false for the market and the well).
    pub builds: bool,
}

/// What the rules measure from besides the town.
pub(super) struct Marks {
    /// The entries and the street gates.
    pub ways_in: Vec<Point>,
    /// The wall, when there is one.
    pub wall: Option<Wall>,
    /// The river vertices whose discharge is at least `mill_q`; `None` without a `rivers`
    /// value.
    pub mills: Option<Vec<Point>>,
    /// The least discharge of a mill, m³/s (for the reason).
    pub mill_q: f64,
}

/// The middle of parcel `k`.
fn mid(plots: &Plots, k: usize) -> Option<Point> {
    middle(&plots.parcels[k].polygon)
}

/// `ks` ranked by the least squared distance from their middle to one of `targets`.
fn nearest(plots: &Plots, ks: Vec<usize>, targets: &[Point]) -> Vec<usize> {
    let mut keyed: Vec<(i128, usize)> = ks
        .into_iter()
        .map(|k| {
            let d = mid(plots, k).map_or(i128::MAX, |m| {
                targets
                    .iter()
                    .map(|&t| dist2(m, t))
                    .min()
                    .unwrap_or(i128::MAX)
            });
            (d, k)
        })
        .collect();
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, k)| k).collect()
}

/// `ks` ranked by domination, highest first.
fn dominant(plots: &Plots, town: &Town, ks: Vec<usize>) -> Vec<usize> {
    let mut keyed: Vec<(f64, usize)> = ks
        .into_iter()
        .filter_map(|k| Some((town.domination_at(mid(plots, k)?)?, k)))
        .collect();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    keyed.into_iter().map(|(_, k)| k).collect()
}

/// The free house plots on a main street.
fn main_street_plots(plots: &Plots, town: &Town) -> Vec<usize> {
    plots
        .houses()
        .filter(|&k| {
            plots.parcels[k]
                .street
                .is_some_and(|s| town.main.contains(&s))
        })
        .collect()
}

/// Whether a cell of `polygon` or a cell next to one is lake.
fn on_shore(polygon: &Polygon, town: &Town) -> bool {
    cells_of(polygon, &town.frame).into_iter().any(|i| {
        town.water.as_slice()[i] == LAKE
            || (-1..=1).any(|dr| {
                (-1..=1).any(|dc| {
                    town.water
                        .neighbour(i, (dr, dc))
                        .is_some_and(|j| town.water.as_slice()[j] == LAKE)
                })
            })
    })
}

/// The ranked plots of a landmark that grows, or why it has none.
///
/// `smithy`, `guardhouse`, `granary` and `archive` stand "nearest the square" (spec §5.11); they
/// are ranked by the distance to the centre. The square is a regular polygon centred on the
/// centre (`site_plan`), so for any plot outside it the distance to the square is the distance
/// to the centre minus the square's radius (up to the polygon's facets), and the order is the
/// same (ruled at the Task 24 review).
fn ranked(ty: &str, plots: &Plots, town: &Town, marks: &Marks) -> Result<Vec<usize>, String> {
    let ranked = match ty {
        "shrine" | "temple" => {
            let r = i128::from(snap(SHRINE_SHARE * town.r_built_m).unwrap_or(i32::MAX));
            let near: Vec<usize> = plots
                .houses()
                .filter(|&k| mid(plots, k).is_some_and(|m| dist2(m, town.centre) <= r * r))
                .collect();
            dominant(plots, town, near)
        }
        "keep" => {
            let Some(wall) = &marks.wall else {
                return Err("the town has no wall".to_owned());
            };
            let ring = Polygon {
                outer: wall.ring.clone(),
                holes: Vec::new(),
            };
            let inside: Vec<usize> = plots
                .houses()
                .filter(|&k| {
                    mid(plots, k).is_some_and(|m| contains(&ring, m) == Containment::Inside)
                })
                .collect();
            dominant(plots, town, inside)
        }
        "inn" => {
            if marks.ways_in.is_empty() {
                return Err("the town has no entry and no gate".to_owned());
            }
            nearest(plots, main_street_plots(plots, town), &marks.ways_in)
        }
        "smithy" | "guardhouse" | "granary" | "archive" => {
            nearest(plots, main_street_plots(plots, town), &[town.centre])
        }
        "mill" => match &marks.mills {
            None => return Err("the window has no river".to_owned()),
            Some(points) if points.is_empty() => {
                return Err(format!(
                    "no river carries at least {} m³/s (mill_q)",
                    marks.mill_q
                ));
            }
            Some(points) => nearest(plots, plots.houses().collect(), points),
        },
        "harbour" => {
            let shore: Vec<usize> = plots
                .houses()
                .filter(|&k| on_shore(&plots.parcels[k].polygon, town))
                .collect();
            if shore.is_empty() {
                return Err("no plot lies on a lake shore".to_owned());
            }
            nearest(plots, shore, &[town.centre])
        }
        other => return Err(format!("`{other}` has no placement rule")),
    };
    if ranked.is_empty() {
        return Err(match ty {
            "shrine" | "temple" => "no free plot lies within 0.8 r_built of the centre",
            "keep" => "no free plot lies inside the wall",
            _ => "no free plot lies on a main street",
        }
        .to_owned());
    }
    Ok(ranked)
}

/// The parcel of the market or the well, or why there is none.
fn square_or_open(ty: &str, plots: &Plots, town: &Town) -> Result<usize, String> {
    let of_use =
        |use_: ParcelUse| (0..plots.parcels.len()).filter(move |&k| plots.parcels[k].use_ == use_);
    if let Some(k) = of_use(ParcelUse::Plaza).next() {
        return Ok(k);
    }
    if ty == "well" {
        let open: Vec<usize> = of_use(ParcelUse::Open).collect();
        if let Some(&k) = nearest(plots, open, &[town.centre]).first() {
            return Ok(k);
        }
        return Err("the town has no square and no open ground".to_owned());
    }
    Err("the town has no square".to_owned())
}

/// Places one landmark: its parcel (merged for a landmark with a plot area), or the reason it
/// is absent.
fn place(
    spec: &LandmarkSpec,
    area_m2: f64,
    plots: &mut Plots,
    town: &Town,
    marks: &Marks,
    fits: &dyn Fn(&Parcel) -> bool,
) -> Result<Placed, String> {
    if matches!(spec.ty.as_str(), "market" | "well") {
        return square_or_open(&spec.ty, plots, town).map(|parcel| Placed {
            ty: spec.ty.clone(),
            parcel,
            builds: false,
        });
    }
    let target2 = twice_area_units(area_m2);
    let mut reached2 = 0;
    let mut no_footprint = false;
    for seed in ranked(&spec.ty, plots, town, marks)? {
        match plots.grow(seed, target2) {
            Ok(group) => {
                let Some(parcel) = plots.merge(&group) else {
                    continue;
                };
                if fits(&plots.parcels[parcel]) {
                    return Ok(Placed {
                        ty: spec.ty.clone(),
                        parcel,
                        builds: true,
                    });
                }
                plots.unmerge(parcel);
                no_footprint = true;
            }
            Err(stunted) => reached2 = reached2.max(stunted.reached2),
        }
    }
    if no_footprint {
        return Err(format!(
            "no footprint fits on any plot it grows to {area_m2} m² (water, slope or size)"
        ));
    }
    Err(format!(
        "it cannot grow to {area_m2} m² along its street (the largest plot reached {} m²)",
        reached2 / 512
    ))
}

/// Places `specs` in order; the placed landmarks and the absent ones. `fits` tells whether a
/// merged plot takes a footprint.
pub(super) fn place_all(
    specs: &[LandmarkSpec],
    area_m2: impl Fn(&str) -> f64,
    plots: &mut Plots,
    town: &Town,
    marks: &Marks,
    fits: &dyn Fn(&Parcel) -> bool,
) -> (Vec<Placed>, Vec<AbsentLandmark>) {
    let mut placed = Vec::new();
    let mut absent = Vec::new();
    for spec in specs {
        match place(spec, area_m2(&spec.ty), plots, town, marks, fits) {
            Ok(p) => placed.push(p),
            Err(reason) => absent.push(AbsentLandmark {
                ty: spec.ty.clone(),
                reason,
            }),
        }
    }
    (placed, absent)
}
