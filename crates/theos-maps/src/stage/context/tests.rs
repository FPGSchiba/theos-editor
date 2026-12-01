use super::{StageContext, StepInfo};
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::progress::Progress;
use crate::rng::StageRng;
use crate::stage::test_support::{Counter, Harness, Label, LevelProbe, Probe, SEED, Step, Update};
use crate::stage::{Access, LayerSpec, Stage, StageError};
use crate::world::{Layer, LayerKind, WorldError};
use theos_map_format::LayerKey;

fn undeclared(stage: &str, layer: &str, access: Access) -> StageError {
    StageError::Undeclared {
        stage: stage.into(),
        layer: layer.into(),
        access,
    }
}

fn missing(layer: &str) -> StageError {
    StageError::Missing {
        stage: "probe".into(),
        layer: layer.into(),
    }
}

fn wrong_kind(layer: &str, expected: LayerKind, found: LayerKind) -> StageError {
    StageError::WrongKind {
        stage: "probe".into(),
        layer: layer.into(),
        expected,
        found,
    }
}

fn not_written(stage: &str, layer: &str) -> StageError {
    StageError::NotWritten {
        stage: stage.into(),
        layer: layer.into(),
    }
}

const STEP: StepInfo = StepInfo {
    step: 3,
    steps: 10,
    dt_yr: 25.0,
};

/// Runs `f` in a child context of `process` inside a `probe` context.
fn in_child<R>(
    h: &mut Harness,
    process: &dyn Stage,
    key: &str,
    f: impl FnOnce(&mut StageContext<'_>) -> R,
) -> R {
    let params = process.params(&toml::Table::new()).unwrap();
    h.with(&Probe, |ctx| {
        let mut child = ctx.child(process, params.as_ref(), key, STEP);
        f(&mut child)
    })
}

#[test]
fn reading_an_undeclared_layer_names_stage_and_layer() {
    let mut h = Harness::new();
    let err = h.with(&Probe, |ctx| ctx.f64("biome").unwrap_err());
    assert_eq!(err, undeclared("probe", "biome", Access::Read));
    let text = err.to_string();
    assert!(
        text.contains("`probe`") && text.contains("`biome`"),
        "{text}"
    );
    let err = h.with(&Probe, |ctx| ctx.u8("rivers").unwrap_err());
    assert_eq!(err, undeclared("probe", "rivers", Access::Read));
}

#[test]
fn writing_the_wrong_kind_is_an_error() {
    let mut h = Harness::new();
    let err = h.with(&Probe, |ctx| {
        ctx.write("biome", Layer::F64(Grid::filled(4, 4, 0.0)))
            .unwrap_err()
    });
    assert_eq!(err, wrong_kind("biome", LayerKind::U8, LayerKind::F64));
    let text = err.to_string();
    assert!(
        text.contains("`probe`") && text.contains("`biome`"),
        "{text}"
    );
    assert!(h.world.get("biome").is_none());
}

#[test]
fn writing_an_undeclared_layer_names_it() {
    let mut h = Harness::new();
    let err = h.with(&Probe, |ctx| {
        ctx.write("class", Layer::U8(Grid::filled(4, 4, 9)))
            .unwrap_err()
    });
    assert_eq!(err, undeclared("probe", "class", Access::Write));
    assert_eq!(h.world.u8("class").unwrap().get(0, 0), 2);
}

#[test]
fn a_write_of_the_wrong_shape_names_stage_and_layer() {
    let mut h = Harness::new();
    let err = h.with(&Probe, |ctx| {
        ctx.write("biome", Layer::U8(Grid::filled(3, 3, 0)))
            .unwrap_err()
    });
    assert!(
        matches!(&err, StageError::World { stage, source: WorldError::Shape { name, .. } }
            if stage == "probe" && name == "biome"),
        "{err:?}"
    );
    let text = err.to_string();
    assert!(text.contains("`probe`") && text.contains("biome"), "{text}");
}

#[test]
fn finish_names_a_declared_write_that_was_not_written() {
    let mut h = Harness::new();
    let err = h.with(&Probe, |ctx| {
        ctx.write("height", Layer::F64(Grid::filled(4, 4, 2.0)))
            .unwrap();
        ctx.write("biome", Layer::U8(Grid::filled(4, 4, 1)))
            .unwrap();
        ctx.finish().unwrap_err()
    });
    assert_eq!(err, not_written("probe", "count"));
    let text = err.to_string();
    assert!(
        text.contains("`probe`") && text.contains("`count`"),
        "{text}"
    );
}

#[test]
fn in_place_updates_take_and_write_back() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        let mut height = ctx.take_f64("height").unwrap();
        height.set(0, 0, 5.0);
        ctx.write("height", Layer::F64(height)).unwrap();
        let mut count = ctx.take_value::<Counter>("count").unwrap();
        count.0 += 1;
        ctx.write("count", Layer::Value(count)).unwrap();
        ctx.write("biome", Layer::U8(Grid::filled(4, 4, 1)))
            .unwrap();
        ctx.finish().unwrap();
        let written: Vec<&str> = ctx.written().iter().map(|key| key.name.as_str()).collect();
        assert_eq!(written, ["biome", "count", "height"]);
    });
    assert!((h.world.f64("height").unwrap().get(0, 0) - 5.0).abs() < 1e-12);
    assert_eq!(h.world.value::<Counter>("count"), Some(&Counter(4)));
}

