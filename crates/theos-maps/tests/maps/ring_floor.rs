//! The synthetic floor `ring-floor` (spec §5.10, §5.13): over seeds 1–8 the void stays empty,
//! rivers end where they reach the void, and the hub Chime lies within the recipe's walk.
//!
//! - **A point's cell** is `(floor(y / cell_m), floor(x / cell_m))` clamped to the grid
//!   ([`cell_of`]); it applies to Points and to every vertex of a `LineString`.
//! - **A polygon's cells** are the cells whose centre lies inside it: lake outlines run along cell
//!   edges, so a vertex can map to the void cell next to a lake by `floor`.
//! - **Draining into the void** is read from the package (plan ruling L24): a floor cell with
//!   `flow_dir` 0 that is no lake cell and has a void neighbour (D8). On `ring-floor` no floor cell
//!   touches the frame's sides, so `flow_dir` 0 there means only the void or a lake's bottom. The
//!   neighbour's centre against `frame.hole` says whether the water falls into the hole or over the
//!   outline.
//!
//! The runs go in parallel threads, one world each, as in `parity`.

use std::thread;

use geojson::{Feature, GeometryValue, Position};
use serde_json::Value;
use theos_map_format::{Circle, LayerData, LayerKey, Package};
use theos_maps::kernels::geometry::lattice::{self, Polygon};
use theos_maps::kernels::geometry::predicates::{Containment, contains};
use theos_maps::kernels::num;

use crate::support::{Error, TestResult, cell_of, run_package};

/// The synthetic recipe with a central hole.
const RECIPE: &str = "ring-floor";

/// The seeds of the AC runs.
const SEEDS: [u64; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// The `water` class of a lake cell (`docs/map-package.md` §4.4).
const LAKE: u8 = 3;

/// One run of [`RECIPE`]: its seed and the package read back.
struct Run {
    seed: u64,
    package: Package,
}

/// Where water leaves the floor into the void.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    /// Into the hole (the Bore).
    Hole,
    /// Over the outline.
    Outline,
}

/// The package's grid and the layers the checks read.
struct Floor<'a> {
    rows: usize,
    cols: usize,
    cell_m: f64,
    grid: [u32; 2],
    outline: Option<Circle>,
    hole: Option<Circle>,
    void: &'a [u8],
    water: &'a [u8],
    flow_dir: &'a [u8],
}

/// Runs seeds 1–8 of [`RECIPE`], each in its own thread, in the order of [`SEEDS`].
fn ring_floor_runs() -> Result<Vec<Run>, Error> {
    thread::scope(|scope| {
        let handles: Vec<_> = SEEDS
            .iter()
            .map(|&seed| (seed, scope.spawn(move || run_package(RECIPE, seed, &[]))))
            .collect();
        let mut runs = Vec::new();
        for (seed, handle) in handles {
            let panicked = |_| format!("the run of seed {seed} panicked");
            let (package, _) = handle.join().map_err(panicked)??;
            runs.push(Run { seed, package });
        }
        Ok(runs)
    })
}

/// The values of the top-level u8 layer `name` of `package`.
fn u8_layer<'a>(package: &'a Package, name: &str) -> Result<&'a [u8], Error> {
    let key = LayerKey {
        level: None,
        name: name.to_owned(),
    };
    match package.layers.get(&key) {
        Some(LayerData::U8(values)) => Ok(values),
        Some(_) => Err(format!("the layer {name} is not u8").into()),
        None => Err(format!("the package has no layer {name}").into()),
    }
}

impl<'a> Floor<'a> {
    /// The grid and layers of `package`.
    fn of(package: &'a Package) -> Result<Self, Error> {
        let frame = &package.manifest.frame;
        Ok(Self {
            rows: num::to_usize(frame.grid[0]),
            cols: num::to_usize(frame.grid[1]),
            cell_m: frame.cell_m,
            grid: frame.grid,
            outline: frame.outline,
            hole: frame.hole,
            void: u8_layer(package, "void")?,
            water: u8_layer(package, "water")?,
            flow_dir: u8_layer(package, "flow_dir")?,
        })
    }

    /// Whether cell `i` is void.
    fn is_void(&self, i: usize) -> bool {
        self.void[i] != 0
    }

    /// The index of the cell that holds `position` ([`cell_of`]).
    fn cell(&self, position: &Position) -> usize {
        let (row, col) = cell_of([position[0], position[1]], self.cell_m, self.grid);
        row * self.cols + col
    }

    /// The centre of cell `(row, col)`, `[x, y]` metres.
    fn centre(&self, row: usize, col: usize) -> [f64; 2] {
        [
            (num::to_f64(col) + 0.5) * self.cell_m,
            (num::to_f64(row) + 0.5) * self.cell_m,
        ]
    }

