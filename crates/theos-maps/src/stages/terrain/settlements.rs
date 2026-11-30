//! The `settlements` stage: sites for cities, towns, villages and hamlets, ported from 0.3.0's
//! `features.py::settlements`.
//!
//! The site quality of a cell is flat ground, water close but not underfoot, river confluences
//! and lake shores, soft-rock farmland and warmth, zero on lakes, big rivers, the frame's margin
//! and where the temperature is 3 degrees or less, times a noise factor `1 + 0.1 u`:
//!
//! ```text
//! flat * exp(-((d - 0.2) / 0.45)^2) * (0.6 + 0.4 confluence + 0.3 shore) * (0.7 + 0.3 soil)
//! ```
//!
//! with `d` the distance to river or lake in km and `flat = exp(-gauss(slope) / 0.06)`. The
//! hinterland is the quality's mean over a 3 km window. Each class in turn (city first) takes
//! the best cells of `quality * (hinterland / its maximum)^e`, `e` 1.5 for cities and towns and
//! 0.3 otherwise, at least its own spacing from each other and 0.6 spacings from every settlement
//! placed before.
//!
//! The lengths of 0.3.0 (cells of 62.5 m) are metres here: slope smoothing 187.5 m, confluence
//! window 1.2 km, shore 0.5 km, hinterland window 3 km.
//!
//! Draws from the stage's stream `siting`: first one per cell in index order (the noise), then
//! per settlement in pick order its name (see [`generated_name`]) and its population factor.
//! The metrics are the number of settlements, `settlements`, and of each class.
//!
//! The stage reads the mask `void` and places only on `placeable` cells (the interior minus
//! void and its margin). With `hub = true` the first settlement placed carries `hub: true`; the
//! metric `hub` (1 when one was placed, else 0) exists only then, and implies the constraint
//! `stages.settlements.hub = [1, 1]`.

use serde::{Deserialize, Serialize};

use crate::features::{Feature, FeatureSet, Prop, generated_name, pick, placeable};
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::filters::{gaussian, maximum, uniform};
use crate::kernels::morphology::{Structure, dilate};
use crate::kernels::num::{max, round_to, to_f64, to_index};
use crate::rng::StageRng;
use crate::stage::{
    Check, LayerSpec, MapKind, ParamError, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::terrain::rocks::Rock;
use crate::stages::terrain::{add_features, water_distance_m};
use crate::world::{Layer, MapFrame, ValueType};
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Sigma of the slope smoothing, 0.3.0's 3 cells of 62.5 m.
const SLOPE_SIGMA_M: f64 = 187.5;
/// The window of the confluence maximum, m.
const CONFLUENCE_M: f64 = 1200.0;
/// How far a lake's shore reaches, m.
const SHORE_M: f64 = 500.0;
/// The window of the hinterland mean, m.
const HINTERLAND_M: f64 = 3000.0;
/// The nearest a river or well counts as a river settlement, km.
const RIVER_KM: f64 = 0.6;
/// The share of a class's spacing kept from earlier settlements.
const TAKEN_SHARE: f64 = 0.6;
/// Temperature above which people settle, degrees Celsius.
const WARM_C: f64 = 3.0;

/// One settlement class.
struct Class {
    ty: &'static str,
    population: f64,
    exponent: f64,
}

/// The classes in the order they take sites.
const CLASSES: [Class; 4] = [
    Class {
        ty: "city",
        population: 9000.0,
        exponent: 1.5,
    },
    Class {
        ty: "town",
        population: 2500.0,
        exponent: 1.5,
    },
    Class {
        ty: "village",
        population: 400.0,
        exponent: 0.3,
    },
    Class {
        ty: "hamlet",
        population: 60.0,
        exponent: 0.3,
    },
];

/// How many settlements of each class. A `counts` table in a recipe replaces the default as a
/// whole: a class it leaves out gets none, as in 0.3.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Counts {
    /// Cities.
    #[serde(default)]
    pub city: usize,
    /// Towns.
    #[serde(default)]
    pub town: usize,
    /// Villages.
    #[serde(default)]
    pub village: usize,
    /// Hamlets.
    #[serde(default)]
    pub hamlet: usize,
}