#[test]
fn a_taken_layer_that_is_not_written_back_fails_finish() {
    let mut h = Harness::new();
    let err = h.with(&Probe, |ctx| {
        ctx.write("height", Layer::F64(Grid::filled(4, 4, 2.0)))
            .unwrap();
        ctx.write("count", Layer::Value(Box::new(Counter(1))))
            .unwrap();
        ctx.write("biome", Layer::U8(Grid::filled(4, 4, 1)))
            .unwrap();
        ctx.take_f64("height").unwrap();
        ctx.finish().unwrap_err()
    });
    assert_eq!(err, not_written("probe", "height"));
}

#[test]
fn optional_writes_may_be_left_out_or_written() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        ctx.write("height", Layer::F64(Grid::filled(4, 4, 2.0)))
            .unwrap();
        ctx.write("count", Layer::Value(Box::new(Counter(1))))
            .unwrap();
        ctx.write("biome", Layer::U8(Grid::filled(4, 4, 1)))
            .unwrap();
        ctx.finish().unwrap();
        ctx.write("debug", Layer::F64(Grid::filled(4, 4, 0.0)))
            .unwrap();
        ctx.finish().unwrap();
        assert!(ctx.written().contains(&map_key("debug")));
    });
}

#[test]
fn optional_reads_return_none_when_absent() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert!(ctx.f64_opt("omega").unwrap().is_none());
        assert!(ctx.value_opt::<Label>("tag").unwrap().is_none());
        assert!(ctx.f64_opt("height").unwrap().is_some());
        assert_eq!(
            ctx.value_opt::<Counter>("count").unwrap(),
            Some(&Counter(3))
        );
        assert_eq!(ctx.f64("omega").unwrap_err(), missing("omega"));
    });
    h.world
        .insert("omega", Layer::F64(Grid::filled(4, 4, 0.5)))
        .unwrap();
    h.world
        .insert("tag", Layer::Value(Box::new(Label)))
        .unwrap();
    h.with(&Probe, |ctx| {
        assert!(ctx.f64_opt("omega").unwrap().is_some());
        assert!(ctx.value_opt::<Label>("tag").unwrap().is_some());
    });
}

#[test]
fn every_accessor_returns_its_declared_layer() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert_eq!(ctx.frame().cols, 4);
        assert!((ctx.f64("height").unwrap().get(1, 1) - 1.0).abs() < 1e-12);
        assert_eq!(ctx.u8("class").unwrap().get(0, 0), 2);
        assert!(!ctx.mask("fixed").unwrap().get(0, 0));
        assert_eq!(ctx.u32("receivers").unwrap().get(0, 0), 0);
        assert_eq!(ctx.value::<Counter>("count").unwrap(), &Counter(3));
        assert!(ctx.u8_opt("class").unwrap().is_some());
        assert!(ctx.mask_opt("fixed").unwrap().is_some());
        assert!(ctx.u32_opt("receivers").unwrap().is_some());
    });
}

