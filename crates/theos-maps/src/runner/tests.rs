use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use super::*;
use crate::grid::Grid;
use crate::recipe::{RecipeOrigin, parse, plan};
use crate::stage::{
    Finding, LayerSpec, MapKind, Registry, StageContext, StageError, StageReport, TypedStage,
};
use crate::world::Layer;

#[derive(Debug, Default, Deserialize, Serialize)]
struct Knob {}

const KINDS: &[MapKind] = &[MapKind::Terrain];

/// What a test stage does in `run`.
#[derive(Clone, Copy)]
enum Act {
    Write(f64),
    Panic,
    PanicString,
    Fail,
    Cancel,
    Nothing,
    ReportError,
    Update,
}

/// One scripted stage per id; `layer` is the f64 layer it writes (none for `Nothing`).
struct Script {
    reads: Option<&'static str>,
    layer: Option<&'static str>,
    act: Act,
    finding: Option<Finding>,
    check_panics: bool,
    metrics_panic: bool,
    runs: Arc<AtomicUsize>,
}

fn script(layer: Option<&'static str>, act: Act) -> Script {
    Script {
        reads: None,
        layer,
        act,
        finding: None,
        check_panics: false,
        metrics_panic: false,
        runs: Arc::new(AtomicUsize::new(0)),
    }
}

/// Stages cannot take their id from a field through `TypedStage::ID`, so each test id is a
/// type with its own constant that delegates to a `Script`.
macro_rules! scripted {
    ($name:ident, $id:literal) => {
        struct $name(Script);
        impl TypedStage for $name {
            type Params = Knob;
            const ID: &'static str = $id;
            const SUMMARY: &'static str = "A scripted test stage.";
            const KINDS: &'static [MapKind] = KINDS;
            fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
                self.0.reads.map(LayerSpec::f64).into_iter().collect()
            }
            fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
                self.0.layer.map(LayerSpec::f64).into_iter().collect()
            }
            fn metric_names(&self, _: &Knob) -> Vec<&'static str> {
                vec!["cells"]
            }
            fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
                run_script(&self.0, ctx)
            }
            fn checks(&self, _: &World, _: &Knob, _: &StageReport) -> Vec<Finding> {
                assert!(!self.0.check_panics, "checks blew up");
                self.0.finding.clone().into_iter().collect()
            }
            fn metrics(&self, world: &World, _: &Knob, _: &StageReport) -> Metrics {
                assert!(!self.0.metrics_panic, "metrics blew up");
                let cells = u32::try_from(world.frame().cells()).unwrap_or(0);
                Metrics(BTreeMap::from([("cells".to_owned(), f64::from(cells))]))
            }
        }
    };
}

use crate::stage::Metrics;
use crate::world::World;
use std::collections::BTreeMap;

scripted!(First, "first");
scripted!(Second, "second");
scripted!(Third, "third");
scripted!(Boom, "boom");
scripted!(Bad, "bad");
scripted!(Warn, "warn");
scripted!(Nan, "nan");
scripted!(Count, "count");
scripted!(Upd, "upd");

fn run_script(s: &Script, ctx: &mut StageContext<'_>) -> Result<StageReport, StageError> {
    s.runs.fetch_add(1, Ordering::SeqCst);
    match s.act {
        Act::Write(v) => {
            if let Some(name) = s.layer {
                let (rows, cols) = (ctx.frame().rows, ctx.frame().cols);
                ctx.write(name, Layer::F64(Grid::filled(rows, cols, v)))?;
            }
            Ok(StageReport::default())
        }
        Act::Panic => panic!("boom at cell 7"),
        Act::PanicString => std::panic::panic_any(String::from("owned boom")),
        Act::Fail => Err(ctx.fail("it broke")),
        Act::Cancel => Err(StageError::Cancelled),
        Act::Nothing => Ok(StageReport::default()),
        Act::ReportError => Ok(StageReport {
            findings: vec![Finding::error("found while running")],
            ..StageReport::default()
        }),
        Act::Update => {
            if let Some(name) = s.layer {
                let mut grid = ctx.take_f64(name)?;
                grid.as_mut_slice().iter_mut().for_each(|v| *v += 1.0);
                ctx.write(name, Layer::F64(grid))?;
            }
            Ok(StageReport::default())
        }
    }
}

fn registry(stages: Vec<Box<dyn crate::stage::Stage>>) -> Registry {
    let mut registry = Registry::empty();
    for stage in stages {
        registry.add(stage);
    }
    registry
}

fn recipe_text(grid: usize, stages: &[&str]) -> String {
    let mut text = format!(
        "id = \"t\"\ntitle = \"T\"\nkind = \"terrain\"\ngrid = [{grid}, {grid}]\nsize_km = [1.0, 1.0]\n"
    );
    for stage in stages {
        let _ = write!(text, "[[stage]]\nid = \"{stage}\"\n");
    }
    text
}

fn planned(registry: &Registry, grid: usize, stages: &[&str]) -> Plan {
    let loaded = parse(&recipe_text(grid, stages), RecipeOrigin::Builtin).unwrap();
    plan(
        &loaded,
        registry,
        &serde_json::Map::new(),
        crate::recipe::Planning::Standalone,
    )
    .unwrap()
}