impl Counts {
    /// The count of class `ty`.
    fn of(&self, ty: &str) -> usize {
        match ty {
            "city" => self.city,
            "town" => self.town,
            "village" => self.village,
            _ => self.hamlet,
        }
    }
}

impl Default for Counts {
    fn default() -> Self {
        Self {
            city: 0,
            town: 2,
            village: 4,
            hamlet: 4,
        }
    }
}

/// The spacing of each class in km: the least distance between two settlements of the class.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct SpacingKm {
    /// Cities.
    pub city: f64,
    /// Towns.
    pub town: f64,
    /// Villages.
    pub village: f64,
    /// Hamlets.
    pub hamlet: f64,
}

impl SpacingKm {
    /// The spacing of class `ty`.
    fn of(&self, ty: &str) -> f64 {
        match ty {
            "city" => self.city,
            "town" => self.town,
            "village" => self.village,
            _ => self.hamlet,
        }
    }
}

impl Default for SpacingKm {
    fn default() -> Self {
        Self {
            city: 7.0,
            town: 4.5,
            village: 2.5,
            hamlet: 1.4,
        }
    }
}

/// The parameters of `settlements`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct SettlementsParams {
    /// How many settlements of each class; default 0.3.0's two towns, four villages and four
    /// hamlets.
    pub counts: Counts,
    /// The spacing of each class, km.
    pub spacing_km: SpacingKm,
    /// The margin kept free of settlements, a share of the shorter side (spec ruling 46).
    pub edge_margin: f64,
    /// Names to draw from before the syllable lists; none by default.
    pub names: Option<Vec<String>>,
    /// Whether the first settlement placed is the hub (`hub: true`); it implies the constraint
    /// `stages.settlements.hub = [1, 1]`. Off by default.
    pub hub: bool,
}

impl Default for SettlementsParams {
    fn default() -> Self {
        Self {
            counts: Counts::default(),
            spacing_km: SpacingKm::default(),
            edge_margin: 0.025,
            names: None,
            hub: false,
        }
    }
}

/// The metric names, in the order of [`CLASSES`] after `settlements`.
const METRICS: [&str; 5] = ["settlements", "city", "town", "village", "hamlet"];

/// The rasters the siting reads.
struct Inputs<'a> {
    height: &'a Grid<f64>,
    slope: &'a Grid<f64>,
    temperature: &'a Grid<f64>,
    river: &'a Grid<bool>,
    lake: &'a Grid<bool>,
    big_river: &'a Grid<bool>,
    discharge: &'a Grid<f64>,
    rock: &'a Grid<u8>,
    void: &'a Grid<bool>,
}

/// Whether `code` is farmland: alluvium, shale, sandstone or limestone.
fn is_soil(code: u8) -> bool {
    matches!(
        Rock::from_code(code),
        Some(Rock::Alluvium | Rock::Shale | Rock::Sandstone | Rock::Limestone)
    )
}

/// The distance of every cell to the nearest river or lake cell, km; infinite when there is none.
fn water_distance_km(inputs: &Inputs<'_>, frame: &MapFrame) -> Result<Grid<f64>, KernelError> {
    let dist = water_distance_m(inputs.river, inputs.lake, frame.cell_m)?;
    Ok(dist.map_or_else(
        || Grid::filled(frame.rows, frame.cols, f64::INFINITY),
        |d| d.map(|m| m / 1000.0),
    ))
}