#[test]
fn reading_with_another_kind_than_declared_is_wrong_kind() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert_eq!(
            ctx.u8("height").unwrap_err(),
            wrong_kind("height", LayerKind::F64, LayerKind::U8)
        );
        assert_eq!(
            ctx.value::<Label>("count").unwrap_err(),
            wrong_kind(
                "count",
                LayerKind::Value("counter"),
                LayerKind::Value("label")
            )
        );
    });
}

#[test]
fn a_layer_of_another_kind_in_the_world_is_wrong_kind() {
    let mut h = Harness::new();
    h.world
        .insert("height", Layer::U8(Grid::filled(4, 4, 0)))
        .unwrap();
    let expected = wrong_kind("height", LayerKind::F64, LayerKind::U8);
    h.with(&Probe, |ctx| {
        assert_eq!(ctx.f64("height").unwrap_err(), expected);
        assert_eq!(ctx.f64_opt("height").unwrap_err(), expected);
        assert_eq!(ctx.take_f64("height").unwrap_err(), expected);
    });
    assert!(
        h.world.u8("height").is_some(),
        "a refused take leaves the layer"
    );
}

#[test]
fn a_value_of_another_type_under_a_declared_name_is_wrong_kind() {
    let mut h = Harness::new();
    h.world
        .insert("count", Layer::Value(Box::new(Label)))
        .unwrap();
    let expected = wrong_kind(
        "count",
        LayerKind::Value("counter"),
        LayerKind::Value("label"),
    );
    h.with(&Probe, |ctx| {
        assert_eq!(ctx.value::<Counter>("count").unwrap_err(), expected);
        assert_eq!(ctx.value_opt::<Counter>("count").unwrap_err(), expected);
        assert_eq!(ctx.take_value::<Counter>("count").unwrap_err(), expected);
    });
    assert!(
        h.world.value::<Label>("count").is_some(),
        "a refused take leaves the layer"
    );
}

#[test]
fn an_absent_required_read_is_missing() {
    let mut h = Harness::new();
    h.world.remove("height");
    h.world.remove("count");
    h.with(&Probe, |ctx| {
        assert_eq!(ctx.f64("height").unwrap_err(), missing("height"));
        assert_eq!(ctx.take_f64("height").unwrap_err(), missing("height"));
        assert_eq!(ctx.value::<Counter>("count").unwrap_err(), missing("count"));
        assert_eq!(
            ctx.take_value::<Counter>("count").unwrap_err(),
            missing("count")
        );
    });
}

#[test]
fn take_needs_the_layer_declared_as_read_and_write() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert_eq!(
            ctx.take_u8("class").unwrap_err(),
            undeclared("probe", "class", Access::Write)
        );
        assert_eq!(
            ctx.take_u8("biome").unwrap_err(),
            undeclared("probe", "biome", Access::Read)
        );
        assert_eq!(
            ctx.take_mask("fixed").unwrap_err(),
            undeclared("probe", "fixed", Access::Write)
        );
        assert_eq!(
            ctx.take_u32("receivers").unwrap_err(),
            undeclared("probe", "receivers", Access::Write)
        );
        assert_eq!(
            ctx.take_u8("height").unwrap_err(),
            wrong_kind("height", LayerKind::F64, LayerKind::U8)
        );
        assert_eq!(
            ctx.take_value::<Label>("tag").unwrap_err(),
            undeclared("probe", "tag", Access::Write)
        );
    });
    assert!(h.world.u8("class").is_some() && h.world.f64("height").is_some());
}

