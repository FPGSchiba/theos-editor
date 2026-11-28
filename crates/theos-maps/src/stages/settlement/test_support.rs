//! Synthetic settlement worlds for the tests of the stages after the terrain: a window with
//! `height`, `water`, `entries` and `site` set directly, and a runner for one stage. Everything
//! here is synthetic.

use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, point_m, snap};
use crate::progress::{CancelToken, Progress};
use crate::stage::{Stage, StageContext, StageError, StageReport};
use crate::stages::settlement::clip::inward;
use crate::stages::settlement::values::{Entries, Entry, SettlementClass, Site};
use crate::world::{Layer, MapFrame, World};

/// The lattice point at `(x, y)` m.
pub(crate) fn lattice(x: f64, y: f64) -> Point {
    Point::new(snap(x).unwrap(), snap(y).unwrap())
}

/// The distance between two lattice points, m.
pub(crate) fn metres(a: Point, b: Point) -> f64 {
    let (a, b) = (point_m(a), point_m(b));
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

/// A synthetic settlement window: flat ground unless changed, dry unless changed.
pub(crate) struct Town {
    /// The frame.
    pub frame: MapFrame,
    /// The height, m.
    pub height: Grid<f64>,
    /// The water classes.
    pub water: Grid<u8>,
    /// The entries.
    pub entries: Vec<Entry>,
    /// The site point, m.
    pub site_m: [f64; 2],
    /// The built-up radius, m.
    pub r_built_m: f64,
}

impl Town {
    /// A flat, dry `n` x `n` window of `cell_m` cells with the site at its centre.
    pub fn flat(n: usize, cell_m: f64, r_built_m: f64) -> Self {
        let frame = MapFrame {
            rows: n,
            cols: n,
            cell_m,
        };
        let size = frame.size_m();
        Self {
            frame,
            height: Grid::filled(n, n, 100.0),
            water: Grid::filled(n, n, 0),
            entries: Vec::new(),
            site_m: [size[0] / 2.0, size[1] / 2.0],
            r_built_m,
        }
    }

    /// Adds an entry at `at_m` on the window's edge with the road `class` and id `road`.
    pub fn entry(mut self, at_m: [f64; 2], class: &str, road: &str) -> Self {
        let size = self.frame.size_m();
        let at = Point::new(snap(at_m[0]).unwrap(), snap(at_m[1]).unwrap());
        let far = Point::new(snap(size[0]).unwrap(), snap(size[1]).unwrap());
        self.entries.push(Entry {
            at,
            class: class.to_owned(),
            road: Some(road.to_owned()),
            inward: inward(at, far).expect("an entry on the edge"),
        });
        self
    }

    /// Sets the water class of the cells `(r, c)` for which `f` holds.
    pub fn water_where(mut self, class: u8, f: impl Fn(usize, usize) -> bool) -> Self {
        for r in 0..self.frame.rows {
            for c in 0..self.frame.cols {
                if f(r, c) {
                    self.water.set(r, c, class);
                }
            }
        }
        self
    }

    /// The world with the four values the street stages start from.
    pub fn world(&self) -> World {
        let mut world = World::new(self.frame);
        let site = Site {
            at: Point::new(snap(self.site_m[0]).unwrap(), snap(self.site_m[1]).unwrap()),
            class: SettlementClass::Town,
            name: "Testford".to_owned(),
            population: None,
            r_built_m: self.r_built_m,
            feature: Some("town-9".to_owned()),
        };
        let entries = Entries {
            entries: self.entries.clone(),
        };
        world
            .insert("height", Layer::F64(self.height.clone()))
            .unwrap();
        world
            .insert("water", Layer::U8(self.water.clone()))
            .unwrap();
        world
            .insert("entries", Layer::Value(Box::new(entries)))
            .unwrap();
        world.insert("site", Layer::Value(Box::new(site))).unwrap();
        world
    }
}

/// Runs `stage` with the parameters `params` (TOML) on `world`.
pub(crate) fn run(stage: &dyn Stage, world: &mut World, params: &str) -> Result<(), StageError> {
    run_report(stage, world, params).map(|_| ())
}

/// [`run`], returning the stage's report.
pub(crate) fn run_report(
    stage: &dyn Stage,
    world: &mut World,
    params: &str,
) -> Result<StageReport, StageError> {
    let table: toml::Table = toml::from_str(params).unwrap();
    let params = stage.params(&table).unwrap();
    let mut sink = |_: &Progress| {};
    let mut ctx = StageContext::new(
        world,
        stage,
        params.as_ref(),
        &format!("{}#0", stage.id()),
        1,
        &CancelToken::new(),
        &mut sink,
    );
    let report = stage.run(&mut ctx, params.as_ref())?;
    ctx.finish()?;
    Ok(report)
}