/// The site quality before the noise: see the module docs.
///
/// # Errors
/// [`KernelError`] of the placeable cells' distance transform.
fn base_quality(
    inputs: &Inputs<'_>,
    frame: &MapFrame,
    d_km: &Grid<f64>,
    shore: &Grid<bool>,
    edge_margin: f64,
) -> Result<Grid<f64>, KernelError> {
    let flat = gaussian(inputs.slope, SLOPE_SIGMA_M, frame.cell_m);
    let log_q = inputs.discharge.map(libm::log1p);
    let top = max(
        log_q
            .as_slice()
            .iter()
            .fold(f64::NEG_INFINITY, |m, &v| max(m, v)),
        1e-6,
    );
    let mut on_river = log_q.clone();
    for (v, &r) in on_river
        .as_mut_slice()
        .iter_mut()
        .zip(inputs.river.as_slice())
    {
        if !r {
            *v = 0.0;
        }
    }
    let window = frame.cells_of_m(CONFLUENCE_M);
    let confluence = maximum(&on_river, window);
    let inside = placeable(frame, inputs.void, edge_margin)?;
    let mut out = Grid::filled(frame.rows, frame.cols, 0.0);
    for (i, q) in out.as_mut_slice().iter_mut().enumerate() {
        let blocked = inputs.lake.as_slice()[i] || inputs.big_river.as_slice()[i];
        let warm = inputs.temperature.as_slice()[i] > WARM_C;
        if blocked || !warm || !inside.as_slice()[i] {
            continue;
        }
        let x = (d_km.as_slice()[i] - 0.2) / 0.45;
        let near_water = libm::exp(-(x * x));
        let shore_bonus = if shore.as_slice()[i] { 0.3 } else { 0.0 };
        let soil = if is_soil(inputs.rock.as_slice()[i]) {
            1.0
        } else {
            0.0
        };
        *q = libm::exp(-flat.as_slice()[i] / 0.06)
            * near_water
            * (0.6 + 0.4 * confluence.as_slice()[i] / top + shore_bonus)
            * (0.7 + 0.3 * soil);
    }
    Ok(out)
}