#[test]
fn a_child_context_sees_only_its_process_layers() {
    let mut h = Harness::new();
    let params = Step.params(&toml::Table::new()).unwrap();
    h.with(&Probe, |ctx| {
        {
            let mut child = ctx.child(&Step, params.as_ref(), "probe#0/step#0", STEP);
            assert_eq!(child.stage(), "probe/step");
            assert_eq!(child.key(), "probe#0/step#0");
            assert_eq!(child.step(), Some(STEP));
            assert!(child.f64("height").is_ok());
            assert_eq!(
                child.u8("class").unwrap_err(),
                undeclared("probe/step", "class", Access::Read)
            );
            assert_eq!(
                child
                    .write("height", Layer::F64(Grid::filled(4, 4, 0.0)))
                    .unwrap_err(),
                undeclared("probe/step", "height", Access::Write)
            );
            assert_eq!(
                child.finish().unwrap_err(),
                not_written("probe/step", "biome")
            );
            child
                .write("biome", Layer::U8(Grid::filled(4, 4, 9)))
                .unwrap();
            child.finish().unwrap();
            let mut expected = StageRng::for_key(SEED, "probe#0/step#0");
            assert_eq!(child.rng().next_u64(), expected.next_u64());
        }
        assert_eq!(ctx.step(), None);
        assert!(
            ctx.written().contains(&map_key("biome")),
            "a child's writes count for its parent"
        );
        assert_eq!(ctx.u8("class").unwrap().get(0, 0), 2);
    });
    assert_eq!(h.world.u8("biome").unwrap().get(0, 0), 9);
}

#[test]
fn writes_of_nested_children_reach_every_ancestor() {
    let mut h = Harness::new();
    let probe = Probe.params(&toml::Table::new()).unwrap();
    let step = Step.params(&toml::Table::new()).unwrap();
    h.with(&Probe, |ctx| {
        {
            let mut child = ctx.child(&Probe, probe.as_ref(), "probe#0/probe#0", STEP);
            {
                let mut grandchild =
                    child.child(&Step, step.as_ref(), "probe#0/probe#0/step#0", STEP);
                assert_eq!(grandchild.stage(), "probe/probe/step");
                grandchild
                    .write("biome", Layer::U8(Grid::filled(4, 4, 1)))
                    .unwrap();
            }
            assert!(child.written().contains(&map_key("biome")));
        }
        assert!(ctx.written().contains(&map_key("biome")));
    });
}

// AC: CE-79.1
#[test]
fn map_sub_streams_are_shared_by_every_level() {
    let mut world = Harness::with_levels().world;
    let cancel = crate::CancelToken::new();
    let draw = |world: &mut crate::world::World, key: &str, level: Option<&str>| {
        let params = Probe.params(&toml::Table::new()).unwrap();
        let mut sink = |_: &Progress| {};
        let ctx = StageContext::new(
            world,
            &Probe,
            params.as_ref(),
            key,
            SEED,
            &cancel,
            &mut sink,
        )
        .bound_to(level);
        (
            ctx.map_sub_rng("links/0-1").next_u64(),
            ctx.sub_rng("links/0-1").next_u64(),
        )
    };
    let shared = StageRng::for_key(SEED, "probe#0/links/0-1").next_u64();
    let (ground, ground_own) = draw(&mut world, "probe#0@ground", Some("ground"));
    let (upper, upper_own) = draw(&mut world, "probe#0@upper", Some("upper"));
    let (once, once_own) = draw(&mut world, "probe#0", None);
    assert_eq!((ground, upper, once), (shared, shared, shared));
    assert_ne!(ground_own, upper_own, "the level streams differ");
    assert_eq!(once_own, shared, "without a level both are the same stream");
}

#[test]
fn sub_streams_are_named_and_stable() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        let first = ctx.sub_rng("z0").next_u64();
        assert_eq!(first, StageRng::for_key(SEED, "probe#0/z0").next_u64());
        assert_eq!(
            ctx.sub_rng("z0").next_u64(),
            first,
            "a sub-stream starts afresh at every call"
        );
        assert_ne!(ctx.sub_rng("drift").next_u64(), first);
        let main = ctx.rng().next_u64();
        assert_eq!(main, StageRng::for_key(SEED, "probe#0").next_u64());
        assert_ne!(main, first);
        assert_eq!(
            ctx.sub_rng("z0").next_u64(),
            first,
            "drawing from the stage stream leaves the sub-streams alone"
        );
    });
}

#[test]
fn cancel_and_progress_reach_the_caller() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert!(!ctx.is_cancelled());
        assert!(ctx.check_cancel().is_ok());
        ctx.progress(1, 4);
    });
    h.cancel.cancel();
    h.with(&Probe, |ctx| {
        assert!(ctx.is_cancelled());
        assert_eq!(ctx.check_cancel().unwrap_err(), StageError::Cancelled);
    });
    assert_eq!(
        h.events,
        [Progress {
            stage: "probe".into(),
            done: 1,
            total: 4
        }]
    );
}