fn go(
    plan: &Plan,
    registry: &Registry,
    options: &RunOptions,
    cancel: &CancelToken,
) -> (Result<Execution, RunError>, Vec<Progress>) {
    let mut events = Vec::new();
    let result = execute(
        plan,
        5,
        registry,
        options,
        None,
        &mut |p| events.push(p.clone()),
        cancel,
    );
    (result, events)
}

fn simple() -> (Registry, Plan) {
    let a = script(Some("x"), Act::Write(1.0));
    let mut b = script(Some("y"), Act::Write(2.0));
    b.reads = Some("x");
    let c = script(None, Act::Nothing);
    let reg = registry(vec![
        Box::new(First(a)),
        Box::new(Second(b)),
        Box::new(Third(c)),
    ]);
    let plan = planned(&reg, 64, &["first", "second", "third"]);
    (reg, plan)
}

#[test]
fn progress_reports_every_stage_in_order() {
    let (reg, plan) = simple();
    let (result, events) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    result.unwrap();
    let seen: Vec<(String, u32, u32)> = events
        .into_iter()
        .map(|p| (p.stage, p.done, p.total))
        .collect();
    assert_eq!(
        seen,
        [
            ("first".to_owned(), 0, 3),
            ("second".to_owned(), 1, 3),
            ("third".to_owned(), 2, 3)
        ]
    );
}

#[test]
fn cancel_between_stages_returns_cancelled() {
    let (reg, plan) = simple();
    let cancel = CancelToken::new();
    let mut events = Vec::new();
    let token = cancel.clone();
    let result = execute(
        &plan,
        5,
        &reg,
        &RunOptions::default(),
        None,
        &mut |p| {
            events.push(p.stage.clone());
            if p.done == 1 {
                token.cancel();
            }
        },
        &cancel,
    );
    assert!(matches!(result, Err(RunError::Cancelled)));
    assert_eq!(events, ["first", "second"]);
}