    /// Where the water of floor cell `i` falls into the void, if it does (L24).
    fn drains_into_void(&self, i: usize) -> Result<Option<Edge>, Error> {
        if self.is_void(i) || self.flow_dir[i] != 0 || self.water[i] == LAKE {
            return Ok(None);
        }
        let (row, col) = (i / self.cols, i % self.cols);
        for (dr, dc) in [
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (0, -1),
            (0, 1),
            (1, -1),
            (1, 0),
            (1, 1),
        ] {
            let (Some(nr), Some(nc)) = (row.checked_add_signed(dr), col.checked_add_signed(dc))
            else {
                continue;
            };
            if nr >= self.rows || nc >= self.cols || !self.is_void(nr * self.cols + nc) {
                continue;
            }
            return self.void_edge(self.centre(nr, nc)).map(Some);
        }
        Ok(None)
    }

    /// Which circle a void cell with centre `[x, y]` belongs to: the hole when the centre lies
    /// strictly inside it (d² < r²), the outline's outside when it lies strictly outside the
    /// outline (d² > r², the void mask's rule). Any other void cell is an error.
    fn void_edge(&self, [x, y]: [f64; 2]) -> Result<Edge, Error> {
        let d2 = |c: &Circle| {
            let (dx, dy) = (x - c.centre_m[0], y - c.centre_m[1]);
            dx * dx + dy * dy
        };
        if self.hole.is_some_and(|h| d2(&h) < h.radius_m * h.radius_m) {
            Ok(Edge::Hole)
        } else if self
            .outline
            .is_some_and(|o| d2(&o) > o.radius_m * o.radius_m)
        {
            Ok(Edge::Outline)
        } else {
            Err(format!(
                "the void cell at ({x}, {y}) lies in neither the hole nor outside the outline"
            )
            .into())
        }
    }

    /// The void cells `feature` covers ([`Self::cells_of_geometry`]).
    fn void_cells_of(&self, feature: &Feature) -> Result<Vec<usize>, Error> {
        let mut cells = self.cells_of_geometry(feature)?;
        cells.retain(|&c| self.is_void(c));
        Ok(cells)
    }

    /// The cells whose centre lies inside the polygon of `rings` (outer ring first).
    fn cells_inside(&self, rings: &[Vec<Position>]) -> Result<Vec<usize>, Error> {
        let ring = |ring: &Vec<Position>| -> Result<lattice::Ring, Error> {
            let mut points = ring
                .iter()
                .map(|p| lattice::from_m([p[0], p[1]]))
                .collect::<Result<Vec<_>, _>>()?;
            if points.len() > 1 && points.first() == points.last() {
                points.pop();
            }
            Ok(points)
        };
        let (outer, holes) = rings.split_first().ok_or("a polygon without rings")?;
        let polygon = Polygon {
            outer: ring(outer)?,
            holes: holes.iter().map(ring).collect::<Result<_, _>>()?,
        };
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in outer {
            low = [num::min(low[0], p[0]), num::min(low[1], p[1])];
            high = [num::max(high[0], p[0]), num::max(high[1], p[1])];
        }
        let (r0, c0) = cell_of(low, self.cell_m, self.grid);
        let (r1, c1) = cell_of(high, self.cell_m, self.grid);
        let mut cells = Vec::new();
        for row in r0..=r1 {
            for col in c0..=c1 {
                let centre = lattice::from_m(self.centre(row, col))?;
                if contains(&polygon, centre) == Containment::Inside {
                    cells.push(row * self.cols + col);
                }
            }
        }
        Ok(cells)
    }

    /// The cells `feature` covers: the cell of each Point and of each vertex of a line, and the
    /// cells whose centre lies inside a Polygon.
    fn cells_of_geometry(&self, feature: &Feature) -> Result<Vec<usize>, Error> {
        let geometry = feature
            .geometry
            .as_ref()
            .ok_or("a feature without geometry")?;
        let vertices = |points: &[Position]| points.iter().map(|p| self.cell(p)).collect();
        match &geometry.value {
            GeometryValue::Point { coordinates } => Ok(vec![self.cell(coordinates)]),
            GeometryValue::MultiPoint { coordinates }
            | GeometryValue::LineString { coordinates } => Ok(vertices(coordinates)),
            GeometryValue::MultiLineString { coordinates } => {
                Ok(coordinates.iter().flat_map(|line| vertices(line)).collect())
            }
            GeometryValue::Polygon { coordinates } => self.cells_inside(coordinates),
            GeometryValue::MultiPolygon { coordinates } => {
                let mut cells = Vec::new();
                for polygon in coordinates {
                    cells.extend(self.cells_inside(polygon)?);
                }
                Ok(cells)
            }
            other @ GeometryValue::GeometryCollection { .. } => {
                Err(format!("{:?}: unexpected geometry {other:?}", feature.id).into())
            }
        }
    }
}