#[test]
fn a_child_reports_progress_and_sees_the_cancel() {
    let mut h = Harness::new();
    h.cancel.cancel();
    in_child(&mut h, &Step, "probe#0/step#0", |child| {
        assert!(child.is_cancelled());
        child.progress(2, 5);
    });
    assert_eq!(
        h.events,
        [Progress {
            stage: "probe/step".into(),
            done: 2,
            total: 5
        }]
    );
}

#[test]
fn fail_names_the_stage() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert_eq!(ctx.stage(), "probe");
        assert_eq!(ctx.key(), "probe#0");
        assert_eq!(ctx.step(), None);
        let err = ctx.fail("no land cells");
        assert_eq!(
            err,
            StageError::Failed {
                stage: "probe".into(),
                message: "no land cells".into()
            }
        );
        assert_eq!(err.to_string(), "stage `probe` failed: no land cells");
    });
}

// Ledger ruling 65: a stage that adds to `features` takes it when an earlier stage started it
// and starts it otherwise.
#[test]
fn take_value_or_default_takes_the_value_or_starts_one() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        let count = ctx.take_value_or_default::<Counter>("count").unwrap();
        assert_eq!(*count, Counter(3));
        ctx.write("count", Layer::Value(count)).unwrap();
    });
    h.world.remove("count");
    h.with(&Probe, |ctx| {
        let count = ctx.take_value_or_default::<Counter>("count").unwrap();
        assert_eq!(*count, Counter(0));
        assert_eq!(
            ctx.take_value_or_default::<Counter>("rivers").unwrap_err(),
            undeclared("probe", "rivers", Access::Read)
        );
        assert_eq!(
            ctx.take_value_or_default::<Counter>("omega").unwrap_err(),
            wrong_kind("omega", LayerKind::F64, LayerKind::Value("counter"))
        );
    });
}

#[test]
fn a_kernel_error_names_the_stage_and_a_cancel_stays_a_cancel() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert_eq!(
            ctx.kernel_failed(KernelError::Cancelled),
            StageError::Cancelled
        );
        assert_eq!(
            ctx.kernel_failed(KernelError::Empty),
            StageError::Failed {
                stage: "probe".into(),
                message: "no values to summarise".into()
            }
        );
        assert_eq!(
            ctx.kernel_failed_in("provinces", KernelError::Cancelled),
            StageError::Cancelled
        );
        assert_eq!(
            ctx.kernel_failed_in("provinces", KernelError::Empty),
            StageError::Failed {
                stage: "probe".into(),
                message: "provinces: no values to summarise".into()
            }
        );
        assert!(!ctx.cancel_token().is_cancelled());
    });
}

#[test]
fn only_a_process_has_a_step() {
    let mut h = Harness::new();
    let err = h.with(&Probe, |ctx| ctx.process_step().unwrap_err());
    assert_eq!(
        err,
        StageError::Failed {
            stage: "probe".into(),
            message: "runs only as a process of landscape_evolution".into()
        }
    );
    let step = in_child(&mut h, &Step, "probe#0/step#0", |ctx| ctx.process_step());
    assert_eq!(step, Ok(STEP));
}

#[test]
fn every_raster_kind_can_be_updated_in_place() {
    let mut h = Harness::new();
    h.with(&Update, |ctx| {
        let mut class = ctx.take_u8("class").unwrap();
        let mut fixed = ctx.take_mask("fixed").unwrap();
        let mut receivers = ctx.take_u32("receivers").unwrap();
        assert!(
            ctx.u8_opt("class").unwrap().is_none(),
            "a taken layer is out of the world"
        );
        class.set(0, 0, 7);
        fixed.set(0, 0, true);
        receivers.set(0, 0, 5);
        ctx.write("class", Layer::U8(class)).unwrap();
        ctx.write("fixed", Layer::Mask(fixed)).unwrap();
        ctx.write("receivers", Layer::U32(receivers)).unwrap();
        ctx.finish().unwrap();
    });
    assert_eq!(h.world.u8("class").unwrap().get(0, 0), 7);
    assert!(h.world.mask("fixed").unwrap().get(0, 0));
    assert_eq!(h.world.u32("receivers").unwrap().get(0, 0), 5);
}