/// The population of a settlement of `class`, truncated as 0.3.0's `int()`.
fn population(class: &Class, u: f64) -> i64 {
    let n = to_index(class.population * (0.7 + 0.6 * u), usize::MAX);
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The settlements to add, in the order they are picked, and the site quality.
///
/// The counts are a recipe's, and a name drawn from a recipe's list costs a pass over it, so
/// `cancel` is called while picking and before every settlement.
///
/// # Errors
/// [`KernelError`] from the distance and filter kernels; [`KernelError::Cancelled`] when
/// `cancel` returns `true`.
fn site(
    inputs: &Inputs<'_>,
    frame: &MapFrame,
    params: &SettlementsParams,
    rng: &mut StageRng,
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<Feature>, Grid<f64>), KernelError> {
    let d_km = water_distance_km(inputs, frame)?;
    let shore = dilate(
        inputs.lake,
        Structure::Cross,
        frame.cell_m,
        frame.cells_of_m(SHORE_M),
    );
    let mut quality = base_quality(inputs, frame, &d_km, &shore, params.edge_margin)?;
    for q in quality.as_mut_slice() {
        *q *= 1.0 + 0.1 * rng.uniform();
    }
    let window = frame.cells_of_m(HINTERLAND_M);
    let catchment = uniform(&quality, window).map(|v| max(v, 0.0));
    let catch_max = max(
        catchment.as_slice().iter().fold(0.0, |m, &v| max(m, v)),
        1e-9,
    );
    let names = params.names.as_deref();
    let mut used = BTreeSet::new();
    let mut taken: Vec<[f64; 2]> = Vec::new();
    let mut features = Vec::new();
    for class in &CLASSES {
        let n = params.counts.of(class.ty);
        if n == 0 {
            continue;
        }
        let spacing_m = params.spacing_km.of(class.ty) * 1000.0;
        let mut ranked = quality.clone();
        for (cell, &hinter) in ranked.as_mut_slice().iter_mut().zip(catchment.as_slice()) {
            *cell *= libm::pow(hinter / catch_max, class.exponent);
        }
        let picks = pick(
            &ranked,
            n,
            spacing_m,
            &taken,
            TAKEN_SHARE * spacing_m,
            frame,
            cancel,
        )?;
        for (r, c) in picks {
            if cancel() {
                return Err(KernelError::Cancelled);
            }
            let at = frame.centre_m(r, c);
            let name = generated_name(rng, &mut used, names);
            // Syllable names are drawn only once every list name is in `used`, so a generated
            // name never equals a list entry and this test tells the two apart exactly.
            let from_list = names.is_some_and(|l| l.contains(&name));
            let i = quality.index(r, c);
            let water = if shore.as_slice()[i] {
                "lake"
            } else if d_km.as_slice()[i] < RIVER_KM {
                "river"
            } else {
                "well"
            };
            let mut props = BTreeMap::new();
            props.insert("name".to_owned(), Prop::Text(name));
            if params.hub && features.is_empty() {
                props.insert("hub".to_owned(), Prop::Bool(true));
            }
            if !from_list {
                props.insert("generated_name".to_owned(), Prop::Bool(true));
            }
            let pop = population(class, rng.uniform());
            props.insert("population".to_owned(), Prop::Int(pop));
            props.insert("water".to_owned(), Prop::Text(water.to_owned()));
            let metres = round_to(inputs.height.as_slice()[i], 10.0);
            props.insert("elevation_m".to_owned(), Prop::Num(metres));
            features.push(Feature::point("settlement", class.ty, at, props));
            taken.push(at);
        }
    }
    Ok((features, quality))
}

/// The stage `settlements`.
pub struct Settlements;

impl TypedStage for Settlements {
    type Params = SettlementsParams;
    const ID: &'static str = "settlements";
    const SUMMARY: &'static str =
        "Settlements by site quality: flat ground near water, cities on the best sites first.";
    const KINDS: &'static [MapKind] = &[MapKind::Terrain];

    fn reads(&self, _: &SettlementsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::f64("slope"),
            LayerSpec::f64("temperature"),
            LayerSpec::mask("river"),
            LayerSpec::mask("lake"),
            LayerSpec::mask("big_river"),
            LayerSpec::f64("discharge"),
            LayerSpec::u8("rock"),
            LayerSpec::mask("void"),
            LayerSpec::value("features", FeatureSet::NAME).optional(),
        ]
    }

    fn writes(&self, _: &SettlementsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("features", FeatureSet::NAME),
            LayerSpec::f64("site_quality"),
        ]
    }

    fn metric_names(&self, params: &SettlementsParams) -> Vec<&'static str> {
        let mut names = METRICS.to_vec();
        if params.hub {
            names.push("hub");
        }
        names
    }

    fn implied_constraints(&self, params: &SettlementsParams) -> Vec<(String, [f64; 2])> {
        if params.hub {
            vec![("stages.settlements.hub".to_owned(), [1.0, 1.0])]
        } else {
            Vec::new()
        }
    }

    fn validate(&self, params: &mut SettlementsParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        let s = &params.spacing_km;
        for (name, v) in [
            ("spacing_km.city", s.city),
            ("spacing_km.town", s.town),
            ("spacing_km.village", s.village),
            ("spacing_km.hamlet", s.hamlet),
        ] {
            check.positive(name, v)?;
        }
        check.in_closed_open("edge_margin", params.edge_margin, 0.0, 0.5)?;
        if params.names.iter().flatten().any(|n| n.trim().is_empty()) {
            return Err(ParamError::at(
                Self::ID,
                "names",
                "must not hold an empty name",
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &SettlementsParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let mut rng = ctx.sub_rng("siting");
        let (found, quality) = {
            let inputs = Inputs {
                height: ctx.f64("height")?,
                slope: ctx.f64("slope")?,
                temperature: ctx.f64("temperature")?,
                river: ctx.mask("river")?,
                lake: ctx.mask("lake")?,
                big_river: ctx.mask("big_river")?,
                discharge: ctx.f64("discharge")?,
                rock: ctx.u8("rock")?,
                void: ctx.mask("void")?,
            };
            site(&inputs, &frame, params, &mut rng, &|| ctx.is_cancelled())
                .map_err(|e| ctx.kernel_failed(e))?
        };
        let mut report = StageReport::default();
        let mut total = 0.0;
        for class in &CLASSES {
            let n = to_f64(Feature::count_of(&found, class.ty));
            report.put(class.ty, n);
            total += n;
        }
        report.put("settlements", total);
        if params.hub {
            report.put("hub", if found.is_empty() { 0.0 } else { 1.0 });
        }
        add_features(ctx, found)?;
        ctx.write("site_quality", Layer::F64(quality))?;
        Ok(report)
    }
}

#[cfg(test)]
mod tests;