/// The `kind` and `type` of `feature`.
fn kind_and_type(feature: &Feature) -> (Option<&str>, Option<&str>) {
    let text = |key| feature.property(key).and_then(Value::as_str);
    (text("kind"), text("type"))
}

/// The vertices of every river line of `package`.
fn river_lines(package: &Package) -> Result<Vec<&[Position]>, Error> {
    let mut lines = Vec::new();
    for feature in &package.features.features {
        if kind_and_type(feature) != (Some("water"), Some("river")) {
            continue;
        }
        match feature.geometry.as_ref().map(|g| &g.value) {
            Some(GeometryValue::LineString { coordinates }) => lines.push(coordinates.as_slice()),
            other => {
                return Err(format!("{:?}: a river that is no line: {other:?}", feature.id).into());
            }
        }
    }
    Ok(lines)
}

/// How many river lines of `package` end in a cell that drains into the hole, and how many in
/// one that drains over the outline (L24).
fn rivers_reaching_the_void(package: &Package) -> Result<(usize, usize), Error> {
    let floor = Floor::of(package)?;
    let (mut to_hole, mut to_outline) = (0, 0);
    for line in river_lines(package)? {
        let last = line.last().ok_or("a river without vertices")?;
        match floor.drains_into_void(floor.cell(last))? {
            Some(Edge::Hole) => to_hole += 1,
            Some(Edge::Outline) => to_outline += 1,
            None => {}
        }
    }
    Ok((to_hole, to_outline))
}

/// The summary value at `path` of `package` as a number.
fn summary_number(package: &Package, path: &[&str]) -> Result<f64, Error> {
    let value = path
        .iter()
        .try_fold(&package.manifest.summary, |v, key| v.get(key))
        .and_then(Value::as_f64);
    value.ok_or_else(|| format!("the summary has no number at {}", path.join(".")).into())
}

/// The `hub_chime_max_min` of the recipe's `pois` stage, minutes.
fn hub_chime_limit(package: &Package) -> Result<f64, Error> {
    let stages = package.manifest.recipe["stage"]
        .as_array()
        .ok_or("the recipe has no stages")?;
    stages
        .iter()
        .find(|s| s["id"] == "pois")
        .and_then(|s| s["hub_chime_max_min"].as_f64())
        .ok_or_else(|| "the recipe sets no hub_chime_max_min".into())
}

// AC: CE-81.1
#[test]
fn slow_ring_floor_keeps_the_void_empty() -> TestResult {
    for run in ring_floor_runs().map_err(|e| e.to_string())? {
        let seed = run.seed;
        let floor = Floor::of(&run.package).map_err(|e| e.to_string())?;
        assert_eq!(run.package.manifest.requires, ["void"], "seed {seed}");
        let (to_hole, to_outline) =
            rivers_reaching_the_void(&run.package).map_err(|e| e.to_string())?;
        assert!(
            to_hole > 0 && to_outline > 0,
            "seed {seed}: {to_hole} rivers reach the hole, {to_outline} the outline"
        );
        for feature in &run.package.features.features {
            let in_void = floor.void_cells_of(feature).map_err(|e| e.to_string())?;
            assert!(
                in_void.is_empty(),
                "seed {seed}: {:?} {:?} in the void cells {in_void:?}",
                kind_and_type(feature),
                feature.id
            );
        }
        let roads = u8_layer(&run.package, "roads").map_err(|e| e.to_string())?;
        for (i, &road) in roads.iter().enumerate() {
            assert!(
                road == 0 || !floor.is_void(i),
                "seed {seed}: road cell {i} in the void"
            );
        }
    }
    Ok(())
}

// AC: CE-81.1
#[test]
fn slow_ring_floor_rivers_end_at_the_void() -> TestResult {
    for run in ring_floor_runs().map_err(|e| e.to_string())? {
        let seed = run.seed;
        let floor = Floor::of(&run.package).map_err(|e| e.to_string())?;
        let lines = river_lines(&run.package).map_err(|e| e.to_string())?;
        assert!(!lines.is_empty(), "seed {seed}: no rivers");
        for (n, line) in lines.iter().enumerate() {
            let cells: Vec<usize> = line.iter().map(|p| floor.cell(p)).collect();
            let last = *cells.last().ok_or("a river without vertices")?;
            for &cell in &cells {
                assert!(
                    !floor.is_void(cell),
                    "seed {seed} river {n}: vertex in void cell {cell}"
                );
            }
            // A line that reaches the void ends there: no vertex but those of its last cell (a
            // smoothed tail keeps several vertices in it) lies in a cell that drains into the void.
            for &cell in cells.iter().filter(|&&c| c != last) {
                assert_eq!(
                    floor.drains_into_void(cell).map_err(|e| e.to_string())?,
                    None,
                    "seed {seed} river {n}: cell {cell} drains into the void before the line ends"
                );
            }
        }
    }
    Ok(())
}