fn map_key(name: &str) -> LayerKey {
    level_key(None, name)
}

fn level_key(level: Option<&str>, name: &str) -> LayerKey {
    LayerKey {
        level: level.map(str::to_owned),
        name: name.to_owned(),
    }
}

fn no_level(layer: &str) -> StageError {
    StageError::NoLevel {
        stage: "level_probe".into(),
        layer: layer.into(),
    }
}

fn unknown_level(level: &str) -> StageError {
    StageError::UnknownLevel {
        stage: "level_probe".into(),
        level: level.into(),
    }
}

fn level_undeclared(layer: &str, access: Access) -> StageError {
    undeclared("level_probe", layer, access)
}

fn level_wrong_kind(layer: &str, expected: LayerKind, found: LayerKind) -> StageError {
    StageError::WrongKind {
        stage: "level_probe".into(),
        layer: layer.into(),
        expected,
        found,
    }
}

fn mask_layer(value: bool) -> Layer {
    Layer::Mask(Grid::filled(4, 4, value))
}

fn biome_layer() -> Layer {
    Layer::U8(Grid::filled(4, 4, 1))
}

// AC: CE-79.1
#[test]
fn map_spec_resolves_to_none_everywhere() {
    let map = LayerSpec::mask("outline");
    let mut plain = Harness::new();
    let key = plain.with(&Probe, |ctx| ctx.resolve(&map).unwrap());
    assert_eq!(key, map_key("outline"));
    let mut levels = Harness::with_levels();
    let key = levels.with_level(&LevelProbe, Some("upper"), |ctx| ctx.resolve(&map).unwrap());
    assert_eq!(key, map_key("outline"));
    let key = levels.with(&LevelProbe, |ctx| ctx.resolve(&map).unwrap());
    assert_eq!(key, map_key("outline"));
}

// AC: CE-79.1
#[test]
fn level_spec_without_levels_resolves_to_none() {
    let spec = LayerSpec::mask("walkable").per_level();
    let mut h = Harness::new();
    let key = h.with(&Probe, |ctx| ctx.resolve(&spec).unwrap());
    assert_eq!(key, map_key("walkable"));
}

// AC: CE-79.1
#[test]
fn level_spec_in_each_level_run_resolves_to_its_level() {
    let spec = LayerSpec::mask("walkable").per_level();
    let mut h = Harness::with_levels();
    let key = h.with_level(&LevelProbe, Some("upper"), |ctx| {
        ctx.resolve(&spec).unwrap()
    });
    assert_eq!(key, level_key(Some("upper"), "walkable"));
}

// AC: CE-79.1
#[test]
fn level_spec_in_once_run_on_a_map_with_levels_is_no_level() {
    let spec = LayerSpec::mask("walkable").per_level();
    let mut h = Harness::with_levels();
    let err = h.with(&LevelProbe, |ctx| ctx.resolve(&spec).unwrap_err());
    assert_eq!(err, no_level("walkable"));
}

// AC: CE-79.1
#[test]
fn plain_read_of_level_layer_in_once_run_is_no_level() {
    let mut h = Harness::with_levels();
    let err = h.with(&LevelProbe, |ctx| ctx.mask("walkable").unwrap_err());
    assert_eq!(err, no_level("walkable"));
    assert_eq!(
        err.to_string(),
        "stage `level_probe`: layer `walkable` exists once per level and the run has no level; use the `_at` accessor with a level"
    );
    let err = h.with(&LevelProbe, |ctx| ctx.take_mask("walkable").unwrap_err());
    assert_eq!(err, no_level("walkable"));
    let err = h.with(&LevelProbe, |ctx| {
        ctx.write("walkable", mask_layer(true)).unwrap_err()
    });
    assert_eq!(err, no_level("walkable"));
    assert!(h.world.at(Some("ground")).mask("walkable").is_some());
}