#[test]
fn a_stage_cancelling_itself_is_cancelled() {
    let reg = registry(vec![Box::new(First(script(None, Act::Cancel)))]);
    let plan = planned(&reg, 8, &["first"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    assert!(matches!(result, Err(RunError::Cancelled)));
}

#[test]
fn a_failing_stage_names_itself() {
    let reg = registry(vec![Box::new(First(script(None, Act::Fail)))]);
    let plan = planned(&reg, 8, &["first"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    match result {
        Err(RunError::StageFailed { stage, source }) => {
            assert_eq!(stage, "first");
            assert!(source.to_string().contains("it broke"));
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}

#[test]
fn a_stage_that_misses_its_write_is_a_failure() {
    let reg = registry(vec![Box::new(First(script(Some("x"), Act::Nothing)))]);
    let plan = planned(&reg, 8, &["first"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    assert!(matches!(
        result,
        Err(RunError::StageFailed {
            source: StageError::NotWritten { .. },
            ..
        })
    ));
}

#[test]
fn a_panicking_stage_fails_the_run_with_its_message() {
    let reg = registry(vec![Box::new(Boom(script(None, Act::Panic)))]);
    let plan = planned(&reg, 8, &["boom"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    match result {
        Err(RunError::StagePanicked { stage, message }) => {
            assert_eq!(stage, "boom");
            assert!(message.contains("boom at cell 7"), "{message}");
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}

#[test]
fn a_string_panic_payload_is_read_too() {
    let reg = registry(vec![Box::new(Boom(script(None, Act::PanicString)))]);
    let plan = planned(&reg, 8, &["boom"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    assert!(matches!(
        result,
        Err(RunError::StagePanicked { message, .. }) if message == "owned boom"
    ));
}

#[test]
fn an_other_panic_payload_gets_a_fixed_text() {
    let err = panicked("s", &*Box::new(7_u8));
    assert!(
        matches!(&err, RunError::StagePanicked { stage, message } if stage == "s" && message == "the stage panicked"),
        "{err:?}"
    );
}

#[test]
fn an_error_finding_fails_naming_the_stage() {
    let mut bad = script(None, Act::Nothing);
    bad.finding = Some(Finding::error("the coast is missing"));
    let reg = registry(vec![Box::new(Bad(bad))]);
    let plan = planned(&reg, 8, &["bad"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    match result {
        Err(RunError::FindingFailed { stage, message }) => {
            assert_eq!(stage, "bad");
            assert!(message.contains("the coast is missing"));
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}

#[test]
fn warnings_go_into_findings() {
    let mut warn = script(None, Act::Nothing);
    warn.finding = Some(Finding::warning("a lake is small"));
    let reg = registry(vec![Box::new(Warn(warn))]);
    let plan = planned(&reg, 8, &["warn"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    assert_eq!(
        run.findings,
        [StageFinding {
            stage: "warn".to_owned(),
            message: "a lake is small".to_owned()
        }]
    );
}

#[test]
fn a_nan_in_a_written_layer_names_stage_layer_and_cell() {
    let reg = registry(vec![Box::new(Nan(script(Some("h"), Act::Write(f64::NAN))))]);
    let plan = planned(&reg, 8, &["nan"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    match result {
        Err(RunError::NonFinite { stage, layer, cell }) => {
            assert_eq!((stage.as_str(), layer.as_str(), cell), ("nan", "h", 0));
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// A value layer holding one number (`x`).
#[derive(Debug)]
struct Number(f64);

impl crate::world::WorldValue for Number {
    fn type_name(&self) -> &'static str {
        <Self as crate::world::ValueType>::NAME
    }
    fn canonical_json(&self) -> Result<serde_json::Value, theos_map_format::FormatError> {
        theos_map_format::json::to_checked_value(&BTreeMap::from([("x", self.0)]))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

impl crate::world::ValueType for Number {
    const NAME: &'static str = "number";
}

/// Writes the value layer `v` holding its number.
struct WritesNumber(f64);

impl TypedStage for WritesNumber {
    type Params = Knob;
    const ID: &'static str = "number";
    const SUMMARY: &'static str = "Writes a number value.";
    const KINDS: &'static [MapKind] = KINDS;
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![LayerSpec::value("v", "number")]
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        ctx.write("v", Layer::Value(Box::new(Number(self.0))))?;
        Ok(StageReport::default())
    }
}

// Spec §5.4: a NaN or an infinity in a value is an error naming the stage and the layer, as in
// a float raster; `serde_json` would turn it into `null` and hash that.
#[test]
fn a_nan_in_a_written_value_names_stage_and_layer() {
    for bad in [f64::NAN, f64::INFINITY] {
        let reg = registry(vec![Box::new(WritesNumber(bad))]);
        let plan = planned(&reg, 8, &["number"]);
        let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
        match result {
            Err(error @ RunError::NonFiniteValue { .. }) => {
                let message = error.to_string();
                assert!(message.contains("`number`"), "{message}");
                assert!(message.contains("`v`"), "{message}");
            }
            other => panic!("{bad}: {:?}", other.map(|_| ())),
        }
    }
}

/// Reports the metric `level` with its number; writes nothing.
struct ReportsLevel(f64);

impl TypedStage for ReportsLevel {
    type Params = Knob;
    const ID: &'static str = "level";
    const SUMMARY: &'static str = "Reports one metric.";
    const KINDS: &'static [MapKind] = KINDS;
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn metric_names(&self, _: &Knob) -> Vec<&'static str> {
        vec!["depth"]
    }
    fn run(&self, _: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        Ok(StageReport::default())
    }
    fn metrics(&self, _: &World, _: &Knob, _: &StageReport) -> Metrics {
        Metrics(BTreeMap::from([("depth".to_owned(), self.0)]))
    }
}

// Spec §5.13 and §5.14: the summary is JSON, which holds no NaN or infinity; `serde_json` would
// write one as `null` and a constraint on it would fail without naming the stage.
#[test]
fn a_non_finite_metric_names_stage_and_metric() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let reg = registry(vec![Box::new(ReportsLevel(bad))]);
        let plan = planned(&reg, 8, &["level"]);
        let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
        match result {
            Err(error @ RunError::NonFiniteMetric { .. }) => {
                let message = error.to_string();
                assert!(message.contains("`level`"), "{message}");
                assert!(message.contains("`depth`"), "{message}");
            }
            other => panic!("{bad}: {:?}", other.map(|_| ())),
        }
    }
    let reg = registry(vec![Box::new(ReportsLevel(-0.0))]);
    let plan = planned(&reg, 8, &["level"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    assert!(result.is_ok(), "a finite metric passes");
}

#[test]
fn the_memory_budget_refuses_before_any_stage_runs() {
    let counter = script(Some("big"), Act::Write(0.0));
    let runs = counter.runs.clone();
    let reg = registry(vec![Box::new(Count(counter))]);
    let plan = planned(&reg, 64, &["count"]);
    let options = RunOptions {
        memory_budget: Some(1024),
    };
    let (result, events) = go(&plan, &reg, &options, &CancelToken::new());
    match result {
        Err(RunError::OverBudget {
            needed,
            budget,
            largest,
        }) => {
            assert_eq!((needed, budget), (64 * 64 * 8 * 3 / 2, 1024));
            assert!(largest.contains("big"), "{largest}");
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert_eq!(runs.load(Ordering::SeqCst), 0);
    assert_eq!(events.len(), 0);
}

#[test]
fn estimate_counts_each_layer_once() {
    let a = script(Some("x"), Act::Write(1.0));
    let mut b = script(Some("y"), Act::Write(2.0));
    b.reads = Some("x");
    let c = script(Some("x"), Act::Write(3.0));
    let reg = registry(vec![
        Box::new(First(a)),
        Box::new(Second(b)),
        Box::new(Third(c)),
    ]);
    let plan = planned(&reg, 64, &["first", "second", "third"]);
    let e = estimate(&plan);
    assert_eq!(e.bytes, 64 * 64 * 8 * 2 * 3 / 2);
    assert_eq!(
        e.largest,
        [("x".to_owned(), 64 * 64 * 8), ("y".to_owned(), 64 * 64 * 8)]
    );
}

#[test]
fn the_largest_layers_are_three_by_size_then_name() {
    let a = script(Some("b"), Act::Write(1.0));
    let mut b = script(Some("a"), Act::Write(1.0));
    b.reads = Some("b");
    let reg = registry(vec![Box::new(First(a)), Box::new(Second(b))]);
    let plan = planned(&reg, 8, &["first", "second"]);
    let names: Vec<String> = estimate(&plan).largest.into_iter().map(|l| l.0).collect();
    assert_eq!(names, ["a", "b"]);
}

#[test]
fn an_estimate_exactly_at_the_budget_runs() {
    let a = script(Some("x"), Act::Write(1.0));
    let mut b = script(Some("y"), Act::Write(2.0));
    b.reads = Some("x");
    let reg = registry(vec![Box::new(First(a)), Box::new(Second(b))]);
    let plan = planned(&reg, 64, &["first", "second"]);
    let exact = estimate(&plan).bytes;
    let at = RunOptions {
        memory_budget: Some(exact),
    };
    assert!(go(&plan, &reg, &at, &CancelToken::new()).0.is_ok());
    let below = RunOptions {
        memory_budget: Some(exact - 1),
    };
    assert!(matches!(
        go(&plan, &reg, &below, &CancelToken::new()).0,
        Err(RunError::OverBudget { .. })
    ));
}

#[test]
fn layer_hashes_are_recorded_per_stage_in_pipeline_order() {
    let (reg, plan) = simple();
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    let keys: Vec<&str> = run.golden.stages.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["first#0", "second#0", "third#0"]);
    assert_eq!(run.golden.recipe, "t");
    assert_eq!(run.golden.seed, 5);
    let first = &run.golden.stages[0].layers;
    assert_eq!(first.keys().collect::<Vec<_>>(), ["x"]);
    assert_eq!(first["x"].len(), 64);
    assert_eq!(
        run.golden.stages[1].layers.keys().collect::<Vec<_>>(),
        ["y"]
    );
    assert_ne!(first["x"], run.golden.stages[1].layers["y"]);
    assert!(run.golden.stages[2].layers.is_empty());
    assert!(run.world.f64("x").is_some() && run.world.f64("y").is_some());
}

#[test]
fn metrics_reports_and_timings_are_keyed_by_the_stage_key() {
    let a = script(Some("x"), Act::Write(1.0));
    let reg = registry(vec![Box::new(First(a))]);
    let plan = planned(&reg, 8, &["first", "first"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    let names: Vec<&str> = run.stage_metrics.iter().map(|m| m.0.as_str()).collect();
    assert_eq!(names, ["first", "first#1"]);
    assert!((run.stage_metrics[0].1.0["cells"] - 64.0).abs() < 1e-12);
    assert_eq!(
        run.reports.keys().map(String::as_str).collect::<Vec<_>>(),
        ["first", "first#1"]
    );
    assert_eq!(
        run.timing_s.keys().map(String::as_str).collect::<Vec<_>>(),
        ["first", "first#1"]
    );
    assert_eq!(run.golden.stages[1].key, "first#1");
}

#[test]
fn run_options_are_serde_and_default_to_no_budget() {
    let options: RunOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(options, RunOptions::default());
    assert_eq!(options.memory_budget, None);
    assert_eq!(
        serde_json::to_string(&RunOptions {
            memory_budget: Some(5)
        })
        .unwrap(),
        "{\"memory_budget\":5}"
    );
}

#[test]
fn an_unregistered_stage_fails_cleanly() {
    let (_, plan) = simple();
    let empty = Registry::empty();
    let (result, _) = go(&plan, &empty, &RunOptions::default(), &CancelToken::new());
    assert!(matches!(result, Err(RunError::StageFailed { .. })));
}

#[test]
fn an_error_in_the_stages_own_report_fails_naming_the_stage() {
    let reg = registry(vec![Box::new(Bad(script(None, Act::ReportError)))]);
    let plan = planned(&reg, 8, &["bad"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    match result {
        Err(RunError::FindingFailed { stage, message }) => {
            assert_eq!(
                (stage.as_str(), message.as_str()),
                ("bad", "found while running")
            );
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}

#[test]
fn a_panic_in_checks_or_metrics_fails_the_run_naming_the_stage() {
    for (in_checks, text) in [(true, "checks blew up"), (false, "metrics blew up")] {
        let mut s = script(None, Act::Nothing);
        s.check_panics = in_checks;
        s.metrics_panic = !in_checks;
        let reg = registry(vec![Box::new(Boom(s))]);
        let plan = planned(&reg, 8, &["boom"]);
        let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
        match result {
            Err(RunError::StagePanicked { stage, message }) => {
                assert_eq!(stage, "boom");
                assert!(message.contains(text), "{message}");
            }
            other => panic!("{:?}", other.map(|_| ())),
        }
    }
}

#[test]
fn a_layer_updated_in_place_is_hashed_for_the_updating_stage() {
    let first = script(Some("x"), Act::Write(1.0));
    let mut upd = script(Some("x"), Act::Update);
    upd.reads = Some("x");
    let reg = registry(vec![Box::new(First(first)), Box::new(Upd(upd))]);
    let plan = planned(&reg, 8, &["first", "upd"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    let written = &run.golden.stages[0].layers["x"];
    let updated = &run.golden.stages[1].layers["x"];
    assert_ne!(written, updated);
    let cell = run.world.f64("x").map_or(0.0, |g| g.as_slice()[0]);
    assert!((cell - 2.0).abs() < 1e-12);
}

/// A stage of an interior that writes one `walkable` mask per level.
struct PerLevel;

impl TypedStage for PerLevel {
    type Params = Knob;
    const ID: &'static str = "per_level";
    const SUMMARY: &'static str = "Writes a mask per level.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![LayerSpec::mask("walkable").per_level()]
    }
    fn run(&self, _: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        Ok(StageReport::default())
    }
}

/// Writes the layers `travel` reads.
struct Feed;

impl TypedStage for Feed {
    type Params = Knob;
    const ID: &'static str = "feed";
    const SUMMARY: &'static str = "Writes the layers of a walk.";
    const KINDS: &'static [MapKind] = KINDS;
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        Vec::new()
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::mask("river"),
            LayerSpec::mask("big_river"),
            LayerSpec::mask("lake"),
            LayerSpec::mask("void"),
        ]
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        let (rows, cols) = (ctx.frame().rows, ctx.frame().cols);
        ctx.write("height", Layer::F64(Grid::filled(rows, cols, 0.0)))?;
        for name in ["river", "big_river", "lake", "void"] {
            ctx.write(name, Layer::Mask(Grid::filled(rows, cols, false)))?;
        }
        Ok(StageReport::default())
    }
}

// AC: CE-79.1
#[test]
fn memory_estimate_counts_level_layers_per_level() {
    let reg = registry(vec![Box::new(PerLevel)]);
    let planned = |levels: &str| {
        let text = format!(
            "id = \"t\"\ntitle = \"T\"\nkind = \"interior\"\ngrid = [64, 64]\n\
             size_km = [0.004, 0.004]\n{levels}[[stage]]\nid = \"per_level\"\n"
        );
        let loaded = parse(&text, RecipeOrigin::Builtin).unwrap();
        plan(
            &loaded,
            &reg,
            &serde_json::Map::new(),
            crate::recipe::Planning::Standalone,
        )
        .unwrap()
    };
    let level = |id: &str, m: u32| format!("[[levels]]\nid = \"{id}\"\nelevation_m = {m}.0\n");
    let none = estimate(&planned(""));
    let three = estimate(&planned(&format!(
        "{}{}{}",
        level("a", 0),
        level("b", 3),
        level("c", 6)
    )));
    assert!(none.bytes > 0);
    assert_eq!(three.bytes, none.bytes * 3);
    assert_eq!(three.largest[0].1, none.largest[0].1 * 3);
}

/// What a [`Probe`] run saw: its level and the first draw of its stage stream.
type Seen = Arc<std::sync::Mutex<Vec<(Option<String>, u64)>>>;

/// A stage of an interior that runs once per level: it records its level and first draw,
/// writes one `walkable` mask per level, reports `rooms` (the level's place, from 1) and fails
/// its checks on the level `fail_on`.
struct Probe {
    seen: Seen,
    fail_on: Option<&'static str>,
}

fn probe(fail_on: Option<&'static str>) -> (Probe, Seen) {
    let seen = Seen::default();
    let stage = Probe {
        seen: Arc::clone(&seen),
        fail_on,
    };
    (stage, seen)
}

impl TypedStage for Probe {
    type Params = Knob;
    const ID: &'static str = "probe";
    const SUMMARY: &'static str = "Records each level run.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];
    const LEVELS: crate::stage::LevelRuns = crate::stage::LevelRuns::EachLevel;
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![LayerSpec::mask("walkable").per_level()]
    }
    fn metric_names(&self, _: &Knob) -> Vec<&'static str> {
        vec!["rooms"]
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        let draw = ctx.rng().next_u64();
        let level = ctx.level().map(str::to_owned);
        let place = ctx
            .levels()
            .iter()
            .position(|l| Some(l.id.as_str()) == level.as_deref())
            .map_or(0, |i| i + 1);
        let mut report = StageReport::default();
        report.put("rooms", f64::from(u32::try_from(place).unwrap()));
        if level.is_some() && level.as_deref() == self.fail_on {
            report.put("fail", 1.0);
        }
        self.seen.lock().unwrap().push((level, draw));
        let (rows, cols) = (ctx.frame().rows, ctx.frame().cols);
        ctx.write("walkable", Layer::Mask(Grid::filled(rows, cols, true)))?;
        Ok(report)
    }
    fn checks(&self, _: &World, _: &Knob, report: &StageReport) -> Vec<Finding> {
        if report.values.contains_key("fail") {
            vec![Finding::error("a broken floor")]
        } else {
            vec![]
        }
    }
    fn metrics(&self, _: &World, _: &Knob, report: &StageReport) -> Metrics {
        Metrics(BTreeMap::from([(
            "rooms".to_owned(),
            report.values["rooms"],
        )]))
    }
}

/// A stage of an interior that runs once and writes the map mask `room_graph`.
struct Mapper;

impl TypedStage for Mapper {
    type Params = Knob;
    const ID: &'static str = "mapper";
    const SUMMARY: &'static str = "Writes a map layer.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![LayerSpec::mask("room_graph")]
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        let (rows, cols) = (ctx.frame().rows, ctx.frame().cols);
        ctx.write("room_graph", Layer::Mask(Grid::filled(rows, cols, false)))?;
        Ok(StageReport::default())
    }
}

/// The plan of an interior with `levels` (id, elevation in m; none: no `[[levels]]`) and
/// `stages`.
fn interior_plan(reg: &Registry, levels: &[(&str, i32)], stages: &[&str]) -> Plan {
    let mut text = "id = \"t\"\ntitle = \"T\"\nkind = \"interior\"\ngrid = [8, 8]\n\
                    size_km = [0.008, 0.008]\n"
        .to_owned();
    for (id, m) in levels {
        let _ = write!(text, "[[levels]]\nid = \"{id}\"\nelevation_m = {m}.0\n");
    }
    for stage in stages {
        let _ = write!(text, "[[stage]]\nid = \"{stage}\"\n");
    }
    let loaded = parse(&text, RecipeOrigin::Builtin).unwrap();
    plan(
        &loaded,
        reg,
        &serde_json::Map::new(),
        crate::recipe::Planning::Standalone,
    )
    .unwrap()
}

const TWO: &[(&str, i32)] = &[("ground", 0), ("upper", 3)];

/// The first draw of the stage stream keyed `key` in a run with the seed 5 of `go`.
fn first_draw(key: &str) -> u64 {
    crate::rng::StageRng::for_key(5, key).next_u64()
}

// AC: CE-79.1
#[test]
fn each_level_stage_runs_once_per_level_bottom_to_top() {
    let (stage, seen) = probe(None);
    let reg = registry(vec![Box::new(stage)]);
    let plan = interior_plan(&reg, TWO, &["probe"]);
    let (result, events) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        [
            (Some("ground".to_owned()), first_draw("probe#0@ground")),
            (Some("upper".to_owned()), first_draw("probe#0@upper")),
        ]
    );
    let stages: Vec<&str> = events.iter().map(|e| e.stage.as_str()).collect();
    assert_eq!(stages, ["probe@ground", "probe@upper"]);
    assert!(run.world.at(Some("ground")).mask("walkable").is_some());
    assert!(run.world.at(Some("upper")).mask("walkable").is_some());
    assert_eq!(
        run.reports.keys().map(String::as_str).collect::<Vec<_>>(),
        ["probe.ground", "probe.upper"]
    );
    assert_eq!(
        run.timing_s.keys().map(String::as_str).collect::<Vec<_>>(),
        ["probe"]
    );
}

// AC: CE-79.1
#[test]
fn each_level_stage_without_levels_runs_once_with_plain_key() {
    let (stage, seen) = probe(None);
    let reg = registry(vec![Box::new(stage)]);
    let plan = interior_plan(&reg, &[], &["probe"]);
    let (result, events) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    assert_eq!(*seen.lock().unwrap(), [(None, first_draw("probe#0"))]);
    let stages: Vec<&str> = events.iter().map(|e| e.stage.as_str()).collect();
    assert_eq!(stages, ["probe"]);
    assert_eq!(run.stage_metrics[0].0, "probe");
    assert_eq!(run.golden.stages[0].key, "probe#0");
    assert_eq!(
        run.golden.stages[0].layers.keys().collect::<Vec<_>>(),
        ["walkable"]
    );
}

// AC: CE-79.4
#[test]
fn golden_keys_carry_the_level() {
    let (stage, _) = probe(None);
    let reg = registry(vec![Box::new(Mapper), Box::new(stage)]);
    let plan = interior_plan(&reg, TWO, &["mapper", "probe"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    let keys: Vec<&str> = run.golden.stages.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["mapper#0", "probe#0"]);
    assert_eq!(
        run.golden.stages[0].layers.keys().collect::<Vec<_>>(),
        ["room_graph"]
    );
    let per_level = &run.golden.stages[1].layers;
    assert_eq!(
        per_level.keys().collect::<Vec<_>>(),
        ["ground/walkable", "upper/walkable"]
    );
    assert_eq!(per_level["ground/walkable"].len(), 64);
}

// AC: CE-79.1
#[test]
fn per_level_metrics_land_under_the_level() {
    let (stage, _) = probe(None);
    let reg = registry(vec![Box::new(stage)]);
    let plan = interior_plan(&reg, TWO, &["probe"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    let labels: Vec<&str> = run.stage_metrics.iter().map(|m| m.0.as_str()).collect();
    assert_eq!(labels, ["probe.ground", "probe.upper"]);
    let summary = crate::summary::summary(
        MapKind::Interior,
        &plan.stages,
        serde_json::json!({}),
        &BTreeMap::new(),
        true,
        &run.stage_metrics,
        &run.findings,
    )
    .unwrap();
    assert_eq!(summary["stages"]["probe"]["ground"]["rooms"], 1.0);
    assert_eq!(summary["stages"]["probe"]["upper"]["rooms"], 2.0);
    let c = BTreeMap::from([("stages.probe.upper.rooms".to_owned(), [2.0, 2.0])]);
    assert_eq!(crate::constraints::evaluate(&c, &summary)["pass"], true);
}

// AC: CE-79.1
#[test]
fn a_failing_level_names_it() {
    let (stage, seen) = probe(Some("upper"));
    let reg = registry(vec![Box::new(stage)]);
    let plan = interior_plan(&reg, TWO, &["probe"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    match result {
        Err(RunError::FindingFailed { stage, message }) => {
            assert_eq!(
                (stage.as_str(), message.as_str()),
                ("probe@upper", "a broken floor")
            );
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert_eq!(seen.lock().unwrap().len(), 2);
}

// AC: CE-79.4
#[test]
fn adding_a_level_keeps_other_levels_streams() {
    let draws = |levels: &[(&str, i32)]| {
        let (stage, seen) = probe(None);
        let reg = registry(vec![Box::new(stage)]);
        let plan = interior_plan(&reg, levels, &["probe"]);
        let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
        result.unwrap();
        let out: BTreeMap<String, u64> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|(l, d)| (l.clone().unwrap(), *d))
            .collect();
        out
    };
    let two = draws(TWO);
    let three = draws(&[("lower", -3), ("ground", 0), ("upper", 3)]);
    assert_eq!(two["ground"], three["ground"]);
    assert_eq!(two["upper"], three["upper"]);
    assert_ne!(two["ground"], two["upper"]);
    assert_eq!(three.len(), 3);
}

/// A stage of an interior that runs once per level and opens as many `walkable` cells as the
/// level's place (from 1). Its checks and metrics read the run's level from the report and the
/// level's layer from the world.
struct Floor;

impl TypedStage for Floor {
    type Params = Knob;
    const ID: &'static str = "floor";
    const SUMMARY: &'static str = "Opens cells per level.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];
    const LEVELS: crate::stage::LevelRuns = crate::stage::LevelRuns::EachLevel;
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![LayerSpec::mask("walkable").per_level()]
    }
    fn metric_names(&self, _: &Knob) -> Vec<&'static str> {
        vec!["open"]
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        let level = ctx.level().map(str::to_owned);
        let place = ctx
            .levels()
            .iter()
            .position(|l| Some(l.id.as_str()) == level.as_deref())
            .map_or(1, |i| i + 1);
        let (rows, cols) = (ctx.frame().rows, ctx.frame().cols);
        let mut grid = Grid::filled(rows, cols, false);
        grid.as_mut_slice()[..place].fill(true);
        ctx.write("walkable", Layer::Mask(grid))?;
        Ok(StageReport::default())
    }
    fn checks(&self, world: &World, _: &Knob, report: &StageReport) -> Vec<Finding> {
        let level = report.level().unwrap_or("map");
        match world.at(report.level()).mask("walkable") {
            Some(_) => vec![Finding::warning(format!("walkable checked on {level}"))],
            None => vec![Finding::error(format!("no walkable on {level}"))],
        }
    }
    fn metrics(&self, world: &World, _: &Knob, report: &StageReport) -> Metrics {
        let open = world
            .at(report.level())
            .mask("walkable")
            .map_or(0, |g| g.as_slice().iter().filter(|&&v| v).count());
        Metrics(BTreeMap::from([(
            "open".to_owned(),
            f64::from(u32::try_from(open).unwrap()),
        )]))
    }
}

// AC: CE-79.1
#[test]
fn checks_and_metrics_read_the_runs_level() {
    let reg = registry(vec![Box::new(Floor)]);
    let plan = interior_plan(&reg, TWO, &["floor"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    assert_eq!(
        run.findings,
        [
            StageFinding {
                stage: "floor@ground".to_owned(),
                message: "walkable checked on ground".to_owned(),
            },
            StageFinding {
                stage: "floor@upper".to_owned(),
                message: "walkable checked on upper".to_owned(),
            },
        ]
    );
    let open: Vec<(&str, f64)> = run
        .stage_metrics
        .iter()
        .map(|(label, m)| (label.as_str(), m.0["open"]))
        .collect();
    assert_eq!(open, [("floor.ground", 1.0), ("floor.upper", 2.0)]);
    assert_eq!(run.reports["floor.upper"].level(), Some("upper"));
}

// AC: CE-79.1
#[test]
fn a_report_without_levels_has_no_level() {
    let reg = registry(vec![Box::new(Floor)]);
    let plan = interior_plan(&reg, &[], &["floor"]);
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    assert_eq!(run.reports["floor"].level(), None);
    assert_eq!(run.findings[0].message, "walkable checked on map");
    assert!((run.stage_metrics[0].1.0["open"] - 1.0).abs() < 1e-12);
}

/// A stage of an interior that runs once and writes a `walkable` mask on every level.
struct AllFloors;

impl TypedStage for AllFloors {
    type Params = Knob;
    const ID: &'static str = "all_floors";
    const SUMMARY: &'static str = "Writes a mask on every level at once.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![]
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        vec![LayerSpec::mask("walkable").per_level()]
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        let (rows, cols) = (ctx.frame().rows, ctx.frame().cols);
        let ids: Vec<String> = ctx.levels().iter().map(|l| l.id.clone()).collect();
        for id in ids {
            ctx.write_at(
                Some(&id),
                "walkable",
                Layer::Mask(Grid::filled(rows, cols, true)),
            )?;
        }
        Ok(StageReport::default())
    }
}

// AC: CE-79.4
#[test]
fn a_once_stage_hashes_its_level_writes_on_every_level() {
    let reg = registry(vec![Box::new(AllFloors)]);
    let plan = interior_plan(&reg, TWO, &["all_floors"]);
    let (result, events) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    let run = result.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(run.golden.stages[0].key, "all_floors#0");
    assert_eq!(
        run.golden.stages[0].layers.keys().collect::<Vec<_>>(),
        ["ground/walkable", "upper/walkable"]
    );
}

// AC: CE-79.1
#[test]
fn a_failing_lower_level_stops_before_the_next() {
    let (stage, seen) = probe(Some("ground"));
    let reg = registry(vec![Box::new(stage)]);
    let plan = interior_plan(&reg, TWO, &["probe"]);
    let (result, events) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    match result {
        Err(RunError::FindingFailed { stage, .. }) => assert_eq!(stage, "probe@ground"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    let levels: Vec<Option<String>> = seen.lock().unwrap().iter().map(|s| s.0.clone()).collect();
    assert_eq!(levels, [Some("ground".to_owned())], "upper never ran");
    assert_eq!(events.len(), 1);
}

/// Reports the walk model its context sees, and the one a child context sees.
struct WalkProbe;

impl TypedStage for WalkProbe {
    type Params = Knob;
    const ID: &'static str = "walk-probe";
    const SUMMARY: &'static str = "Records the walk model of the context.";
    const KINDS: &'static [MapKind] = KINDS;
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        Vec::new()
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        Vec::new()
    }
    fn metric_names(&self, _: &Knob) -> Vec<&'static str> {
        vec!["off_path_factor", "child_off_path_factor"]
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        let seen = |model: Option<crate::kernels::walk::WalkModel>| {
            model.map_or(-1.0, |m| m.off_path_factor)
        };
        let mut report = StageReport::default();
        report.put("off_path_factor", seen(ctx.walk_model().copied()));
        let step = crate::stage::StepInfo {
            step: 0,
            steps: 1,
            dt_yr: 1.0,
        };
        let child = ctx.child(&WalkProbe, &Knob {}, "walk-probe#0/walk-probe#0", step);
        report.put("child_off_path_factor", seen(child.walk_model().copied()));
        Ok(report)
    }
}

fn walk_probe_run(travel: Option<&str>) -> Execution {
    use crate::stages::terrain::travel::Travel;
    let reg = registry(vec![Box::new(Feed), Box::new(WalkProbe), Box::new(Travel)]);
    let mut text = recipe_text(8, &["feed", "walk-probe"]);
    if let Some(params) = travel {
        let _ = write!(text, "[[stage]]\nid = \"travel\"\n{params}\n");
    }
    let loaded = parse(&text, RecipeOrigin::Builtin).unwrap();
    let plan = plan(
        &loaded,
        &reg,
        &serde_json::Map::new(),
        crate::recipe::Planning::Standalone,
    )
    .unwrap();
    go(&plan, &reg, &RunOptions::default(), &CancelToken::new())
        .0
        .unwrap()
}

#[test]
fn every_stage_context_sees_the_plans_walk_model() {
    let run = walk_probe_run(Some("off_path_factor = 0.7"));
    let probe = run
        .stage_metrics
        .iter()
        .find(|m| m.0 == "walk-probe")
        .unwrap();
    assert!((probe.1.0["off_path_factor"] - 0.7).abs() < 1e-12);
    assert!((probe.1.0["child_off_path_factor"] - 0.7).abs() < 1e-12);
    // Without `travel` the plan holds no model.
    let run = walk_probe_run(None);
    let probe = run
        .stage_metrics
        .iter()
        .find(|m| m.0 == "walk-probe")
        .unwrap();
    assert!((probe.1.0["off_path_factor"] + 1.0).abs() < 1e-12);
    assert!((probe.1.0["child_off_path_factor"] + 1.0).abs() < 1e-12);
}

/// What a [`LevelWalkProbe`] run saw: its level and the off-path factor of its walk model.
type WalkSeen = Arc<std::sync::Mutex<Vec<(Option<String>, Option<f64>)>>>;

/// A stage of an interior that runs once per level and records the walk model its context sees.
struct LevelWalkProbe(WalkSeen);

impl TypedStage for LevelWalkProbe {
    type Params = Knob;
    const ID: &'static str = "level-walk-probe";
    const SUMMARY: &'static str = "Records the walk model of each level run.";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];
    const LEVELS: crate::stage::LevelRuns = crate::stage::LevelRuns::EachLevel;
    fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
        Vec::new()
    }
    fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
        Vec::new()
    }
    fn run(&self, ctx: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
        let factor = ctx.walk_model().map(|m| m.off_path_factor);
        self.0
            .lock()
            .unwrap()
            .push((ctx.level().map(str::to_owned), factor));
        Ok(StageReport::default())
    }
}

// AC: CE-79.1
#[test]
fn every_level_run_sees_the_plans_walk_model() {
    let seen = WalkSeen::default();
    let reg = registry(vec![Box::new(LevelWalkProbe(Arc::clone(&seen)))]);
    let mut plan = interior_plan(&reg, TWO, &["level-walk-probe"]);
    plan.walk_model = Some(crate::kernels::walk::WalkModel {
        off_path_factor: 0.7,
        ..crate::kernels::walk::WalkModel::default()
    });
    let (result, _) = go(&plan, &reg, &RunOptions::default(), &CancelToken::new());
    result.unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        [
            (Some("ground".to_owned()), Some(0.7)),
            (Some("upper".to_owned()), Some(0.7)),
        ]
    );
}