// AC: CE-81.4
#[test]
fn slow_the_hub_chime_lies_within_the_walk() -> TestResult {
    for run in ring_floor_runs().map_err(|e| e.to_string())? {
        let seed = run.seed;
        let package = &run.package;
        let hubs = package
            .features
            .features
            .iter()
            .filter(|f| kind_and_type(f).0 == Some("settlement"))
            .filter(|f| f.property("hub") == Some(&Value::Bool(true)))
            .count();
        assert_eq!(hubs, 1, "seed {seed}: hub settlements");
        let limit = hub_chime_limit(package).map_err(|e| e.to_string())?;
        assert!(
            (limit - 60.0).abs() < f64::EPSILON,
            "seed {seed}: the recipe's hub Chime limit is {limit} min, the spec's is 60"
        );
        let travel = summary_number(package, &["stages", "travel", "hub_chime_min"])
            .map_err(|e| e.to_string())?;
        let placed = summary_number(package, &["stages", "pois", "hub_chime_walk_min"])
            .map_err(|e| e.to_string())?;
        assert!(travel <= limit, "seed {seed}: {travel} min > {limit} min");
        // The placement walk is an upper bound of the walk after roads (spec §5.5).
        assert!(
            placed >= travel,
            "seed {seed}: placed {placed} < final {travel}"
        );
        assert_eq!(
            package.manifest.results["pass"].as_bool(),
            Some(true),
            "seed {seed}: {:?}",
            package.manifest.results
        );
    }
    Ok(())
}

/// A 6 x 6 floor of 10 m cells whose void is the cell (2, 2); no real run has a lake, so the
/// polygon branch of the void check runs only here.
fn tiny_floor<'a>(void: &'a [u8], zeros: &'a [u8]) -> Floor<'a> {
    Floor {
        rows: 6,
        cols: 6,
        cell_m: 10.0,
        grid: [6, 6],
        outline: Some(Circle {
            centre_m: [30.0, 30.0],
            radius_m: 28.0,
        }),
        hole: Some(Circle {
            centre_m: [25.0, 25.0],
            radius_m: 4.0,
        }),
        void,
        water: zeros,
        flow_dir: zeros,
    }
}

fn square(low: f64, high: f64) -> Feature {
    let ring: Vec<Position> = [
        [low, low],
        [high, low],
        [high, high],
        [low, high],
        [low, low],
    ]
    .into_iter()
    .map(|[x, y]| Position::from([x, y]))
    .collect();
    Feature {
        geometry: Some(geojson::Geometry::new(GeometryValue::Polygon {
            coordinates: vec![ring],
        })),
        ..Feature::default()
    }
}

// AC: CE-81.1
#[test]
fn a_polygon_over_the_void_is_reported() -> TestResult {
    let mut void = vec![0_u8; 36];
    void[2 * 6 + 2] = 1;
    let zeros = vec![0_u8; 36];
    let floor = tiny_floor(&void, &zeros);
    // Centres 5, 15 inside: cells (0..2, 0..2) only; the void cell (2, 2) has centre 25.
    let clear = floor
        .void_cells_of(&square(0.0, 20.0))
        .map_err(|e| e.to_string())?;
    assert!(clear.is_empty(), "{clear:?}");
    let covering = floor
        .void_cells_of(&square(10.0, 30.0))
        .map_err(|e| e.to_string())?;
    assert_eq!(covering, [2 * 6 + 2]);
    Ok(())
}

#[test]
fn a_void_neighbour_in_neither_circle_is_an_error() -> TestResult {
    let void = vec![0_u8; 36];
    let zeros = vec![0_u8; 36];
    let floor = tiny_floor(&void, &zeros);
    assert_eq!(
        floor.void_edge([25.0, 26.0]).map_err(|e| e.to_string())?,
        Edge::Hole
    );
    assert_eq!(
        floor.void_edge([60.0, 30.0]).map_err(|e| e.to_string())?,
        Edge::Outline
    );
    // Inside the outline and outside the hole: the cell cannot be void.
    assert!(floor.void_edge([30.0, 45.0]).is_err());
    // On the hole's rim exactly (d² == r²): the void mask's rule says floor, so not the hole.
    assert!(floor.void_edge([29.0, 25.0]).is_err());
    Ok(())
}