// AC: CE-79.1
#[test]
fn plain_accessors_of_an_each_level_run_use_its_level() {
    let mut h = Harness::with_levels();
    h.world
        .insert_at(Some("upper"), "walkable", mask_layer(false))
        .unwrap();
    h.with_level(&LevelProbe, Some("upper"), |ctx| {
        assert!(!ctx.mask("walkable").unwrap().get(0, 0));
        assert_eq!(ctx.level(), Some("upper"));
        assert_eq!(ctx.levels().len(), 2);
        let taken = ctx.take_mask("walkable").unwrap();
        ctx.write("walkable", Layer::Mask(taken)).unwrap();
        assert!(
            ctx.written()
                .contains(&level_key(Some("upper"), "walkable"))
        );
    });
    assert!(
        h.world
            .at(Some("ground"))
            .mask("walkable")
            .unwrap()
            .get(0, 0)
    );
}

// AC: CE-79.1
#[test]
fn at_forms_reach_any_level_and_refuse_unknown() {
    let mut h = Harness::with_levels();
    h.world
        .insert_at(Some("upper"), "walkable", mask_layer(false))
        .unwrap();
    h.with(&LevelProbe, |ctx| {
        assert!(!ctx.mask_at(Some("upper"), "walkable").unwrap().get(0, 0));
        assert!(ctx.mask_at(Some("ground"), "walkable").unwrap().get(0, 0));
        assert_eq!(
            ctx.mask_at(Some("cellar"), "walkable").unwrap_err(),
            unknown_level("cellar")
        );
        assert_eq!(
            ctx.f64_at(Some("upper"), "height").unwrap_err(),
            level_undeclared("height", Access::Read)
        );
        assert!((ctx.f64_at(None, "height").unwrap().get(0, 0) - 1.0).abs() < 1e-12);
        assert_eq!(
            ctx.mask_at(None, "walkable").unwrap_err(),
            no_level("walkable")
        );
        assert_eq!(
            ctx.u32_at(Some("upper"), "walkable").unwrap_err(),
            level_wrong_kind("walkable", LayerKind::Mask, LayerKind::U32)
        );
        assert!(ctx.u8_opt_at(Some("upper"), "tier").unwrap().is_none());
        assert_eq!(
            ctx.write_at(Some("cellar"), "walkable", mask_layer(true))
                .unwrap_err(),
            unknown_level("cellar")
        );
        assert_eq!(
            ctx.write_at(Some("upper"), "biome", biome_layer())
                .unwrap_err(),
            level_undeclared("biome", Access::Write)
        );
        ctx.write_at(Some("upper"), "walkable", mask_layer(true))
            .unwrap();
        let taken = ctx.take_mask_at(Some("upper"), "walkable").unwrap();
        assert!(taken.get(1, 1));
        assert_eq!(
            ctx.mask_at(Some("upper"), "walkable").unwrap_err(),
            StageError::Missing {
                stage: "level_probe".into(),
                layer: "walkable".into()
            }
        );
    });
}

// AC: CE-79.1
#[test]
fn at_forms_on_a_map_without_levels_refuse_a_level() {
    let mut h = Harness::new();
    h.with(&Probe, |ctx| {
        assert!(ctx.f64_at(None, "height").is_ok());
        assert_eq!(
            ctx.f64_at(Some("ground"), "height").unwrap_err(),
            undeclared("probe", "height", Access::Read)
        );
    });
}

// AC: CE-79.1
#[test]
fn finish_on_once_run_needs_every_level() {
    let mut h = Harness::with_levels();
    let err = h.with(&LevelProbe, |ctx| {
        ctx.write_at(Some("ground"), "walkable", mask_layer(true))
            .unwrap();
        ctx.write("biome", biome_layer()).unwrap();
        ctx.finish().unwrap_err()
    });
    assert_eq!(err, not_written("level_probe", "walkable"));
    h.with(&LevelProbe, |ctx| {
        for level in ["ground", "upper"] {
            ctx.write_at(Some(level), "walkable", mask_layer(true))
                .unwrap();
        }
        ctx.write("biome", biome_layer()).unwrap();
        ctx.finish().unwrap();
    });
}

// AC: CE-79.1
#[test]
fn finish_on_each_level_run_checks_its_level() {
    let mut h = Harness::with_levels();
    h.with_level(&LevelProbe, Some("ground"), |ctx| {
        ctx.write("walkable", mask_layer(true)).unwrap();
        ctx.write("mark", mask_layer(true)).unwrap();
        ctx.write("biome", biome_layer()).unwrap();
        ctx.finish().unwrap();
    });
    let err = h.with_level(&LevelProbe, Some("upper"), |ctx| {
        ctx.write("biome", biome_layer()).unwrap();
        ctx.finish().unwrap_err()
    });
    assert_eq!(err, not_written("level_probe", "walkable"));
    h.with_level(&LevelProbe, Some("upper"), |ctx| {
        ctx.write("walkable", mask_layer(false)).unwrap();
        ctx.write("biome", biome_layer()).unwrap();
        ctx.finish().unwrap();
    });
    // The optional level write `mark` was left out on `upper` only.
    assert!(h.world.at(Some("ground")).mask("mark").is_some());
    assert!(h.world.at(Some("upper")).mask("mark").is_none());
}

// AC: CE-79.1
#[test]
fn finish_on_a_map_without_levels_checks_the_one_implicit_level() {
    let mut h = Harness::new();
    let err = h.with(&LevelProbe, |ctx| {
        ctx.write("biome", biome_layer()).unwrap();
        ctx.finish().unwrap_err()
    });
    assert_eq!(err, not_written("level_probe", "walkable"));
    h.with(&LevelProbe, |ctx| {
        ctx.write("walkable", mask_layer(true)).unwrap();
        ctx.write("biome", biome_layer()).unwrap();
        ctx.finish().unwrap();
    });
}

// AC: CE-79.1
#[test]
fn child_context_inherits_level() {
    let mut h = Harness::with_levels();
    h.with_level(&LevelProbe, Some("upper"), |ctx| {
        let params = Step.params(&toml::Table::new()).unwrap();
        let child = ctx.child(&Step, params.as_ref(), "level_probe#0/step#0", STEP);
        assert_eq!(child.level(), Some("upper"));
    });
}

// AC: CE-79.1
#[test]
fn a_run_bound_to_an_unlisted_level_fails_at_its_first_access() {
    let mut h = Harness::with_levels();
    let err = h.with_level(&LevelProbe, Some("cellar"), |ctx| {
        ctx.mask("walkable").unwrap_err()
    });
    assert_eq!(err, unknown_level("cellar"));
    let err = h.with_level(&LevelProbe, Some("cellar"), |ctx| {
        ctx.write("walkable", mask_layer(true)).unwrap_err()
    });
    assert_eq!(err, unknown_level("cellar"));
    assert!(h.world.at(Some("ground")).mask("walkable").is_some());
}

/// A per-step process writing the level layer `walkable`.
struct LevelWriter;

impl crate::stage::TypedStage for LevelWriter {
    type Params = crate::stage::test_support::NoParams;
    const ID: &'static str = "level_writer";
    const SUMMARY: &'static str = "Writes a level layer.";
    const KINDS: &'static [crate::stage::MapKind] = &[crate::stage::MapKind::Interior];

    fn reads(&self, _: &Self::Params) -> Vec<LayerSpec> {
        Vec::new()
    }

    fn writes(&self, _: &Self::Params) -> Vec<LayerSpec> {
        vec![LayerSpec::mask("walkable").per_level()]
    }

    fn run(
        &self,
        _: &mut StageContext<'_>,
        _: &Self::Params,
    ) -> Result<crate::stage::StageReport, StageError> {
        Ok(crate::stage::StageReport::default())
    }
}

// AC: CE-79.1
#[test]
fn a_child_of_a_level_bound_context_writes_its_level_layer() {
    let mut h = Harness::with_levels();
    h.with_level(&LevelProbe, Some("upper"), |ctx| {
        let params = LevelWriter.params(&toml::Table::new()).unwrap();
        {
            let mut child = ctx.child(&LevelWriter, params.as_ref(), "level_probe#0/w#0", STEP);
            child.write("walkable", mask_layer(true)).unwrap();
            child.finish().unwrap();
        }
        assert!(
            ctx.written()
                .contains(&level_key(Some("upper"), "walkable"))
        );
    });
    assert!(h.world.at(Some("upper")).mask("walkable").is_some());
}
